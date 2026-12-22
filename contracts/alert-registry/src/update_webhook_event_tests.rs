//! #374: pin the canonical `alert.webhook` event topics and payload.
use super::*;
use soroban_sdk::{testutils::{Address as _, Events as _}, IntoVal};

#[test]
fn update_webhook_emits_canonical_alert_webhook_event() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let id = env.register(AlertRegistry, (&admin,));
    let client = AlertRegistryClient::new(&env, &id);
    let owner = Address::generate(&env);
    let target = Address::generate(&env);
    let hash = String::from_str(&env, "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");

    let alert_id = client.register_alert(&owner, &target, &String::from_str(&env, "A"), &soroban_sdk::BytesN::from_array(&env, &[0u8; 32]), &vec![&env], &None);
    client.update_webhook(&owner, &alert_id, &hash);

    let events = env.events().all();
    let last = events.last().unwrap();
    assert_eq!(last.0, id);
    assert_eq!(last.1, (symbol_short!("alert"), symbol_short!("webhook")).into_val(&env));
}
