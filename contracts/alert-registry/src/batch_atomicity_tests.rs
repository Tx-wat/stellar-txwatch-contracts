//! Atomicity tests for `batch_register_alerts` (#614).
//!
//! The batch path validates every input before writing anything. If any input
//! fails validation the whole call must fail and leave the owner index empty.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String, Vec};

use crate::{AlertInput, AlertRegistry, AlertRegistryClient, ContractError};

fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    (env.clone(), AlertRegistryClient::new(&env, &contract_id))
}

fn hash64(env: &Env) -> String {
    String::from_str(env, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
}

fn rules(env: &Env) -> Vec<String> {
    vec![env, String::from_str(env, "rule:transfer")]
}

/// A valid input targeting `target`; `hash` overrides the webhook hash.
fn input_with_hash(env: &Env, target: &Address, hash: String) -> AlertInput {
    AlertInput {
        target_contract: target.clone(),
        label: String::from_str(env, "batch"),
        webhook_hash: hash,
        rules: rules(env),
        tags: None,
    }
}

/// A failing second input must roll back the whole batch: the call errors with
/// `InvalidWebhookHash` and `get_alerts_by_owner` stays empty (#614).
#[test]
fn batch_register_alerts_failure_leaves_no_partial_writes() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target_a = Address::generate(&env);
    let target_b = Address::generate(&env);
    let target_c = Address::generate(&env);

    // 63 characters — one short of the required 64-char webhook hash.
    let bad_hash = String::from_str(
        &env,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    );

    let result = client.try_batch_register_alerts(
        &owner,
        &vec![
            &env,
            input_with_hash(&env, &target_a, hash64(&env)),
            input_with_hash(&env, &target_b, bad_hash),
            input_with_hash(&env, &target_c, hash64(&env)),
        ],
    );

    assert_eq!(result, Err(Ok(ContractError::InvalidWebhookHash)));

    // No alert of the batch was stored, so the owner index is empty.
    let stored = client.get_alerts_by_owner(&owner, &owner);
    assert_eq!(stored.len(), 0);
    assert_eq!(client.get_alert_count(), 0);
}
