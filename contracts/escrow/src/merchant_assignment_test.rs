#![cfg(test)]

use super::*;
use soroban_sdk::testutils::Ledger;
use soroban_sdk::{testutils::Address as _, Address, Env};

fn setup() -> (
    Env,
    EscrowContractClient<'static>,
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
    env.ledger().set_timestamp(1000);
    client.create_escrow(&customer, &merchant, &1000_i128, &token, &2000_u64, &0_u64);

    (env, client, admin, customer, merchant)
}

#[test]
fn test_assign_then_customer_accept_transfers_merchant() {
    let (env, client, _admin, customer, merchant) = setup();
    let new_merchant = Address::generate(&env);

    client.assign_escrow_merchant(&merchant, &1u64, &new_merchant);
    // Not effective until the customer accepts.
    assert_eq!(EscrowContract::get_escrow(&env, 1).merchant, merchant);

    client.accept_merchant_assignment(&customer, &1u64);
    assert_eq!(EscrowContract::get_escrow(&env, 1).merchant, new_merchant);

    let history = client.get_transfer_history(&1u64);
    assert_eq!(history.len(), 1);
    let record = history.get(0).unwrap();
    assert_eq!(record.from, merchant);
    assert_eq!(record.to, new_merchant);
    assert_eq!(record.authorised_by, customer);
}

#[test]
fn test_accept_without_pending_assignment_rejected() {
    let (_env, client, _admin, customer, _merchant) = setup();

    let result = client.try_accept_merchant_assignment(&customer, &1u64);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::MerchantAssignmentNotFound)))
    );
}

#[test]
fn test_assign_by_non_merchant_rejected() {
    let (env, client, admin, customer, _merchant) = setup();
    let new_merchant = Address::generate(&env);

    let result = client.try_assign_escrow_merchant(&customer, &1u64, &new_merchant);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));

    let result = client.try_assign_escrow_merchant(&admin, &1u64, &new_merchant);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));
}

#[test]
fn test_accept_by_non_customer_rejected() {
    let (env, client, _admin, _customer, merchant) = setup();
    let new_merchant = Address::generate(&env);

    client.assign_escrow_merchant(&merchant, &1u64, &new_merchant);

    let result = client.try_accept_merchant_assignment(&merchant, &1u64);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));
    assert_eq!(EscrowContract::get_escrow(&env, 1).merchant, merchant);
}

#[test]
fn test_same_merchant_assignment_rejected() {
    let (_env, client, _admin, _customer, merchant) = setup();

    let result = client.try_assign_escrow_merchant(&merchant, &1u64, &merchant);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::SameBeneficiary))));
}

#[test]
fn test_disputed_escrow_cannot_be_reassigned() {
    let (env, client, _admin, customer, merchant) = setup();
    let new_merchant = Address::generate(&env);

    client.assign_escrow_merchant(&merchant, &1u64, &new_merchant);
    client.dispute_escrow(&customer, &1u64);

    let result = client.try_accept_merchant_assignment(&customer, &1u64);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::TransferNotAllowed)))
    );

    let result = client.try_assign_escrow_merchant(&merchant, &1u64, &new_merchant);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::TransferNotAllowed)))
    );
    assert_eq!(EscrowContract::get_escrow(&env, 1).merchant, merchant);
}

#[test]
fn test_stale_assignment_discarded_after_merchant_changed() {
    let (env, client, _admin, customer, merchant) = setup();
    let new_merchant = Address::generate(&env);
    let other_merchant = Address::generate(&env);

    client.assign_escrow_merchant(&merchant, &1u64, &new_merchant);
    client.transfer_escrow_beneficiary(&merchant, &1u64, &other_merchant);

    let result = client.try_accept_merchant_assignment(&customer, &1u64);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::MerchantAssignmentNotFound)))
    );
    assert_eq!(EscrowContract::get_escrow(&env, 1).merchant, other_merchant);
}
