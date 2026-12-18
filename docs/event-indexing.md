# Indexing contract events

This guide is for off-chain services that consume `alert-registry` and `watcher-registry`
events. The event shapes are in [`events.md`](./events.md). This page explains how to
subscribe, decode XDR event bodies, correlate them with stored alert configs, and handle
duplicates.

## 1. Horizon endpoint reference

Events are exposed through Horizon's Soroban event endpoint. The base path is:

```
GET /soroban/events
```

Key query parameters:

| Parameter | Description |
|---|---|
| `start_ledger` | First ledger to include (required on the first call; omit when using a cursor). |
| `cursor` | Resume from this paging token; returned as `paging_token` on each event. |
| `limit` | Events per page (default 10, max 1000). Use 200 for a live indexer. |
| `type` | `contract` for Soroban contract events. |
| `filter[0][contract_ids][]` | Contract ID(s) to filter on. |
| `filter[0][topics][]` | Topic filters. Use `*` to match any symbol in that position. |

Example request for all `AlertRegistry` events:

```
GET https://horizon-testnet.stellar.org/soroban/events
  ?start_ledger=1000000
  &type=contract
  &filter[0][contract_ids][]=CXXX...AlertRegistryContractId
  &limit=200
```

Filter to a specific topic pair:

```
GET https://horizon-testnet.stellar.org/soroban/events
  ?start_ledger=1000000
  &type=contract
  &filter[0][contract_ids][]=CXXX...
  &filter[0][topics][]=alert
  &filter[0][topics][]=register
  &limit=200
```

The response has the shape:

```json
{
  "_links": { "next": { "href": "..." } },
  "_embedded": {
    "records": [
      {
        "id": "0000000123-000000001",
        "paging_token": "0000000123-000000001",
        "ledger": 123,
        "ledger_closed_at": "2024-01-15T10:00:00Z",
        "contract_id": "CXXX...",
        "tx_hash": "abc123...",
        "type": "contract",
        "topic": ["AAAAABB...XDR", "AAAAABB...XDR"],
        "value": "AAAAABB...XDR"
      }
    ]
  }
}
```

Both `topic` entries and `value` are base64-encoded XDR `ScVal` objects.

---

## 2. Decoding XDR event bodies

### JavaScript (with `@stellar/stellar-sdk`)

```ts
import { xdr, scValToNative } from "@stellar/stellar-sdk";

function decodeEvent(record: HorizonEvent) {
  const topics = record.topic.map((t) =>
    scValToNative(xdr.ScVal.fromXDR(t, "base64"))
  );
  const value = scValToNative(xdr.ScVal.fromXDR(record.value, "base64"));
  return { topics, value };
}

// For an alert.register event:
// topics = ["alert", "register"]
// value  = { 0: 1n, 1: "GXXX...owner", 2: "CXXX...target_contract" }
```

`scValToNative` converts XDR `Symbol` to a plain string, `u64` to `BigInt`, and
`Address` to a strkey string, so the decoded values can be used directly.

### Rust (with `stellar-xdr`)

```rust
use stellar_xdr::curr::{ScVal, Limited, Limits, ReadXdr};
use base64::prelude::*;

fn decode_scval(b64: &str) -> ScVal {
    let bytes = BASE64_STANDARD.decode(b64).expect("valid base64");
    ScVal::from_xdr(bytes, Limits::none()).expect("valid XDR ScVal")
}

fn decode_event(topic: &[String], value: &str) {
    let topics: Vec<ScVal> = topic.iter().map(|t| decode_scval(t)).collect();
    let data = decode_scval(value);
    println!("topics={topics:?}  data={data:?}");
}
```

For an `alert.register` event the two topic `ScVal`s are both `ScVal::Symbol`
and the data is an `ScVal::Vec` of `[u64, Address, Address]`.

---

## 3. Example event payloads

All examples show topics as plain strings (after XDR decode) and data as
their native types. `BigInt` is shown as a plain integer for readability.

### AlertRegistry events

#### `alert.register`

Emitted by `register_alert` and each entry of `batch_register_alerts`.

```json
{
  "topics": ["alert", "register"],
  "data": [1, "GOWNER...", "CTARGET..."]
}
```

Fields: `[alert_id: u64, owner: Address, target_contract: Address]`

#### `alert.update`

Emitted by `update_alert`, `set_alert_active`, `pause_alert`, and `unpause_alert`.

```json
{
  "topics": ["alert", "update"],
  "data": [1, "GOWNER...", true]
}
```

Fields: `[alert_id: u64, caller: Address, active: bool]`

#### `alert.webhook`

Emitted by `update_webhook` and `confirm_webhook` (step 2 of a two-step rotation).

```json
{
  "topics": ["alert", "webhook"],
  "data": [1, "GOWNER..."]
}
```

Fields: `[alert_id: u64, caller: Address]`

The new webhook hash is not in the event; read it with `get_alert(id).webhook_hash`.

#### `alert.wh_prop`

Emitted by `propose_webhook` (step 1 of a two-step rotation).

```json
{
  "topics": ["alert", "wh_prop"],
  "data": [1, "GOWNER...", null]
}
```

Fields: `[alert_id: u64, caller: Address, note: Option<String>]`

The proposed hash is in `AlertConfig.pending_webhook_hash`; it is not yet active.
Indexers should treat this as "rotation pending" until a matching `alert.webhook`
event is seen for the same ID.

#### `alert.remove`

Owner-initiated removal (`remove_alert`):

```json
{
  "topics": ["alert", "remove"],
  "data": [1, "GOWNER..."]
}
```

Fields: `[alert_id: u64, caller: Address]`

Admin-initiated removal (`remove_alert_by_admin`):

```json
{
  "topics": ["alert", "remove"],
  "data": [1, "GADMIN...", "GOWNER..."]
}
```

Fields: `[alert_id: u64, admin: Address, owner: Address]`

The two shapes are distinguished by tuple arity (2 vs 3 fields).

#### `alert.bump`

Emitted by `bump_alert`. The TTL value is clamped to `MAX_TTL` (535 680 ledgers ≈ 31 days).

```json
{
  "topics": ["alert", "bump"],
  "data": [1, 120960]
}
```

Fields: `[alert_id: u64, effective_ttl: u32]`

#### `alert.tags`

Emitted by `update_tags`. The new tag set is not in the event; read it with `get_alert`.

```json
{
  "topics": ["alert", "tags"],
  "data": [1, "GOWNER..."]
}
```

Fields: `[alert_id: u64, caller: Address]`

#### `alert.transfer`

Emitted by `transfer_alert_ownership`.

```json
{
  "topics": ["alert", "transfer"],
  "data": [1, "GOLD_OWNER...", "GNEW_OWNER..."]
}
```

Fields: `[alert_id: u64, old_owner: Address, new_owner: Address]`

### WatcherRegistry events

#### `watcher.register`

```json
{
  "topics": ["watcher", "register"],
  "data": "GWATCHER..."
}
```

Field: `watcher: Address`

#### `watcher.remove`

```json
{
  "topics": ["watcher", "remove"],
  "data": "GWATCHER..."
}
```

Field: `watcher: Address`

---

## 4. Correlating events with stored alert configs

An event carries only the alert ID and a few key fields. Fetch the full config
when you need label, rules, or tags:

```ts
// After seeing an alert.register event:
const alert = await client.get_alert({ config_id: alertId });
// alert.label, alert.rules, alert.tags, etc. are now available.
```

For `alert.webhook`, call `get_alert` to read the new `webhook_hash`.

For `alert.wh_prop`, call `get_alert` and read `pending_webhook_hash`.
Watch for the subsequent `alert.webhook` event on the same ID before switching.

---

## 5. Cursor-based pagination

Each event carries a paging token. Store the token of the last fully-handled
event and pass it back as the cursor on the next request. Do not store the
ledger number alone: several events can share one ledger.

```ts
loop:
  page   = fetch_events(filter, cursor)
  for ev in page.records:
      handle(ev)
      cursor = ev.paging_token
  save(cursor)
  if page is empty: sleep(poll interval)
```

Save the cursor only after the events in the page are handled. A crash between
the two replays a few events, which the idempotency rule below absorbs.

---

## 6. Idempotency

Replay can deliver an event twice. Key every write on the event's transaction
hash and its index within the transaction, and treat a repeat as a no-op:

```ts
key = `${ev.tx_hash}/${ev.id}`;
if (await db.has(key)) continue;
await db.transaction(() => {
  applyEvent(ev);
  db.set(key, true);
});
```

Events for an alert can be applied in any order only if the handler reads the
current state first. Where order matters (for example `alert.register` then
`alert.remove` for the same ID), process events in ledger order.

---

## 7. Node.js subscriber example

```ts
import { SorobanRpc, xdr, scValToNative } from "@stellar/stellar-sdk";

const server = new SorobanRpc.Server("https://soroban-testnet.stellar.org");
const contractId = process.env.ALERT_REGISTRY_ID!;

let cursor: string | undefined;

async function poll(): Promise<void> {
  const page = await server.getEvents({
    filters: [
      {
        type: "contract",
        contractIds: [contractId],
        topics: [["alert", "*"]],   // all alert/* events in one filter
      },
    ],
    cursor,
    limit: 200,
  });

  for (const ev of page.events) {
    const topics = ev.topic.map((t: string) =>
      scValToNative(xdr.ScVal.fromXDR(t, "base64"))
    );
    const data = scValToNative(xdr.ScVal.fromXDR(ev.value, "base64"));

    await handle(ev.txHash, ev.id, topics, data); // must be idempotent
    cursor = ev.pagingToken;
  }
}

setInterval(() => void poll(), 5_000);
```

---

## 8. Checklist

- Filter on the contract ID and the topic pairs you need.
- Store the paging token after each handled page.
- Key writes on `(tx_hash, event_index)` for idempotency.
- Decode topics and data with `scValToNative` or `stellar-xdr` before using them.
- Fetch the full `AlertConfig` when you need fields not in the event.
- Process in ledger order when one entity has several sequential events.
