//! Tests for `add_admin` / `remove_admin` multi-admin set management (#607).
//!
//! Covers:
//! - Adding a second admin and verifying `get_admins` returns both.
//! - First admin removing the second; verifying only the first remains.
//! - First admin trying to remove itself when it is the last admin, expecting
//!   `ContractError::LastAdmin`.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env};

use crate::{ContractError, WatcherRegistry, WatcherRegistryClient};

fn setup() -> (Env, WatcherRegistryClient<'static>, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(WatcherRegistry, ());
    let client = WatcherRegistryClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client, admin)
}

/// Adding a second admin must make `get_admins` return both addresses.
#[test]
fn add_second_admin_get_admins_returns_both() {
    let (env, client, admin) = setup();
    let second = Address::generate(&env);

    client.add_admin(&admin, &second);

    let admins = client.get_admins();
    assert_eq!(admins.len(), 2, "admin set must contain exactly two entries");
    assert!(
        admins.contains(&admin),
        "original admin must still be present"
    );
    assert!(admins.contains(&second), "newly added admin must be present");
}

/// After the first admin removes the second, `get_admins` must return only the
/// first admin.
#[test]
fn first_admin_removes_second_only_first_remains() {
    let (env, client, admin) = setup();
    let second = Address::generate(&env);

    client.add_admin(&admin, &second);
    assert_eq!(client.get_admins().len(), 2);

    client.remove_admin(&admin, &second);

    let admins = client.get_admins();
    assert_eq!(admins.len(), 1, "admin set must contain exactly one entry");
    assert_eq!(
        admins.get(0).unwrap(),
        admin,
        "only the original admin must remain"
    );
}

/// When exactly one admin remains, calling `remove_admin` targeting that admin
/// must return `ContractError::LastAdmin`.
#[test]
fn last_admin_cannot_remove_itself() {
    let (_env, client, admin) = setup();

    assert_eq!(
        client.try_remove_admin(&admin, &admin),
        Err(Ok(ContractError::LastAdmin)),
        "removing the last admin must return LastAdmin"
    );
}

/// Any admin can remove another admin; the second admin removing the first must
/// work, leaving only the second.
#[test]
fn second_admin_can_remove_first_admin() {
    let (env, client, admin) = setup();
    let second = Address::generate(&env);

    client.add_admin(&admin, &second);
    client.remove_admin(&second, &admin);

    let admins = client.get_admins();
    assert_eq!(admins.len(), 1);
    assert_eq!(admins.get(0).unwrap(), second);
}
