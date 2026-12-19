//! Tests for the `("watcher", "capacity")` event emitted at 80 % utilisation (#609).
//!
//! `CAPACITY_WARN_PERCENT = 80` means the event fires when the registered
//! watcher count first reaches `MAX_WATCHERS * 80 / 100 = 80`.
//! These tests pin exactly that threshold: 79 registrations must not emit the
//! event; the 80th must.

#![cfg(test)]

use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Events as _},
    Address, Env, FromVal, IntoVal, Val, Vec,
};

use crate::{WatcherRegistry, WatcherRegistryClient, CAPACITY_WARN_PERCENT, MAX_WATCHERS};

fn setup() -> (Env, WatcherRegistryClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(WatcherRegistry, ());
    let client = WatcherRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client, admin)
}

/// Return the data payload of the most recent `("watcher", "capacity")` event,
/// or `None` if no such event exists in the host buffer.
fn last_capacity_event(env: &Env) -> Option<(u32, u32)> {
    let expected: Vec<Val> =
        (symbol_short!("watcher"), symbol_short!("capacity")).into_val(env);
    for (_, topics, data) in env.events().all().iter() {
        if topics == expected {
            return Some(<(u32, u32)>::from_val(env, &data));
        }
    }
    None
}

/// Registering 79 watchers (one below the 80 % threshold of 100) must not
/// emit a capacity event.
#[test]
fn no_capacity_event_below_threshold() {
    let (env, client, admin) = setup();
    let threshold = MAX_WATCHERS * CAPACITY_WARN_PERCENT / 100; // 80

    for _ in 0..threshold - 1 {
        client.register_watcher(&admin, &Address::generate(&env), &None);
    }

    assert_eq!(client.get_watcher_count(), threshold - 1);
    assert!(
        last_capacity_event(&env).is_none(),
        "capacity event must not fire before the threshold is reached"
    );
}

/// Registering the 80th watcher (exactly at the 80 % threshold) must emit
/// `("watcher", "capacity")` with data `(80, 100)`.
#[test]
fn capacity_event_emitted_at_threshold() {
    let (env, client, admin) = setup();
    let threshold = MAX_WATCHERS * CAPACITY_WARN_PERCENT / 100; // 80

    // Register one fewer than the threshold — no event yet.
    for _ in 0..threshold - 1 {
        client.register_watcher(&admin, &Address::generate(&env), &None);
    }
    assert!(last_capacity_event(&env).is_none());

    // Register the threshold-th watcher — event must fire.
    client.register_watcher(&admin, &Address::generate(&env), &None);

    assert_eq!(
        last_capacity_event(&env),
        Some((threshold, MAX_WATCHERS)),
        "capacity event must carry (current_count, max_watchers)"
    );
}
