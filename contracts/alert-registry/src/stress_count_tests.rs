//! Stress test: 1 000 alert registrations keep counters consistent (#619).
//!
//! `count_consistency_tests.rs` covers small counts. This module registers
//! 1 000 alerts in a loop and verifies that neither `get_alert_count` nor
//! `get_alerts_by_owner` drift.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String};

use crate::{AlertRegistry, AlertRegistryClient};

const ALERT_COUNT: u64 = 1_000;

fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    (env.clone(), AlertRegistryClient::new(&env, &contract_id))
}

/// Register `ALERT_COUNT` alerts all belonging to a single owner.
/// After the loop:
/// - `get_alert_count()` must equal `ALERT_COUNT`.
/// - `get_alerts_by_owner(querier, owner).len()` must also equal `ALERT_COUNT`.
#[test]
fn one_thousand_registrations_keep_counters_consistent() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let querier = Address::generate(&env);

    for _ in 0..ALERT_COUNT {
        let target = Address::generate(&env);
        client.register_alert(
            &owner,
            &target,
            &String::from_str(&env, "alert"),
            &String::from_str(&env, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            &vec![&env, String::from_str(&env, "rule:transfer")],
            &None,
        );
    }

    assert_eq!(
        client.get_alert_count(),
        ALERT_COUNT,
        "get_alert_count must equal the number of registrations"
    );

    assert_eq!(
        client.get_alerts_by_owner(&querier, &owner).unwrap().len() as u64,
        ALERT_COUNT,
        "get_alerts_by_owner must return all registered alerts for the owner"
    );
}
