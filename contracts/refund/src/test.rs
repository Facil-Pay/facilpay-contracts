#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::Address as _, testutils::Events, testutils::Ledger, Address, Env, String,
};

#[test]
fn test_request_refund_with_valid_data() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Customer requested refund");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    assert_eq!(refund_id, 1u64);
}

#[test]
fn test_refund_id_increments_correctly() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    let customer1 = Address::generate(&env);
    let customer2 = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id1 = 1u64;
    let payment_id2 = 2u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    let refund_id1 = client.request_refund(
        &merchant1,
        &payment_id1,
        &customer1,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let refund_id2 = client.request_refund(
        &merchant2,
        &payment_id2,
        &customer2,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    assert_eq!(refund_id1, 1u64);
    assert_eq!(refund_id2, 2u64);
}

#[test]
fn test_get_refund_by_id() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    let refund = client.get_refund(&refund_id);

    assert_eq!(refund.id, refund_id);
    assert_eq!(refund.payment_id, payment_id);
    assert_eq!(refund.merchant, merchant);
    assert_eq!(refund.customer, customer);
    assert_eq!(refund.amount, amount);
    assert_eq!(refund.original_payment_amount, amount);
    assert_eq!(refund.token, token);
    assert_eq!(refund.status, RefundStatus::Requested);
    assert_eq!(refund.reason, reason);
}

#[test]
fn test_request_multiple_refunds_and_retrieve_each() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    let merchant3 = Address::generate(&env);
    let customer1 = Address::generate(&env);
    let customer2 = Address::generate(&env);
    let customer3 = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id1 = 1u64;
    let payment_id2 = 2u64;
    let payment_id3 = 3u64;
    let amount1 = 1000i128;
    let amount2 = 2000i128;
    let amount3 = 3000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    let refund_id1 = client.request_refund(
        &merchant1,
        &payment_id1,
        &customer1,
        &amount1,
        &amount1,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let refund_id2 = client.request_refund(
        &merchant2,
        &payment_id2,
        &customer2,
        &amount2,
        &amount2,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let refund_id3 = client.request_refund(
        &merchant3,
        &payment_id3,
        &customer3,
        &amount3,
        &amount3,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let refund1 = client.get_refund(&refund_id1);
    let refund2 = client.get_refund(&refund_id2);
    let refund3 = client.get_refund(&refund_id3);

    assert_eq!(refund1.id, refund_id1);
    assert_eq!(refund1.amount, amount1);
    assert_eq!(refund1.payment_id, payment_id1);

    assert_eq!(refund2.id, refund_id2);
    assert_eq!(refund2.amount, amount2);
    assert_eq!(refund2.payment_id, payment_id2);

    assert_eq!(refund3.id, refund_id3);
    assert_eq!(refund3.amount, amount3);
    assert_eq!(refund3.payment_id, payment_id3);
}

#[test]
#[should_panic]
fn test_request_refund_with_zero_amount_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 0i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
}

#[test]
#[should_panic]
fn test_request_refund_with_negative_amount_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = -100i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
}

#[test]
#[should_panic]
fn test_request_refund_with_invalid_payment_id_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 0u64; // Invalid payment_id
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
}

#[test]
#[should_panic]
fn test_get_nonexistent_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let nonexistent_refund_id = 999u64;
    client.get_refund(&nonexistent_refund_id);
}

#[test]
fn test_refund_requested_event_is_emitted() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    let _refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    // Check that the event was emitted
    let events = env.events().all();
    assert_eq!(events.len(), 1);

    let _event_data = events.get(0).unwrap();
    // Verify event structure (the actual event data structure may vary)
    // The event should contain the RefundRequested data
}

#[test]
fn test_refund_stored_with_requested_status() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::Requested);
}

#[test]
fn test_request_refund_without_reason() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, ""); // Empty reason

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.reason, String::from_str(&env, ""));
    assert_eq!(refund.status, RefundStatus::Requested);
}

#[test]
fn test_request_refund_with_reason() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Customer not satisfied with product quality");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.reason, reason);
    assert_eq!(refund.status, RefundStatus::Requested);
}

// Test approve_refund functionality
#[test]
fn test_approve_requested_refund_successfully() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.approve_refund(&admin, &refund_id);

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::Approved);
}

#[test]
fn test_reject_requested_refund_successfully() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "Insufficient evidence");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.reject_refund(&admin, &refund_id, &rejection_reason);

    // Rejection first enters the appeal window (PendingAppeal); it only
    // finalizes to Rejected once the window closes via finalize_denial.
    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::PendingAppeal);
}

#[test]
#[should_panic]
fn test_approve_nonexistent_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let nonexistent_refund_id = 999u64;

    env.mock_all_auths();
    client.approve_refund(&admin, &nonexistent_refund_id);
}

#[test]
#[should_panic]
fn test_reject_nonexistent_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let rejection_reason = String::from_str(&env, "Test reason");
    let nonexistent_refund_id = 999u64;

    env.mock_all_auths();
    client.reject_refund(&admin, &nonexistent_refund_id, &rejection_reason);
}

#[test]
#[should_panic]
fn test_approve_already_approved_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.approve_refund(&admin, &refund_id);
    client.approve_refund(&admin, &refund_id);
}

#[test]
#[should_panic]
fn test_reject_already_rejected_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "Insufficient evidence");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.reject_refund(&admin, &refund_id, &rejection_reason);
    client.reject_refund(&admin, &refund_id, &rejection_reason);
}

#[test]
#[should_panic]
fn test_approve_rejected_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "Insufficient evidence");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.reject_refund(&admin, &refund_id, &rejection_reason);
    client.approve_refund(&admin, &refund_id);
}

#[test]
#[should_panic]
fn test_reject_approved_refund_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "Insufficient evidence");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.approve_refund(&admin, &refund_id);
    client.reject_refund(&admin, &refund_id, &rejection_reason);
}

#[test]
fn test_refund_approved_event_is_emitted() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.approve_refund(&admin, &refund_id);

    let events = env.events().all();
    assert!(events.len() > 0);
}

#[test]
fn test_refund_rejected_event_is_emitted() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "Insufficient evidence");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.reject_refund(&admin, &refund_id, &rejection_reason);

    let events = env.events().all();
    assert!(events.len() > 0);
}

#[test]
fn test_approve_correct_refund_among_multiple() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");

    env.mock_all_auths();

    let refund_id1 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let refund_id2 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let refund_id3 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    client.approve_refund(&admin, &refund_id2);

    let refund1 = client.get_refund(&refund_id1);
    let refund2 = client.get_refund(&refund_id2);
    let refund3 = client.get_refund(&refund_id3);

    assert_eq!(refund1.status, RefundStatus::Requested);
    assert_eq!(refund2.status, RefundStatus::Approved);
    assert_eq!(refund3.status, RefundStatus::Requested);
}

#[test]
fn test_reject_refund_with_empty_reason() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.reject_refund(&admin, &refund_id, &rejection_reason);

    // Rejection first enters the appeal window (PendingAppeal); it only
    // finalizes to Rejected once the window closes via finalize_denial.
    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::PendingAppeal);
}

#[test]
fn test_reject_refund_with_detailed_reason() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 1u64;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Test reason");
    let rejection_reason = String::from_str(&env, "Insufficient evidence provided by merchant");

    env.mock_all_auths();

    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );

    client.reject_refund(&admin, &refund_id, &rejection_reason);

    // Rejection first enters the appeal window (PendingAppeal); it only
    // finalizes to Rejected once the window closes via finalize_denial.
    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::PendingAppeal);
}

#[test]
fn test_request_partial_refund_half_payment() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let original_payment_amount = 2000i128;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Partial refund");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.amount, amount);
    assert_eq!(refund.original_payment_amount, original_payment_amount);
    assert_eq!(refund.status, RefundStatus::Requested);
}

#[test]
fn test_multiple_partial_refunds_for_same_payment() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = crate::test_funded_token(&env, &client.address);
    let admin = Address::generate(&env);
    let payment_id = 7u64;
    let original_payment_amount = 1500i128;
    let reason = String::from_str(&env, "Partial refund");

    env.mock_all_auths();
    let refund_id1 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &700i128,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.approve_refund(&admin, &refund_id1);
    client.process_refund(&admin, &refund_id1);

    let refund_id2 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &800i128,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let refund2 = client.get_refund(&refund_id2);
    assert_eq!(refund2.status, RefundStatus::Requested);

    let total_refunded = client.get_total_refunded_amount(&payment_id);
    assert_eq!(total_refunded, 700i128);
}

#[test]
#[should_panic]
fn test_request_refund_exceeding_original_payment_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 1u64;
    let original_payment_amount = 1000i128;
    let amount = 1500i128;
    let reason = String::from_str(&env, "Too much");

    env.mock_all_auths();
    client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
}

#[test]
#[should_panic]
fn test_cumulative_refunds_exceeding_payment_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 42u64;
    let original_payment_amount = 1000i128;
    let reason = String::from_str(&env, "Partial refund");

    env.mock_all_auths();
    let refund_id1 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &700i128,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.approve_refund(&admin, &refund_id1);
    client.process_refund(&admin, &refund_id1);

    client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &400i128,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
}

#[test]
fn test_status_queries_and_counts() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = crate::test_funded_token(&env, &client.address);
    let admin = Address::generate(&env);
    let payment_id = 10u64;
    let amount = 500i128;
    let reason = String::from_str(&env, "Test");

    env.mock_all_auths();
    let r1 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let r2 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let r3 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Requested),
        3u64
    );
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Approved),
        0u64
    );
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Rejected),
        0u64
    );
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Processed),
        0u64
    );

    client.approve_refund(&admin, &r1);
    client.reject_refund(&admin, &r2, &String::from_str(&env, "No"));
    client.approve_refund(&admin, &r3);
    client.process_refund(&admin, &r3);

    // Rejection first enters the appeal window (PendingAppeal); advance past
    // it and finalize so r2 reaches the terminal Rejected status.
    let r2_refund = client.get_refund(&r2);
    env.ledger()
        .set_timestamp(r2_refund.appeal_deadline.unwrap());
    client.finalize_denial(&r2);

    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Requested),
        0u64
    );
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Approved),
        1u64
    );
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Rejected),
        1u64
    );
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Processed),
        1u64
    );

    let requested = client.get_refunds_by_status(&RefundStatus::Requested, &10u64, &0u64);
    assert_eq!(requested.len(), 0);

    let approved = client.get_refunds_by_status(&RefundStatus::Approved, &10u64, &0u64);
    assert_eq!(approved.len(), 1);
    assert_eq!(approved.get(0).unwrap().id, r1);

    let rejected = client.get_refunds_by_status(&RefundStatus::Rejected, &10u64, &0u64);
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected.get(0).unwrap().id, r2);

    let processed = client.get_refunds_by_status(&RefundStatus::Processed, &10u64, &0u64);
    assert_eq!(processed.len(), 1);
    assert_eq!(processed.get(0).unwrap().id, r3);
}

#[test]
fn test_pagination_for_status_queries() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 20u64;
    let amount = 100i128;
    let reason = String::from_str(&env, "Pagination");

    env.mock_all_auths();
    client.set_fraud_config(
        &admin,
        &FraudConfig {
            max_refund_rate_bps: 10000,
            min_transactions_for_check: 100,
            enabled: false,
        },
    );
    let r1 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let r2 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let r3 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let r4 = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let page = client.get_refunds_by_status(&RefundStatus::Requested, &2u64, &1u64);
    assert_eq!(page.len(), 2);
    assert_eq!(page.get(0).unwrap().id, r2);
    assert_eq!(page.get(1).unwrap().id, r3);

    let page2 = client.get_refunds_by_status(&RefundStatus::Requested, &2u64, &3u64);
    assert_eq!(page2.len(), 1);
    assert_eq!(page2.get(0).unwrap().id, r4);

    let _ = r1; // keep r1 used to ensure order matches insertion in test
}

#[test]
fn test_request_refund_persists_each_reason_code() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let reason = String::from_str(&env, "coded reason");

    let reason_codes = [
        RefundReasonCode::ProductDefect,
        RefundReasonCode::NonDelivery,
        RefundReasonCode::DuplicateCharge,
        RefundReasonCode::Unauthorized,
        RefundReasonCode::CustomerRequest,
        RefundReasonCode::Other,
    ];

    env.mock_all_auths();
    client.set_fraud_config(
        &admin,
        &FraudConfig {
            max_refund_rate_bps: 10000,
            min_transactions_for_check: 100,
            enabled: false,
        },
    );
    for (idx, code) in reason_codes.iter().enumerate() {
        let payment_id = idx as u64 + 1;
        let refund_id = client.request_refund(
            &merchant,
            &payment_id,
            &customer,
            &100i128,
            &100i128,
            &token,
            &reason,
            &code.clone(),
            &0_u64,
        );
        let stored = client.get_refund(&refund_id);
        assert_eq!(stored.reason_code, code.clone());
    }
}

#[test]
fn test_reason_code_analytics_sorted_by_frequency() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let reason = String::from_str(&env, "analytics");

    env.mock_all_auths();
    client.set_fraud_config(
        &admin,
        &FraudConfig {
            max_refund_rate_bps: 10000,
            min_transactions_for_check: 100,
            enabled: false,
        },
    );
    client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::ProductDefect,
        &0_u64,
    );
    client.request_refund(
        &merchant,
        &2u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::ProductDefect,
        &0_u64,
    );
    client.request_refund(
        &merchant,
        &3u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::ProductDefect,
        &0_u64,
    );
    client.request_refund(
        &merchant,
        &4u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::CustomerRequest,
        &0_u64,
    );
    client.request_refund(
        &merchant,
        &5u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::CustomerRequest,
        &0_u64,
    );
    client.request_refund(
        &merchant,
        &6u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::DuplicateCharge,
        &0_u64,
    );

    let analytics = client.get_reason_code_analytics(&0u64, &u64::MAX);
    assert_eq!(analytics.len(), 6);

    assert_eq!(
        analytics.get(0).unwrap(),
        (RefundReasonCode::ProductDefect, 3u64),
    );
    assert_eq!(
        analytics.get(1).unwrap(),
        (RefundReasonCode::CustomerRequest, 2u64),
    );
    assert_eq!(
        analytics.get(2).unwrap(),
        (RefundReasonCode::DuplicateCharge, 1u64),
    );
    assert_eq!(
        analytics.get(3).unwrap(),
        (RefundReasonCode::NonDelivery, 0u64),
    );
    assert_eq!(
        analytics.get(4).unwrap(),
        (RefundReasonCode::Unauthorized, 0u64),
    );
    assert_eq!(analytics.get(5).unwrap(), (RefundReasonCode::Other, 0u64));
}

#[test]
fn test_reason_code_analytics_cache_invalidated_on_process_within_window() {
    // Issue #382: a cached window's analytics must reflect refunds processed
    // inside that window, but a cached window can otherwise be served without
    // rescanning the whole refund history.
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = crate::test_funded_token(&env, &client.address);
    let reason = String::from_str(&env, "cache-test");

    env.mock_all_auths();
    client.set_fraud_config(
        &admin,
        &FraudConfig {
            max_refund_rate_bps: 10000,
            min_transactions_for_check: 100,
            enabled: false,
        },
    );

    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::ProductDefect,
        &0_u64,
    );

    // Populate the cache for the full window before this refund is processed.
    let analytics = client.get_reason_code_analytics(&0u64, &u64::MAX);
    assert_eq!(
        analytics.get(0).unwrap(),
        (RefundReasonCode::ProductDefect, 1u64)
    );

    client.approve_refund(&admin, &refund_id);
    client.process_refund(&admin, &refund_id);

    let refund_id2 = client.request_refund(
        &merchant,
        &2u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::ProductDefect,
        &0_u64,
    );
    client.approve_refund(&admin, &refund_id2);
    client.process_refund(&admin, &refund_id2);

    // The cache entry covering this refund's requested_at must have been
    // invalidated by processing, so the recount reflects both refunds.
    let analytics_after = client.get_reason_code_analytics(&0u64, &u64::MAX);
    assert_eq!(
        analytics_after.get(0).unwrap(),
        (RefundReasonCode::ProductDefect, 2u64),
    );
}

#[test]
fn test_get_refunds_by_reason_code_with_pagination() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let reason = String::from_str(&env, "pagination");

    env.mock_all_auths();
    client.set_fraud_config(
        &admin,
        &FraudConfig {
            max_refund_rate_bps: 10000,
            min_transactions_for_check: 100,
            enabled: false,
        },
    );
    let r1 = client.request_refund(
        &merchant,
        &11u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::NonDelivery,
        &0_u64,
    );
    let _r2 = client.request_refund(
        &merchant,
        &12u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    let r3 = client.request_refund(
        &merchant,
        &13u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::NonDelivery,
        &0_u64,
    );
    let _r4 = client.request_refund(
        &merchant,
        &14u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::ProductDefect,
        &0_u64,
    );
    let r5 = client.request_refund(
        &merchant,
        &15u64,
        &customer,
        &100i128,
        &100i128,
        &token,
        &reason,
        &RefundReasonCode::NonDelivery,
        &0_u64,
    );

    let page = client.get_refunds_by_reason_code(&RefundReasonCode::NonDelivery, &2u64, &1u64);
    assert_eq!(page.len(), 2);
    assert_eq!(page.get(0).unwrap().id, r3);
    assert_eq!(page.get(1).unwrap().id, r5);

    let out_of_range =
        client.get_refunds_by_reason_code(&RefundReasonCode::NonDelivery, &2u64, &3u64);
    assert_eq!(out_of_range.len(), 0);

    let zero_limit =
        client.get_refunds_by_reason_code(&RefundReasonCode::NonDelivery, &0u64, &0u64);
    assert_eq!(zero_limit.len(), 0);

    let first = client.get_refunds_by_reason_code(&RefundReasonCode::NonDelivery, &1u64, &0u64);
    assert_eq!(first.len(), 1);
    assert_eq!(first.get(0).unwrap().id, r1);
}

#[test]
#[should_panic]
fn test_refund_for_zero_amount_payment_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 30u64;
    let original_payment_amount = 0i128;
    let amount = 100i128;
    let reason = String::from_str(&env, "Zero payment");

    env.mock_all_auths();
    client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
}

#[test]
fn test_full_refund_is_allowed() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let payment_id = 55u64;
    let original_payment_amount = 1000i128;
    let amount = 1000i128;
    let reason = String::from_str(&env, "Full refund");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &amount,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.amount, amount);
    assert_eq!(refund.original_payment_amount, original_payment_amount);
}

#[test]
fn test_status_query_with_no_refunds() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let refunds = client.get_refunds_by_status(&RefundStatus::Approved, &10u64, &0u64);
    assert_eq!(refunds.len(), 0);
    assert_eq!(
        client.get_refund_count_by_status(&RefundStatus::Approved),
        0u64
    );
}

#[test]
fn test_can_refund_payment_helper() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = crate::test_funded_token(&env, &client.address);
    let admin = Address::generate(&env);
    let payment_id = 77u64;
    let original_payment_amount = 1000i128;
    let reason = String::from_str(&env, "Helper");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &400i128,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.approve_refund(&admin, &refund_id);
    client.process_refund(&admin, &refund_id);

    let allowed = client.can_refund_payment(&payment_id, &500i128, &original_payment_amount);
    assert!(allowed);
}

#[test]
#[should_panic]
fn test_can_refund_payment_helper_rejects_overflow() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);
    let payment_id = 78u64;
    let original_payment_amount = 1000i128;
    let reason = String::from_str(&env, "Helper");

    env.mock_all_auths();
    let refund_id = client.request_refund(
        &merchant,
        &payment_id,
        &customer,
        &900i128,
        &original_payment_amount,
        &token,
        &reason,
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.approve_refund(&admin, &refund_id);
    client.process_refund(&admin, &refund_id);

    client.can_refund_payment(&payment_id, &200i128, &original_payment_amount);
}

#[test]
fn test_arbitration_quorum() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();

    // setup admin, arbitrators, rejected refund
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let arb1 = Address::generate(&env);
    let arb2 = Address::generate(&env);
    let arb3 = Address::generate(&env);
    client.register_arbitrator(&admin, &arb1);
    client.register_arbitrator(&admin, &arb2);
    client.register_arbitrator(&admin, &arb3);

    // create rejected refund (simplified via direct request + reject)
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Pool Token
    let token_admin = Address::generate(&env);
    let contract_address = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = contract_address.address();
    let _token_client = token::Client::new(&env, &token_address);
    let admin_client = token::StellarAssetClient::new(&env, &token_address);

    admin_client.mint(&customer, &1000_i128);

    let case_id = client.escalate_to_arbitration(&customer, &refund_id, &token_address, &300i128);

    // only 2 votes < quorum 3
    client.cast_arbitration_vote(&arb1, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb2, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));

    assert!(client.try_close_arbitration_case(&case_id).is_err()); // fails quorum
}

#[test]
fn test_arbitration_deadline_enforcement() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let arb1 = Address::generate(&env);
    let arb2 = Address::generate(&env);
    let arb3 = Address::generate(&env);
    client.register_arbitrator(&admin, &arb1);
    client.register_arbitrator(&admin, &arb2);
    client.register_arbitrator(&admin, &arb3);

    // create rejected refund (simplified via direct request + reject)
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Pool Token
    let token_admin = Address::generate(&env);
    let contract_address = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = contract_address.address();
    let _token_client = token::Client::new(&env, &token_address);
    let admin_client = token::StellarAssetClient::new(&env, &token_address);

    admin_client.mint(&customer, &1000_i128);

    let case_id = client.escalate_to_arbitration(&customer, &refund_id, &token_address, &300i128);

    client.cast_arbitration_vote(&arb1, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    // Past the default 14-day arbitration deadline
    env.ledger().set_timestamp(15 * 86400);

    assert!(client
        .try_cast_arbitration_vote(&arb2, &case_id, &true, &BytesN::from_array(&env, &[0; 32]))
        .is_err());
}

#[test]
fn test_arbitration_success_fee_distribution() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();

    // setup admin, arbitrators, rejected refund
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let arb1 = Address::generate(&env);
    let arb2 = Address::generate(&env);
    let arb3 = Address::generate(&env);
    client.register_arbitrator(&admin, &arb1);
    client.register_arbitrator(&admin, &arb2);
    client.register_arbitrator(&admin, &arb3);

    // create rejected refund (simplified via direct request + reject)
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Pool Token
    let token_admin = Address::generate(&env);
    let contract_address = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = contract_address.address();
    let token_client = token::Client::new(&env, &token_address);
    let admin_client = token::StellarAssetClient::new(&env, &token_address);

    admin_client.mint(&customer, &1000_i128);

    let customer_bal = token_client.balance(&customer);
    let case_id = client.escalate_to_arbitration(&customer, &refund_id, &token_address, &300i128);

    client.cast_arbitration_vote(&arb1, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb2, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb3, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));

    client.close_arbitration_case(&case_id);

    let arbitration_case = client.get_arbitration_case(&case_id);
    assert_eq!(arbitration_case.status, ArbitrationStatus::Decided);

    let customer_bal = token_client.balance(&customer);

    let arb1_bal = token_client.balance(&arb1);
    assert_eq!(arb1_bal, 100);
    let arb2_bal = token_client.balance(&arb2);
    assert_eq!(arb2_bal, 100);
    let arb3_bal = token_client.balance(&arb3);
    assert_eq!(arb3_bal, 100);
}

#[test]
fn test_arbitration_arbitrator_cannot_vote() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();

    // setup admin, arbitrators, rejected refund
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let arb1 = Address::generate(&env);
    let arb2 = Address::generate(&env);
    let arb3 = Address::generate(&env);
    let customer = Address::generate(&env);

    client.register_arbitrator(&admin, &arb1);
    client.register_arbitrator(&admin, &arb2);
    client.register_arbitrator(&admin, &customer);

    // create rejected refund (simplified via direct request + reject)
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Pool Token
    let token_admin = Address::generate(&env);
    let contract_address = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = contract_address.address();
    let token_client = token::Client::new(&env, &token_address);
    let admin_client = token::StellarAssetClient::new(&env, &token_address);

    admin_client.mint(&customer, &1000_i128);

    let customer_bal = token_client.balance(&customer);

    let case_id = client.escalate_to_arbitration(&customer, &refund_id, &token_address, &300i128);

    client.cast_arbitration_vote(&arb1, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb2, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    assert!(client
        .try_cast_arbitration_vote(
            &customer,
            &case_id,
            &true,
            &BytesN::from_array(&env, &[0; 32])
        )
        .is_err());
}

#[test]
fn test_arbitration_outcome_execution_approved() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();

    // setup admin, arbitrators, rejected refund
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let arb1 = Address::generate(&env);
    let arb2 = Address::generate(&env);
    let arb3 = Address::generate(&env);
    client.register_arbitrator(&admin, &arb1);
    client.register_arbitrator(&admin, &arb2);
    client.register_arbitrator(&admin, &arb3);

    // create rejected refund (simplified via direct request + reject)
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Pool Token
    let token_admin = Address::generate(&env);
    let contract_address = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = contract_address.address();
    let token_client = token::Client::new(&env, &token_address);
    let admin_client = token::StellarAssetClient::new(&env, &token_address);

    admin_client.mint(&customer, &1000_i128);

    let customer_bal = token_client.balance(&customer);

    let case_id = client.escalate_to_arbitration(&customer, &refund_id, &token_address, &300i128);

    client.cast_arbitration_vote(&arb1, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb2, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb3, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));

    client.close_arbitration_case(&case_id);

    let arbitration_case = client.get_arbitration_case(&case_id);
    assert_eq!(arbitration_case.status, ArbitrationStatus::Decided);

    let customer_bal = token_client.balance(&customer);

    let arb1_bal = token_client.balance(&arb1);
    assert_eq!(arb1_bal, 100);
    let arb2_bal = token_client.balance(&arb2);
    assert_eq!(arb2_bal, 100);
    let arb3_bal = token_client.balance(&arb3);
    assert_eq!(arb3_bal, 100);

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.id, refund_id);
    assert_eq!(refund.merchant, merchant);
    assert_eq!(refund.customer, customer);
    assert_eq!(refund.amount, 1000i128);
    assert_eq!(refund.original_payment_amount, 1000i128);
    assert_eq!(refund.token, token);
    assert_eq!(refund.status, RefundStatus::Approved);
}

#[test]
fn test_arbitration_outcome_execution_rejected() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();

    // setup admin, arbitrators, rejected refund
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let arb1 = Address::generate(&env);
    let arb2 = Address::generate(&env);
    let arb3 = Address::generate(&env);
    client.register_arbitrator(&admin, &arb1);
    client.register_arbitrator(&admin, &arb2);
    client.register_arbitrator(&admin, &arb3);

    // create rejected refund (simplified via direct request + reject)
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);
    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "reason"),
        &RefundReasonCode::Other,
        &0_u64,
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Pool Token
    let token_admin = Address::generate(&env);
    let contract_address = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = contract_address.address();
    let token_client = token::Client::new(&env, &token_address);
    let admin_client = token::StellarAssetClient::new(&env, &token_address);

    admin_client.mint(&customer, &1000_i128);

    let customer_bal = token_client.balance(&customer);

    let case_id = client.escalate_to_arbitration(&customer, &refund_id, &token_address, &300i128);

    client.cast_arbitration_vote(&arb1, &case_id, &true, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb2, &case_id, &false, &BytesN::from_array(&env, &[0; 32]));
    client.cast_arbitration_vote(&arb3, &case_id, &false, &BytesN::from_array(&env, &[0; 32]));

    client.close_arbitration_case(&case_id);

    let arbitration_case = client.get_arbitration_case(&case_id);
    assert_eq!(arbitration_case.status, ArbitrationStatus::Decided);

    let customer_bal = token_client.balance(&customer);

    let arb1_bal = token_client.balance(&arb1);
    assert_eq!(arb1_bal, 0);
    let arb2_bal = token_client.balance(&arb2);
    assert_eq!(arb2_bal, 150);
    let arb3_bal = token_client.balance(&arb3);
    assert_eq!(arb3_bal, 150);

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.id, refund_id);
    assert_eq!(refund.merchant, merchant);
    assert_eq!(refund.customer, customer);
    assert_eq!(refund.amount, 1000i128);
    assert_eq!(refund.original_payment_amount, 1000i128);
    assert_eq!(refund.token, token);
    assert_eq!(refund.status, RefundStatus::Rejected);
}

#[test]
fn test_file_and_resolve_appeal_upheld_processes_refund() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = crate::test_funded_token(&env, &client.address);

    let refund_id = client.request_refund(
        &merchant,
        &1u64,
        &customer,
        &1000i128,
        &1000i128,
        &token,
        &String::from_str(&env, "original"),
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    let appeal_id = client.file_appeal(&customer, &refund_id, &String::from_str(&env, "challenge"));
    let appeal = client.get_appeal(&appeal_id);
    assert_eq!(appeal.resolved, false);

    client.resolve_appeal(&admin, &appeal_id, &true);

    let resolved = client.get_appeal(&appeal_id);
    assert_eq!(resolved.resolved, true);
    assert_eq!(resolved.outcome, Some(true));

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::Processed);
}

#[test]
#[should_panic]
fn test_file_appeal_after_window_expires_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    let refund_id = client.request_refund(
        &merchant,
        &2u64,
        &customer,
        &500i128,
        &500i128,
        &token,
        &String::from_str(&env, "request"),
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    // Default appeal window is 7 days (604800s); there is no admin setter
    // for it, so advance just past that default rather than an assumed
    // 72-hour window.
    env.ledger().set_timestamp(1_000 + 604800 + 1);
    client.file_appeal(
        &customer,
        &refund_id,
        &String::from_str(&env, "late challenge"),
    );
}

#[test]
#[should_panic]
fn test_file_duplicate_appeal_should_fail() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    let refund_id = client.request_refund(
        &merchant,
        &3u64,
        &customer,
        &250i128,
        &250i128,
        &token,
        &String::from_str(&env, "request"),
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    client.file_appeal(&customer, &refund_id, &String::from_str(&env, "first"));
    client.file_appeal(&customer, &refund_id, &String::from_str(&env, "second"));
}

#[test]
fn test_resolve_appeal_rejected_keeps_refund_rejected() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    let refund_id = client.request_refund(
        &merchant,
        &4u64,
        &customer,
        &300i128,
        &300i128,
        &token,
        &String::from_str(&env, "request"),
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    let appeal_id = client.file_appeal(&customer, &refund_id, &String::from_str(&env, "challenge"));
    client.resolve_appeal(&admin, &appeal_id, &false);

    let refund = client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::Rejected);

    let resolved = client.get_appeal(&appeal_id);
    assert_eq!(resolved.resolved, true);
    assert_eq!(resolved.outcome, Some(false));
}

// Issue #1012: baseline for a refundable appeal deposit. Filing an appeal
// today takes no deposit, so neither the customer's nor the contract's token
// balance changes.
#[test]
fn test_file_appeal_takes_no_deposit() {
    let env = Env::default();
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);

    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = crate::test_funded_token(&env, &customer);
    let token_client = token::Client::new(&env, &token);

    let refund_id = client.request_refund(
        &merchant,
        &5u64,
        &customer,
        &400i128,
        &400i128,
        &token,
        &String::from_str(&env, "request"),
        &RefundReasonCode::Other,
        &env.ledger().timestamp(),
    );
    client.reject_refund(&admin, &refund_id, &String::from_str(&env, "rejected"));

    let customer_before = token_client.balance(&customer);
    let contract_before = token_client.balance(&contract_id);

    client.file_appeal(&customer, &refund_id, &String::from_str(&env, "challenge"));

    assert_eq!(token_client.balance(&customer), customer_before);
    assert_eq!(token_client.balance(&contract_id), contract_before);
}
