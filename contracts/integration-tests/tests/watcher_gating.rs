//! Integration test for watcher-gating without the `testutils` feature flag (#616).
//!
//! `contracts/alert-registry/src/gating_tests.rs` only runs when the crate is
//! built with `--features testutils`. This file exercises the same
//! cross-contract path from the integration-tests crate, where `alert-registry`
//! is compiled with the production `watcher-gating` feature enabled.

use alert_registry::{AlertRegistryClient, ContractError as AlertError};
use soroban_sdk::{testutils::Address as _, vec, Address, Env, String};
use watcher_registry::WatcherRegistryClient;

use test_utils::{setup_both, str};

/// With watcher-gating enabled, `get_alerts_for_contract` called from an
/// unregistered address returns `NotAWatcher` (#616).
#[test]
fn watcher_gating_unauthorized_caller_gets_not_a_watcher() {
    let (env, alert_client, watcher_client) = setup_both();

    let admin = Address::generate(&env);
    let watcher = Address::generate(&env);
    let stranger = Address::generate(&env);
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    // Deploy side: initialize both contracts and link the alert registry to the
    // watcher registry so gating is active.
    watcher_client.initialize(&admin);
    watcher_client.register_watcher(&admin, &watcher, &None, &None);

    alert_client.initialize(&admin);
    let watcher_contract_id = watcher_client.address.clone();
    alert_client.set_watcher_registry(&admin, &watcher_contract_id);

    // Seed one alert so the gated read has data to protect.
    alert_client.register_alert(
        &owner,
        &target,
        &str(&env, "Gated Alert"),
        &str(&env, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        &vec![&env, String::from_str(&env, "rule:transfer")],
        &None,
    );

    // The registered watcher still reads through the cross-contract gate.
    let visible = alert_client.get_alerts_for_contract(&watcher, &target);
    assert_eq!(visible.len(), 1);

    // An unregistered address is rejected with NotAWatcher.
    assert_eq!(
        alert_client.try_get_alerts_for_contract(&stranger, &target),
        Err(Ok(AlertError::NotAWatcher))
    );
}
