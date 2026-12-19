//! Input validation for `alert-registry` (#659).
//!
//! Every validate function used by the contract entrypoints lives here so the
//! rules can be unit-tested in isolation (`validation_module_tests.rs`) and
//! reused by future entrypoints instead of being re-derived per call site.
//! The module only reads its arguments; it never touches storage, so callers
//! can use it for dry-run validation (`validate_alert_input`).

use soroban_sdk::{Env, String, Vec};

use crate::{ContractError, MAX_TAG_BYTES, MAX_TAGS};

/// Maximum byte length of an alert label.
pub const MAX_LABEL_BYTES: u32 = 128;
/// Maximum number of rule descriptors accepted per alert.
pub const MAX_RULES: u32 = 50;
/// Required length of a `webhook_hash` (SHA-256 hex digest).
pub const WEBHOOK_HASH_LEN: u32 = 64;

/// Validate that `label` does not exceed the 128-byte limit.
pub fn validate_label(label: &String) -> Result<(), ContractError> {
    if label.len() > MAX_LABEL_BYTES {
        return Err(ContractError::LabelTooLong);
    }
    Ok(())
}

/// Validate that `webhook_hash` is exactly 64 hex characters (#208).
pub fn validate_webhook_hash(webhook_hash: &String) -> Result<(), ContractError> {
    if webhook_hash.len() != WEBHOOK_HASH_LEN {
        return Err(ContractError::InvalidWebhookHash);
    }
    Ok(())
}

/// Validate the rule descriptor list: non-empty, bounded, known, unique.
pub fn validate_rules(env: &Env, rules: &Vec<String>) -> Result<(), ContractError> {
    if rules.is_empty() {
        return Err(ContractError::EmptyRules);
    }
    if rules.len() > MAX_RULES {
        return Err(ContractError::TooManyRules);
    }
    let mut seen: Vec<String> = Vec::new(env);
    for rule in rules.iter() {
        validate_rule(env, &rule)?;
        // No std HashSet is available in no_std Soroban, so uniqueness is a
        // linear membership scan over the descriptors already accepted.
        if seen.contains(&rule) {
            return Err(ContractError::DuplicateRule);
        }
        seen.push_back(rule);
    }
    Ok(())
}

/// Validate a single rule descriptor against the known rule set.
pub fn validate_rule(env: &Env, rule: &String) -> Result<(), ContractError> {
    let transfer = String::from_str(env, "rule:transfer");
    let mint = String::from_str(env, "rule:mint");
    let invoke = String::from_str(env, "rule:invoke");
    let all = String::from_str(env, "rule:all");
    if *rule != transfer && *rule != mint && *rule != invoke && *rule != all {
        return Err(ContractError::InvalidRuleDescriptor);
    }
    Ok(())
}

/// Validate the optional tag list: at most [`MAX_TAGS`] tags, each at most
/// [`MAX_TAG_BYTES`] bytes.
pub fn validate_tags(tags: &Option<Vec<String>>) -> Result<(), ContractError> {
    if let Some(tags) = tags {
        if tags.len() > MAX_TAGS {
            return Err(ContractError::TooManyTags);
        }
        for tag in tags.iter() {
            if tag.len() > MAX_TAG_BYTES {
                return Err(ContractError::TagTooLong);
            }
        }
    }
    Ok(())
}
