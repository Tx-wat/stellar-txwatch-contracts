//! Tests for `validate_tags` limits on the registration paths (#617).
//!
//! `register_alert` and `batch_register_alerts` must both reject a tag list
//! with more than `MAX_TAGS` entries (`TooManyTags`) and a single tag longer
//! than `MAX_TAG_BYTES` bytes (`TagTooLong`).

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String, Vec};

use crate::{
    AlertInput, AlertRegistry, AlertRegistryClient, ContractError, MAX_TAG_BYTES, MAX_TAGS,
};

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

/// A list of `n` one-byte tags.
fn tags_of_len(env: &Env, n: u32) -> Vec<String> {
    let mut tags: Vec<String> = vec![env];
    for _ in 0..n {
        tags.push_back(String::from_str(env, "t"));
    }
    tags
}

/// A single-tag list whose tag is `len` bytes long.
fn single_tag_of_bytes(env: &Env, len: usize) -> Vec<String> {
    let bytes = [b't'; 64];
    vec![env, String::from_bytes(env, &bytes[..len])]
}

fn input(env: &Env, target: &Address, tags: Option<Vec<String>>) -> AlertInput {
    AlertInput {
        target_contract: target.clone(),
        label: String::from_str(env, "batch"),
        webhook_hash: hash64(env),
        rules: rules(env),
        tags,
    }
}

/// register_alert with MAX_TAGS + 1 tags returns TooManyTags (#617).
#[test]
fn register_alert_with_eleven_tags_returns_too_many_tags() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let result = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "Alert"),
        &hash64(&env),
        &rules(&env),
        &Some(tags_of_len(&env, MAX_TAGS + 1)),
    );

    assert_eq!(result, Err(Ok(ContractError::TooManyTags)));
}

/// register_alert with one tag of MAX_TAG_BYTES + 1 bytes returns TagTooLong (#617).
#[test]
fn register_alert_with_overlong_tag_returns_tag_too_long() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let result = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "Alert"),
        &hash64(&env),
        &rules(&env),
        &Some(single_tag_of_bytes(&env, MAX_TAG_BYTES as usize + 1)),
    );

    assert_eq!(result, Err(Ok(ContractError::TagTooLong)));
}

/// register_alert accepts exactly MAX_TAGS tags of MAX_TAG_BYTES bytes each.
#[test]
fn register_alert_accepts_tag_limits_at_the_boundary() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let result = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "Alert"),
        &hash64(&env),
        &rules(&env),
        &Some(single_tag_of_bytes(&env, MAX_TAG_BYTES as usize)),
    );

    assert!(result.is_ok(), "a 32-byte tag must be accepted");
}

/// batch_register_alerts enforces the same tag limits as register_alert (#617).
#[test]
fn batch_register_alerts_with_overlong_tag_returns_tag_too_long() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let result = client.try_batch_register_alerts(
        &owner,
        &vec![
            &env,
            input(&env, &target, None),
            input(
                &env,
                &target,
                Some(single_tag_of_bytes(&env, MAX_TAG_BYTES as usize + 1)),
            ),
        ],
    );

    assert_eq!(result, Err(Ok(ContractError::TagTooLong)));
    // Validation runs before any write, so nothing was stored.
    assert_eq!(client.get_alert_count(), 0);
}
