//! #573: removal with a pending webhook rotation leaves no stale hash.
use super::*;
use soroban_sdk::testutils::Address as _;

#[test]
fn removing_alert_with_pending_hash_leaves_no_record() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let id = env.register(AlertRegistry, (&admin,));
    let client = AlertRegistryClient::new(&env, &id);
    let owner = Address::generate(&env);
    let target = Address::generate(&env);
    let alert_id = client.register_alert(&owner, &target, &String::from_str(&env, "A"), &soroban_sdk::BytesN::from_array(&env, &[0u8; 32]), &vec![&env], &None);
    let new_hash = String::from_str(&env, "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    client.propose_webhook(&owner, &alert_id, &new_hash, &None);
    assert!(client.get_alert(&owner, &alert_id).unwrap().pending_webhook_hash.is_some());
    client.remove_alert(&owner, &alert_id);
    assert!(client.get_alert(&owner, &alert_id).is_none());
}
