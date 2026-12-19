//! Tests for `is_watcher_authorized_at` with time-locked expiry (#608).
//!
//! A watcher registered with `expires_at = 1000` is authorized at any
//! timestamp `<= 1000` and unauthorized at any timestamp `> 1000`.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env};

use crate::{WatcherRegistry, WatcherRegistryClient};

fn setup() -> (Env, WatcherRegistryClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(WatcherRegistry, ());
    let client = WatcherRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client, admin)
}

/// Calling `is_watcher_authorized_at(watcher, 1001)` for a watcher whose
/// `expires_at` is `1000` must return `false`.
#[test]
fn is_watcher_authorized_at_false_after_expires_at() {
    let (env, client, admin) = setup();
    let watcher = Address::generate(&env);

    client.register_watcher(&admin, &watcher, &Some(1_000));

    assert!(
        !client.is_watcher_authorized_at(&watcher, &1_001),
        "watcher with expires_at=1000 must not be authorized at timestamp 1001"
    );
}

/// Querying at exactly `expires_at` must return `true` (inclusive boundary).
#[test]
fn is_watcher_authorized_at_true_at_exact_expiry() {
    let (env, client, admin) = setup();
    let watcher = Address::generate(&env);

    client.register_watcher(&admin, &watcher, &Some(1_000));

    assert!(
        client.is_watcher_authorized_at(&watcher, &1_000),
        "watcher must still be authorized at the exact expires_at timestamp"
    );
}

/// Querying before `expires_at` must return `true`.
#[test]
fn is_watcher_authorized_at_true_before_expires_at() {
    let (env, client, admin) = setup();
    let watcher = Address::generate(&env);

    client.register_watcher(&admin, &watcher, &Some(1_000));

    assert!(
        client.is_watcher_authorized_at(&watcher, &999),
        "watcher must be authorized at a timestamp before expires_at"
    );
}

/// An unregistered watcher must return `false` regardless of the query timestamp.
#[test]
fn is_watcher_authorized_at_false_for_unregistered_watcher() {
    let (env, client, _admin) = setup();
    let stranger = Address::generate(&env);

    assert!(
        !client.is_watcher_authorized_at(&stranger, &0),
        "unregistered watcher must never be authorized"
    );
    assert!(
        !client.is_watcher_authorized_at(&stranger, &1_001),
        "unregistered watcher must never be authorized at any timestamp"
    );
}
