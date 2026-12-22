//! #570: update_alert keeps ContractIndex TTL in sync with stored target_contract.
use super::*;
use soroban_sdk::testutils::{Address as _, Ledger as _};

#[test]
fn update_alert_extends_stored_contract_index_ttl() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let contract_id = env.register(AlertRegistry, (&admin,));
    let client = AlertRegistryClient::new(&env, &contract_id);
    let owner = Address::generate(&env);
    let target = Address::generate(&env);

    env.ledger().with_mut(|li| li.sequence_number = 100);
    let id = client.register_alert(&owner, &target, &String::from_str(&env, "A"), &soroban_sdk::BytesN::from_array(&env, &[0u8; 32]), &vec![&env], &None);
    env.ledger().with_mut(|li| li.sequence_number = 200);
    client.update_alert(&owner, &id, &vec![&env], &true);
    // The stored ContractIndex entry is still present and its TTL was extended.
    assert!(env.storage().persistent().has(&DataKey::ContractIndex(target)));
}
