//! #572: NextId is initialized and ID 0 is valid.
use super::*;
use soroban_sdk::testutils::Address as _;

#[test]
fn alert_count_is_initialized_and_first_id_is_zero() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let id = env.register(AlertRegistry, (&admin,));
    let client = AlertRegistryClient::new(&env, &id);
    assert_eq!(client.get_alert_count(), 0);
    let owner = Address::generate(&env);
    let target = Address::generate(&env);
    let first = client.register_alert(&owner, &target, &String::from_str(&env, "A"), &soroban_sdk::BytesN::from_array(&env, &[0u8; 32]), &vec![&env], &None);
    assert_eq!(first, 0);
    assert_eq!(client.get_alert_count(), 1);
}
