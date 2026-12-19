//! Tests for the alert validation helpers (#430, #659).
//!
//! The `validation::` module tests call the extracted helpers directly, so
//! they hold even if the entrypoints change; the behavioural tests below each
//! boundary go through the public entrypoints as well. Each boundary is
//! checked on both sides.

#![cfg(test)]

use soroban_sdk::{testutils::Address as _, vec, Address, Env, String, Vec};

use crate::validation::{
    validate_label, validate_rule, validate_rules, validate_tags, validate_webhook_hash,
    MAX_LABEL_BYTES, MAX_RULES,
};
use crate::{AlertRegistry, AlertRegistryClient, ContractError, MAX_TAGS, MAX_TAG_BYTES};


fn setup() -> (Env, AlertRegistryClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(AlertRegistry, ());
    let client = AlertRegistryClient::new(&env, &contract_id);
    (env, client)
}

fn hash64(env: &Env) -> String {
    String::from_str(env, "a3f1b2c4d5e6f7089abcdef01234567890abcdef01234567890abcdef012345")
}

fn repeat(env: &Env, ch: u8, n: usize) -> String {
    let buf = [ch; 128];
    String::from_bytes(env, &buf[..n])
}

fn one_rule(env: &Env) -> Vec<String> {
    vec![env, String::from_str(env, "rule:transfer")]
}

#[test]
fn label_at_128_bytes_is_accepted_and_129_is_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let ok = client.try_register_alert(&owner, &target, &repeat(&env, b'a', 128), &hash64(&env), &one_rule(&env), &None);
    assert!(ok.is_ok());

    // 129 bytes is a single over-limit label: the boundary the validator must enforce.
    let long = String::from_bytes(&env, &[b'a'; 129]);
    let res = client.try_register_alert(&owner, &target, &long, &hash64(&env), &one_rule(&env), &None);
    assert_eq!(res, Err(Ok(ContractError::LabelTooLong)));
}

#[test]
fn empty_rules_are_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let res = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "x"),
        &hash64(&env),
        &vec![&env],
        &None,
    );
    assert_eq!(res, Err(Ok(ContractError::EmptyRules)));
}

#[test]
fn duplicate_rules_are_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let res = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "x"),
        &hash64(&env),
        &vec![
            &env,
            String::from_str(&env, "rule:mint"),
            String::from_str(&env, "rule:mint"),
        ],
        &None,
    );
    assert_eq!(res, Err(Ok(ContractError::DuplicateRule)));
}

#[test]
fn unknown_rule_is_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let res = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "x"),
        &hash64(&env),
        &vec![&env, String::from_str(&env, "rule:bogus")],
        &None,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidRuleDescriptor)));
}

#[test]
fn tag_count_at_limit_is_accepted_and_one_over_is_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let mut at_limit: Vec<String> = vec![&env];
    for _ in 0..MAX_TAGS {
        at_limit.push_back(String::from_str(&env, "t"));
    }
    assert!(client
        .try_register_alert(&owner, &target, &String::from_str(&env, "x"), &hash64(&env), &one_rule(&env), &Some(at_limit.clone()))
        .is_ok());

    at_limit.push_back(String::from_str(&env, "t"));
    let res = client.try_register_alert(&owner, &target, &String::from_str(&env, "x"), &hash64(&env), &one_rule(&env), &Some(at_limit));
    assert_eq!(res, Err(Ok(ContractError::TooManyTags)));
}

#[test]
fn tag_length_at_limit_is_accepted_and_one_over_is_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let max_len = String::from_bytes(&env, &[b'g'; MAX_TAG_BYTES as usize]);
    assert!(client
        .try_register_alert(&owner, &target, &String::from_str(&env, "x"), &hash64(&env), &one_rule(&env), &Some(vec![&env, max_len]))
        .is_ok());

    let too_long = String::from_bytes(&env, &[b'g'; MAX_TAG_BYTES as usize + 1]);
    let res = client.try_register_alert(&owner, &target, &String::from_str(&env, "x"), &hash64(&env), &one_rule(&env), &Some(vec![&env, too_long]));
    assert_eq!(res, Err(Ok(ContractError::TagTooLong)));
}

#[test]
fn invalid_webhook_hash_length_is_rejected() {
    let (env, client) = setup();
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    let res = client.try_register_alert(
        &owner,
        &target,
        &String::from_str(&env, "x"),
        &String::from_str(&env, "abc"),
        &one_rule(&env),
        &None,
    );
    assert_eq!(res, Err(Ok(ContractError::InvalidWebhookHash)));
}

// ── Unit tests against the extracted `validation` module (#659) ────────────────

fn bytes(env: &Env, ch: u8, n: usize) -> String {
    let buf = [ch; 256];
    String::from_bytes(env, &buf[..n])
}

#[test]
fn validate_label_accepts_the_boundary_and_rejects_one_over() {
    let env = Env::default();
    assert_eq!(validate_label(&bytes(&env, b'a', MAX_LABEL_BYTES as usize)), Ok(()));
    assert_eq!(
        validate_label(&bytes(&env, b'a', MAX_LABEL_BYTES as usize + 1)),
        Err(ContractError::LabelTooLong)
    );
}

#[test]
fn validate_webhook_hash_requires_exactly_64_characters() {
    let env = Env::default();
    assert_eq!(validate_webhook_hash(&bytes(&env, b'f', 64)), Ok(()));
    assert_eq!(
        validate_webhook_hash(&bytes(&env, b'f', 63)),
        Err(ContractError::InvalidWebhookHash)
    );
    assert_eq!(
        validate_webhook_hash(&bytes(&env, b'f', 65)),
        Err(ContractError::InvalidWebhookHash)
    );
}

#[test]
fn validate_rules_rejects_empty_and_over_limit_lists() {
    let env = Env::default();
    let empty: Vec<String> = vec![&env];
    assert_eq!(validate_rules(&env, &empty), Err(ContractError::EmptyRules));

    let mut too_many: Vec<String> = vec![&env];
    for _ in 0..(MAX_RULES + 1) {
        too_many.push_back(String::from_str(&env, "rule:mint"));
    }
    assert_eq!(
        validate_rules(&env, &too_many),
        Err(ContractError::TooManyRules)
    );
}

#[test]
fn validate_rules_rejects_duplicates_and_unknown_descriptors() {
    let env = Env::default();
    let duplicated = vec![
        &env,
        String::from_str(&env, "rule:transfer"),
        String::from_str(&env, "rule:transfer"),
    ];
    assert_eq!(
        validate_rules(&env, &duplicated),
        Err(ContractError::DuplicateRule)
    );

    let unknown = vec![&env, String::from_str(&env, "rule:bogus")];
    assert_eq!(
        validate_rules(&env, &unknown),
        Err(ContractError::InvalidRuleDescriptor)
    );
    // The single-descriptor check is also reachable on its own.
    assert_eq!(
        validate_rule(&env, &String::from_str(&env, "rule:bogus")),
        Err(ContractError::InvalidRuleDescriptor)
    );
}

#[test]
fn validate_rules_accepts_every_known_descriptor_without_duplicates() {
    let env = Env::default();
    let rules = vec![
        &env,
        String::from_str(&env, "rule:transfer"),
        String::from_str(&env, "rule:mint"),
        String::from_str(&env, "rule:invoke"),
        String::from_str(&env, "rule:all"),
    ];
    assert_eq!(validate_rules(&env, &rules), Ok(()));
}

#[test]
fn validate_tags_enforces_count_and_length_boundaries() {
    let env = Env::default();
    assert_eq!(validate_tags(&None), Ok(()));

    let mut at_limit: Vec<String> = vec![&env];
    for _ in 0..MAX_TAGS {
        at_limit.push_back(String::from_str(&env, "t"));
    }
    assert_eq!(validate_tags(&Some(at_limit.clone())), Ok(()));

    at_limit.push_back(String::from_str(&env, "t"));
    assert_eq!(
        validate_tags(&Some(at_limit)),
        Err(ContractError::TooManyTags)
    );

    let max_len = bytes(&env, b'g', MAX_TAG_BYTES as usize);
    assert_eq!(
        validate_tags(&Some(vec![&env, max_len.clone()])),
        Ok(())
    );
    let too_long = bytes(&env, b'g', MAX_TAG_BYTES as usize + 1);
    assert_eq!(
        validate_tags(&Some(vec![&env, too_long])),
        Err(ContractError::TagTooLong)
    );
}

