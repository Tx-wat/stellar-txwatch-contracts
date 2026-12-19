//! Tests for `batch_register_watchers` respecting `MAX_BATCH_SIZE` (#615).

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env, Vec};

use crate::{ContractError, WatcherRegistry, WatcherRegistryClient, MAX_BATCH_SIZE};

fn setup() -> (Env, WatcherRegistryClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(WatcherRegistry, ());
    let client = WatcherRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client, admin)
}

/// A batch of `n` fresh addresses.
fn batch_of(env: &Env, n: u32) -> Vec<Address> {
    let mut batch: Vec<Address> = Vec::new(env);
    for _ in 0..n {
        batch.push_back(Address::generate(env));
    }
    batch
}

/// A batch of MAX_BATCH_SIZE + 1 addresses is rejected with BatchTooLarge (#615).
#[test]
fn batch_register_watchers_with_max_plus_one_addresses_is_rejected() {
    let (env, client, admin) = setup();

    let result = client.try_batch_register_watchers(
        &admin,
        &batch_of(&env, MAX_BATCH_SIZE + 1),
    );

    assert_eq!(result, Err(Ok(ContractError::BatchTooLarge)));
    // The oversized batch must not register anything on the way out.
    assert_eq!(client.get_watcher_count(), 0);
}

/// A batch of exactly MAX_BATCH_SIZE addresses is accepted and fully stored.
#[test]
fn batch_register_watchers_with_exactly_max_batch_size_succeeds() {
    let (env, client, admin) = setup();

    let added = client.batch_register_watchers(&admin, &batch_of(&env, MAX_BATCH_SIZE));

    assert_eq!(added, MAX_BATCH_SIZE);
    assert_eq!(client.get_watcher_count(), MAX_BATCH_SIZE);
}
