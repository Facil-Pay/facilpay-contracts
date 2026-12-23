#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, Address, Env, String};

fn setup(env: &Env) -> (RefundContractClient, Address) {
    let id = env.register(RefundContract, ());
    let client = RefundContractClient::new(env, &id);
    let admin = Address::generate(env);
    env.mock_all_auths();
    client.initialize(&admin);
    (client, admin)
}

// If payment contract address is not set, verification is skipped (backward-compatible)
#[test]
fn test_request_refund_without_payment_contract_set() {
    let env = Env::default();
    let (client, _) = setup(&env);
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    // No payment contract set — should succeed normally
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &500i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0u64,
    );
    assert_eq!(refund_id, 1u64);
}

// set/get payment contract address
#[test]
fn test_set_get_payment_contract_address() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let payment_contract = Address::generate(&env);

    assert!(client.get_payment_contract_address().is_none());
    client.set_payment_contract_address(&admin, &payment_contract);
    assert_eq!(
        client.get_payment_contract_address().unwrap(),
        payment_contract
    );
}

// verify_payment_ownership returns false when no contract set
#[test]
fn test_verify_ownership_no_contract_returns_false() {
    let env = Env::default();
    let (client, _) = setup(&env);
    let customer = Address::generate(&env);
    let result = client.verify_payment_ownership(&1u64, &customer);
    assert!(!result);
}

// Ownership mismatch: wrong customer returns PaymentOwnershipMismatch
// (tested via mock: set a fake payment contract address and expect the
//  cross-contract call to return false → refund request rejected)
#[test]
fn test_ownership_mismatch_rejects_refund() {
    let env = Env::default();
    let (client, admin) = setup(&env);

    // Point to a random address as "payment contract" — calls will fail → false
    let fake_payment_contract = Address::generate(&env);
    client.set_payment_contract_address(&admin, &fake_payment_contract);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    // Should fail with PaymentOwnershipMismatch because cross-contract call returns false
    let result = client.try_request_refund(
        &merchant,
        &1u64,
        &customer,
        &500i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0u64,
    );
    assert!(result.is_err());
}

// Admin can update payment contract address
#[test]
fn test_admin_can_update_payment_contract_address() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    let payment_contract_v1 = Address::generate(&env);
    let payment_contract_v2 = Address::generate(&env);

    client.set_payment_contract_address(&admin, &payment_contract_v1);
    assert_eq!(
        client.get_payment_contract_address().unwrap(),
        payment_contract_v1
    );

    // Update to new address
    client.set_payment_contract_address(&admin, &payment_contract_v2);
    assert_eq!(
        client.get_payment_contract_address().unwrap(),
        payment_contract_v2
    );
}

// Non-admin cannot set payment contract address
#[test]
#[should_panic]
fn test_non_admin_cannot_set_payment_contract_address() {
    let env = Env::default();
    let (client, _admin) = setup(&env);
    let non_admin = Address::generate(&env);
    let payment_contract = Address::generate(&env);

    // This should panic due to authorization failure
    client.set_payment_contract_address(&non_admin, &payment_contract);
}

// Multiple refund requests without payment contract set should all succeed
#[test]
fn test_multiple_refunds_without_payment_contract() {
    let env = Env::default();
    let (client, _) = setup(&env);
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    // Create multiple refund requests
    let refund_id_1 = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &500i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason 1"),
        &RefundReasonCode::Other,
        &0u64,
    );
    
    let refund_id_2 = client.request_refund(
        &merchant,
        &2u64,
        &customer,
        &300i128,
        &800i128,
        &token,
        &String::from_str(&env, "reason 2"),
        &RefundReasonCode::Duplicate,
        &0u64,
    );
    
    let refund_id_3 = client.request_refund(
        &merchant,
        &3u64,
        &customer,
        &100i128,
        &200i128,
        &token,
        &String::from_str(&env, "reason 3"),
        &RefundReasonCode::Fraudulent,
        &0u64,
    );

    assert_eq!(refund_id_1, 1u64);
    assert_eq!(refund_id_2, 2u64);
    assert_eq!(refund_id_3, 3u64);
}

// Verify payment ownership with different payment IDs
#[test]
fn test_verify_ownership_different_payment_ids() {
    let env = Env::default();
    let (client, _) = setup(&env);
    let customer = Address::generate(&env);

    // Without payment contract set, all should return false
    assert!(!client.verify_payment_ownership(&1u64, &customer));
    assert!(!client.verify_payment_ownership(&999u64, &customer));
    assert!(!client.verify_payment_ownership(&0u64, &customer));
}

// Refund request with payment contract set but cross-contract call fails
#[test]
fn test_refund_with_payment_contract_but_verification_fails() {
    let env = Env::default();
    let (client, admin) = setup(&env);
    
    // Set a fake payment contract that will cause verification to fail
    let fake_payment_contract = Address::generate(&env);
    client.set_payment_contract_address(&admin, &fake_payment_contract);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let different_customer = Address::generate(&env);
    let token = Address::generate(&env);

    // Try to request refund - should fail due to ownership verification
    let result = client.try_request_refund(
        &merchant,
        &123u64,
        &different_customer,
        &750i128,
        &1500i128,
        &token,
        &String::from_str(&env, "disputed transaction"),
        &RefundReasonCode::Duplicate,
        &0u64,
    );
    
    assert!(result.is_err());
}
