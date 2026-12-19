//! Tests for the `("watcher", "remove")` events emitted by
//! `clear_all_watchers` (#611).
//!
//! `clear_all_watchers` promises exactly one remove event per removed watcher,
//! so dependent systems can revoke trust for every affected address. These
//! tests count the emitted events instead of only checking the post-state.

#![cfg(test)]

use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Events as _},
    Address, Env, IntoVal, Val, Vec,
};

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

/// Registers `n` fresh watchers and returns them in registration order.
fn register_many(
    env: &Env,
    client: &WatcherRegistryClient<'static>,
    admin: &Address,
    n: u32,
) -> Vec<Address> {
    let mut out: Vec<Address> = Vec::new(env);
    for _ in 0..n {
        let w = Address::generate(env);
        client.register_watcher(admin, &w);
        out.push_back(w);
    }
    out
}

/// Number of `("watcher", "remove")` events emitted so far.
fn remove_event_count(env: &Env) -> u32 {
    let topic_watcher: Val = symbol_short!("watcher").into_val(env);
    let topic_remove: Val = symbol_short!("remove").into_val(env);
    env.events()
        .all()
        .iter()
        .filter(|(_, topics, _)| {
            topics.len() == 2
                && topics.get(0).unwrap().shallow_eq(&topic_watcher)
                && topics.get(1).unwrap().shallow_eq(&topic_remove)
        })
        .count() as u32
}

/// Clearing a registry with three watchers emits exactly three remove events,
/// leaves no watcher authorized, and reports a watcher count of zero.
#[test]
fn clear_all_emits_one_remove_event_per_watcher_and_empties_the_registry() {
    let (env, client, admin) = setup();
    let watchers = register_many(&env, &client, &admin, 3);

    assert_eq!(remove_event_count(&env), 0);
    assert_eq!(client.get_watcher_count(), 3);

    client.clear_all_watchers(&admin);

    assert_eq!(remove_event_count(&env), 3);
    assert_eq!(client.get_watcher_count(), 0);
    for i in 0..watchers.len() {
        assert!(!client.is_authorized(&watchers.get(i).unwrap()));
    }
}

/// Clearing an empty registry emits no remove events and keeps the count at 0.
#[test]
fn clear_all_on_empty_registry_emits_no_remove_events() {
    let (env, client, admin) = setup();

    client.clear_all_watchers(&admin);

    assert_eq!(remove_event_count(&env), 0);
    assert_eq!(client.get_watcher_count(), 0);
}
