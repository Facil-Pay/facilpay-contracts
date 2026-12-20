#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, Address, Env, String};

fn setup() -> (Env, EscrowContractClient<'static>, Address) {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    (env, client, admin)
}

fn zero_address(env: &Env) -> Address {
    // All-zero ed25519 public key (account/"G" address), matching what
    // `is_zero_address` in lib.rs checks for (SC_ADDRESS_TYPE_ACCOUNT with a
    // zeroed key). This is a correctly-checksummed strkey, not an arbitrary
    // "AAAA..." placeholder.
    Address::from_string(&String::from_str(
        env,
        "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF",
    ))
}

#[test]
fn test_designate_successor_stores_plan() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(1_000);
    client.designate_successor(&admin, &successor, &300_u64);

    let plan = client.get_succession_plan().unwrap();
    assert_eq!(plan.successor, successor);
    assert_eq!(plan.designated_by, admin);
    assert_eq!(plan.designated_at, 1_000);
    assert_eq!(plan.activatable_after, 1_300);
    assert!(!plan.activated);
}

#[test]
fn test_activate_succession_adds_successor_as_admin() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(2_000);
    client.designate_successor(&admin, &successor, &60_u64);

    env.ledger().set_timestamp(2_060);
    client.activate_succession(&successor);

    let config = client.get_multisig_config();
    assert!(config.admins.contains(&successor));
    assert_eq!(config.total_admins, 2);

    let plan = client.get_succession_plan().unwrap();
    assert!(plan.activated);

    client.set_batch_limit(&successor, &75_u32);
    assert_eq!(client.get_batch_limit(), 75);
}

#[test]
fn test_activate_succession_rejects_premature_activation() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(5_000);
    client.designate_successor(&admin, &successor, &120_u64);

    env.ledger().set_timestamp(5_119);
    let result = client.try_activate_succession(&successor);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::NotReady))));
}

#[test]
fn test_any_admin_can_revoke_pending_succession() {
    let (env, client, admin) = setup();
    let second_admin = Address::generate(&env);
    let successor = Address::generate(&env);

    client.add_admin(&admin, &second_admin);
    env.ledger().set_timestamp(8_000);
    client.designate_successor(&admin, &successor, &600_u64);

    client.revoke_succession(&second_admin);

    assert!(client.get_succession_plan().is_none());
}

#[test]
fn test_only_one_pending_succession_plan_allowed() {
    let (env, client, admin) = setup();
    let first_successor = Address::generate(&env);
    let second_successor = Address::generate(&env);

    env.ledger().set_timestamp(10_000);
    client.designate_successor(&admin, &first_successor, &60_u64);

    let result = client.try_designate_successor(&admin, &second_successor, &120_u64);
    assert_eq!(
        result,
        Err(Ok(Error::Escrow(EscrowError::SuccessionPlanExists)))
    );
}

#[test]
fn succession_to_zero_address_is_rejected() {
    let (env, client, admin) = setup();
    let zero = zero_address(&env);

    env.ledger().set_timestamp(12_000);
    let result = client.try_designate_successor(&admin, &zero, &60_u64);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::InvalidAddress))));
    assert!(client.get_succession_plan().is_none());
}

#[test]
fn succession_to_self_is_rejected() {
    let (env, client, admin) = setup();

    env.ledger().set_timestamp(14_000);
    let result = client.try_designate_successor(&admin, &admin, &60_u64);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::SameBeneficiary))));
    assert!(client.get_succession_plan().is_none());
}

#[test]
fn valid_succession_transfer_completes() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(16_000);
    client.designate_successor(&admin, &successor, &120_u64);

    let plan = client.get_succession_plan().unwrap();
    assert_eq!(plan.successor, successor);
    assert!(!plan.activated);

    env.ledger().set_timestamp(16_120);
    client.activate_succession(&successor);

    let config = client.get_multisig_config();
    assert!(config.admins.contains(&successor));
    assert_eq!(config.total_admins, 2);

    let plan = client.get_succession_plan().unwrap();
    assert!(plan.activated);
}

#[test]
fn test_activated_succession_cannot_be_revoked() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(18_000);
    client.designate_successor(&admin, &successor, &100_u64);

    env.ledger().set_timestamp(18_100);
    client.activate_succession(&successor);

    // Try to revoke after activation - should fail
    let result = client.try_revoke_succession(&admin);
    assert!(result.is_err());
}

#[test]
fn test_non_designated_successor_cannot_activate() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);
    let imposter = Address::generate(&env);

    env.ledger().set_timestamp(20_000);
    client.designate_successor(&admin, &successor, &100_u64);

    env.ledger().set_timestamp(20_100);
    let result = client.try_activate_succession(&imposter);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::NotAuthorized))));
}

#[test]
fn test_succession_plan_replaced_after_revocation() {
    let (env, client, admin) = setup();
    let first_successor = Address::generate(&env);
    let second_successor = Address::generate(&env);

    // Designate first successor
    env.ledger().set_timestamp(22_000);
    client.designate_successor(&admin, &first_successor, &200_u64);

    let plan = client.get_succession_plan().unwrap();
    assert_eq!(plan.successor, first_successor);

    // Revoke and designate a different successor
    client.revoke_succession(&admin);
    assert!(client.get_succession_plan().is_none());

    env.ledger().set_timestamp(22_100);
    client.designate_successor(&admin, &second_successor, &150_u64);

    let new_plan = client.get_succession_plan().unwrap();
    assert_eq!(new_plan.successor, second_successor);
    assert_eq!(new_plan.designated_at, 22_100);
    assert_eq!(new_plan.activatable_after, 22_250);
}

#[test]
fn test_non_admin_cannot_designate_successor() {
    let (env, client, _admin) = setup();
    let non_admin = Address::generate(&env);
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(24_000);
    let result = client.try_designate_successor(&non_admin, &successor, &100_u64);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::NotAuthorized))));
    assert!(client.get_succession_plan().is_none());
}

#[test]
fn test_succession_delay_calculated_correctly() {
    let (env, client, admin) = setup();
    let successor = Address::generate(&env);

    env.ledger().set_timestamp(26_000);
    let delay_seconds = 500_u64;
    client.designate_successor(&admin, &successor, &delay_seconds);

    let plan = client.get_succession_plan().unwrap();
    assert_eq!(plan.designated_at, 26_000);
    assert_eq!(plan.activatable_after, 26_000 + delay_seconds);
    assert_eq!(plan.activatable_after, 26_500);

    // Verify activation fails 1 second before deadline
    env.ledger().set_timestamp(26_499);
    let result = client.try_activate_succession(&successor);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::NotReady))));

    // Verify activation succeeds exactly at deadline
    env.ledger().set_timestamp(26_500);
    client.activate_succession(&successor);

    let updated_plan = client.get_succession_plan().unwrap();
    assert!(updated_plan.activated);
}
