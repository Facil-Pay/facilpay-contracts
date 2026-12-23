#![cfg(test)]

use super::*;
use soroban_sdk::testutils::Ledger;
use soroban_sdk::{testutils::Address as _, Address, Env};

const THRESHOLD: i128 = 1000;

fn setup() -> (
    Env,
    EscrowContractClient<'static>,
    Address,
    Address,
    Address,
    Address,
) {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);
    client.set_large_escrow_threshold(&admin, &token, &THRESHOLD);
    env.ledger().set_timestamp(1000);

    (env, client, admin, customer, merchant, token)
}

fn create(
    client: &EscrowContractClient,
    customer: &Address,
    merchant: &Address,
    token: &Address,
    amount: i128,
) -> u64 {
    client.create_escrow(
        customer,
        merchant,
        &amount,
        token,
        &2000_u64,
        &0_u64,
        &100_000_u64,
        &false,
    )
}

#[test]
fn test_large_release_blocked_until_admin_cosigns() {
    let (env, client, admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD);
    env.ledger().set_timestamp(3000);

    let result = client.try_release_escrow(&admin, &escrow_id, &false);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::LargeEscrowCosignRequired)))
    );

    client.admin_cosign_release(&admin, &escrow_id);
    client.release_escrow(&admin, &escrow_id, &false);
    assert!(client.is_escrow_released(&escrow_id));
}

#[test]
fn test_below_threshold_release_not_blocked() {
    let (env, client, admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD - 1);
    env.ledger().set_timestamp(3000);

    client.release_escrow(&admin, &escrow_id, &false);
    assert!(client.is_escrow_released(&escrow_id));
}

#[test]
fn test_cosign_below_threshold_rejected() {
    let (_env, client, admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD - 1);

    let result = client.try_admin_cosign_release(&admin, &escrow_id);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::LargeEscrowCosignNotRequired)))
    );
}

#[test]
fn test_cosign_twice_rejected() {
    let (_env, client, admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD);

    client.admin_cosign_release(&admin, &escrow_id);
    let result = client.try_admin_cosign_release(&admin, &escrow_id);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::LargeEscrowAlreadyCosigned)))
    );
}

#[test]
fn test_non_admin_cosign_rejected() {
    let (_env, client, _admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD);

    let result = client.try_admin_cosign_release(&customer, &escrow_id);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::NotAnAdmin))));
}

#[test]
fn test_refund_not_blocked_by_missing_cosign() {
    let (_env, client, _admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD);

    assert!(client.try_refund_escrow(&customer, &escrow_id).is_ok());
}

#[test]
fn test_dispute_not_blocked_by_missing_cosign() {
    let (_env, client, _admin, customer, merchant, token) = setup();
    let escrow_id = create(&client, &customer, &merchant, &token, THRESHOLD);

    assert!(client.try_dispute_escrow(&customer, &escrow_id).is_ok());
}
