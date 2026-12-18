//! Paginated owner query returns a partial last page (#620).
//!
//! The existing pagination tests cover exact-fit pages (result count == limit).
//! This test registers 7 alerts and requests the page at offset 6 with
//! limit 10, asserting that exactly 1 result is returned.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String};

use crate::{AlertRegistry, AlertRegistryClient};

fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    (env.clone(), AlertRegistryClient::new(&env, &contract_id))
}

fn register(env: &Env, client: &AlertRegistryClient<'static>, owner: &Address) -> u64 {
    let target = Address::generate(env);
    client.register_alert(
        owner,
        &target,
        &String::from_str(env, "alert"),
        &String::from_str(env, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        &vec![env, String::from_str(env, "rule:transfer")],
        &None,
    )
}

/// Register 7 alerts for one owner.
/// call get_alerts_by_owner_paginated(owner, offset=6, limit=10).
/// The last page contains a single alert (index 6), which is fewer than the
/// requested limit of 10.
#[test]
fn last_page_returns_fewer_results_than_limit() {
    let (env, client) = setup();
    let querier = Address::generate(&env);
    let owner = Address::generate(&env);

    for _ in 0..7 {
        register(&env, &client, &owner);
    }

    let page = client
        .get_alerts_by_owner_paginated(&querier, &owner, &6, &10);

    assert_eq!(
        page.len(),
        1,
        "offset 6 with limit 10 on a 7-alert list must return exactly 1 result"
    );
}
