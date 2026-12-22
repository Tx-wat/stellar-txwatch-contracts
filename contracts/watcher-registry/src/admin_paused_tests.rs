//! #571: admin management must work while the registry is paused.
use super::*;
use soroban_sdk::testutils::Address as _;

#[test]
fn admin_mutations_work_while_paused() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let replacement = Address::generate(&env);
    let id = env.register(WatcherRegistry, (&admin,));
    let client = WatcherRegistryClient::new(&env, &id);
    client.set_paused(&admin, &true);
    client.add_admin(&admin, &replacement);
    client.remove_admin(&admin, &replacement);
}
