//! `remove_admin` emits `("admin", "self_remove")` when caller == target (#618).
//!
//! When an admin removes themselves the contract must emit both
//! `("admin", "remove")` and `("admin", "self_remove")`. When one admin
//! removes a *different* admin only `("admin", "remove")` must be emitted.

#![cfg(test)]

use soroban_sdk::{
    testutils::{Address as _, Events as _},
    Address, Env, IntoVal, Symbol,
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

/// Returns `true` when any event in the environment has topics `(a, b)`.
fn emitted(env: &Env, a: &str, b: &str) -> bool {
    let want_a = Symbol::new(env, a);
    let want_b = Symbol::new(env, b);
    env.events().all().iter().any(|(_contract, topics, _data)| {
        topics.len() == 2
            && topics
                .get(0)
                .and_then(|v| Symbol::try_from_val(env, &v).ok())
                == Some(want_a.clone())
            && topics
                .get(1)
                .and_then(|v| Symbol::try_from_val(env, &v).ok())
                == Some(want_b.clone())
    })
}

/// Add a second admin, have the first admin remove themselves.
/// Both `("admin", "remove")` and `("admin", "self_remove")` must be emitted.
#[test]
fn self_removal_emits_both_remove_and_self_remove_events() {
    let (env, client, admin) = setup();
    let second = Address::generate(&env);

    // Need at least two admins so the removal of admin1 is not blocked by LastAdmin.
    client.add_admin(&admin, &second);

    // admin removes themselves.
    client.remove_admin(&admin, &admin);

    assert!(
        emitted(&env, "admin", "remove"),
        "remove_admin must emit (admin, remove)"
    );
    assert!(
        emitted(&env, "admin", "self_remove"),
        "remove_admin must emit (admin, self_remove) when caller == target"
    );
}

/// When admin1 removes admin2 (a different address) only `("admin", "remove")`
/// should be emitted — not `("admin", "self_remove")`.
#[test]
fn removing_another_admin_does_not_emit_self_remove() {
    let (env, client, admin) = setup();
    let second = Address::generate(&env);
    client.add_admin(&admin, &second);

    // admin removes second (not themselves).
    client.remove_admin(&admin, &second);

    assert!(
        emitted(&env, "admin", "remove"),
        "remove_admin must emit (admin, remove)"
    );
    assert!(
        !emitted(&env, "admin", "self_remove"),
        "remove_admin must NOT emit (admin, self_remove) when caller != target"
    );
}
