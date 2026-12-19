# Grafana dashboard templates

Starter dashboards for operating the two on-chain registries.

- [`alert-registry-dashboard.json`](./alert-registry-dashboard.json) — alert
  volume and watcher-authorization activity for the `alert-registry` contract.

## Data source

The contracts do not expose HTTP metrics endpoints. The metrics these panels
query are produced by an off-chain indexer that follows the contract events
documented in [`../events.md`](../events.md) and [`../event-indexing.md`](../event-indexing.md),
reading them from Soroban RPC or from Horizon's Soroban event endpoints, and
that exports the resulting counters to Prometheus.

Import the JSON into Grafana, point the `prometheus` datasource variable at
your indexer's Prometheus instance, and fill the `contract` variable with the
deployed `alert-registry` contract ID (see [`../DEPLOYMENTS.md`](../../DEPLOYMENTS.md)).

## Panels

| Panel | Metric | Meaning |
|---|---|---|
| Total alerts | `stellar_txwatch_alerts_total` | Gauge mirroring the on-chain monotonic counter returned by `get_alert_count`. |
| New registrations per hour | `increase(stellar_txwatch_alert_registrations_total[1h])` | Count of `("alert", "register")` events, including batch registrations. |
| Active vs inactive ratio | `stellar_txwatch_alerts_active / stellar_txwatch_alerts_total` | Live-vs-ever ratio, matching the split returned by `get_alert_summary`. |
| Watcher authorization checks per hour | `increase(stellar_txwatch_authorization_checks_total[1h])` | Calls to `is_watcher_authorized` observed by the indexer, alongside the `("watcher", "register")` / `("watcher", "remove")` events that change the authorized set. |

Metric names are conventions of the indexer, not of the contracts themselves;
rename them in the dashboard JSON if your exporter uses different names.
