#![cfg(test)]

//! Issue #909: merchant-declared non-refundable reason codes.

use super::*;
use soroban_sdk::testutils::{Address as _, Events, Ledger};
use soroban_sdk::{token, vec, Address, Env, String, Symbol, TryFromVal};

struct Setup<'a> {
    env: Env,
    client: RefundContractClient<'a>,
    admin: Address,
    merchant: Address,
    customer: Address,
    token: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    token::StellarAssetClient::new(&env, &token).mint(&contract_id, &1_000_000);

    Setup {
        merchant: Address::generate(&env),
        customer: Address::generate(&env),
        env,
        client,
        admin,
        token,
    }
}

fn try_request_from(
    s: &Setup,
    merchant: &Address,
    payment_id: u64,
    code: RefundReasonCode,
) -> Result<u64, Error> {
    match s.client.try_request_refund(
        merchant,
        &payment_id,
        &s.customer,
        &100,
        &10_000,
        &s.token,
        &String::from_str(&s.env, "refund"),
        &code,
        &s.env.ledger().timestamp(),
    ) {
        Ok(Ok(id)) => Ok(id),
        Err(Ok(e)) => Err(e),
        other => panic!("unexpected result: {:?}", other.is_ok()),
    }
}

fn try_request(s: &Setup, payment_id: u64, code: RefundReasonCode) -> Result<u64, Error> {
    try_request_from(s, &s.merchant, payment_id, code)
}

fn declare(s: &Setup, reasons: Vec<RefundReasonCode>) -> Result<(), Error> {
    match s
        .client
        .try_set_non_refundable_reasons(&s.merchant, &reasons)
    {
        Ok(Ok(())) => Ok(()),
        Err(Ok(e)) => Err(e),
        other => panic!("unexpected result: {:?}", other.is_ok()),
    }
}

const BLOCKED: Result<u64, Error> = Err(Error::Aux(AuxError::NonRefundableReason));
const NOT_DECLARABLE: Result<(), Error> = Err(Error::Aux(AuxError::ReasonCodeNotDeclarable));

#[test]
fn every_reason_is_refundable_by_default() {
    let s = setup();
    assert_eq!(s.client.get_non_refundable_reasons(&s.merchant).len(), 0);
    assert!(try_request(&s, 1, RefundReasonCode::CustomerRequest).is_ok());
    assert!(try_request(&s, 2, RefundReasonCode::Custom(7)).is_ok());
}

#[test]
fn declared_reasons_are_rejected_at_request_refund() {
    let s = setup();
    declare(
        &s,
        vec![
            &s.env,
            RefundReasonCode::CustomerRequest,
            RefundReasonCode::Custom(7),
        ],
    )
    .unwrap();

    assert_eq!(
        try_request(&s, 1, RefundReasonCode::CustomerRequest),
        BLOCKED
    );
    assert_eq!(try_request(&s, 2, RefundReasonCode::Custom(7)), BLOCKED);

    // Codes not on the list still go through, including other custom codes.
    assert!(try_request(&s, 3, RefundReasonCode::Other).is_ok());
    assert!(try_request(&s, 4, RefundReasonCode::Custom(8)).is_ok());
    assert!(try_request(&s, 5, RefundReasonCode::ProductDefect).is_ok());
}

#[test]
fn protected_reasons_cannot_be_declared() {
    let s = setup();
    for code in [
        RefundReasonCode::ProductDefect,
        RefundReasonCode::NonDelivery,
        RefundReasonCode::Unauthorized,
    ] {
        assert_eq!(declare(&s, vec![&s.env, code.clone()]), NOT_DECLARABLE);
        // Mixed with an allowed code, the whole call still fails.
        assert_eq!(
            declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest, code]),
            NOT_DECLARABLE
        );
    }
    assert_eq!(s.client.get_non_refundable_reasons(&s.merchant).len(), 0);
    assert!(try_request(&s, 1, RefundReasonCode::CustomerRequest).is_ok());
}

#[test]
fn failed_declaration_keeps_the_previous_list() {
    let s = setup();
    declare(&s, vec![&s.env, RefundReasonCode::DuplicateCharge]).unwrap();
    assert_eq!(
        declare(&s, vec![&s.env, RefundReasonCode::NonDelivery]),
        NOT_DECLARABLE
    );
    assert_eq!(
        s.client.get_non_refundable_reasons(&s.merchant),
        vec![&s.env, RefundReasonCode::DuplicateCharge]
    );
}

#[test]
fn duplicates_are_dropped_and_list_is_replaced() {
    let s = setup();
    declare(
        &s,
        vec![
            &s.env,
            RefundReasonCode::CustomerRequest,
            RefundReasonCode::CustomerRequest,
            RefundReasonCode::Other,
        ],
    )
    .unwrap();
    assert_eq!(
        s.client.get_non_refundable_reasons(&s.merchant),
        vec![
            &s.env,
            RefundReasonCode::CustomerRequest,
            RefundReasonCode::Other
        ]
    );

    // A new call replaces the list rather than adding to it.
    declare(&s, vec![&s.env, RefundReasonCode::Other]).unwrap();
    assert_eq!(
        s.client.get_non_refundable_reasons(&s.merchant),
        vec![&s.env, RefundReasonCode::Other]
    );
    assert!(try_request(&s, 1, RefundReasonCode::CustomerRequest).is_ok());
}

#[test]
fn empty_list_clears_the_declaration() {
    let s = setup();
    declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]).unwrap();
    assert_eq!(
        try_request(&s, 1, RefundReasonCode::CustomerRequest),
        BLOCKED
    );

    declare(&s, Vec::new(&s.env)).unwrap();
    assert_eq!(s.client.get_non_refundable_reasons(&s.merchant).len(), 0);
    assert!(try_request(&s, 1, RefundReasonCode::CustomerRequest).is_ok());
}

#[test]
fn list_length_is_capped() {
    let s = setup();
    let max = RefundContract::MAX_NON_REFUNDABLE_REASONS;

    let mut at_cap = Vec::new(&s.env);
    for id in 0..max {
        at_cap.push_back(RefundReasonCode::Custom(id));
    }
    declare(&s, at_cap.clone()).unwrap();

    // Duplicates don't count towards the cap.
    let mut with_duplicate = at_cap.clone();
    with_duplicate.push_back(RefundReasonCode::Custom(0));
    declare(&s, with_duplicate).unwrap();

    let mut over_cap = at_cap;
    over_cap.push_back(RefundReasonCode::Custom(max));
    assert_eq!(
        declare(&s, over_cap),
        Err(Error::Aux(AuxError::TooManyNonRefundableReasons))
    );
}

#[test]
fn declaration_is_per_merchant() {
    let s = setup();
    declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]).unwrap();

    let other_merchant = Address::generate(&s.env);
    assert!(try_request_from(&s, &other_merchant, 1, RefundReasonCode::CustomerRequest).is_ok());
}

#[test]
fn amendment_cannot_switch_to_a_non_refundable_reason() {
    let s = setup();
    let refund_id = try_request(&s, 1, RefundReasonCode::Other).unwrap();
    declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]).unwrap();

    assert_eq!(
        s.client.try_amend_refund_request(
            &s.merchant,
            &refund_id,
            &50,
            &String::from_str(&s.env, "changed"),
            &RefundReasonCode::CustomerRequest,
        ),
        Err(Ok(Error::Aux(AuxError::NonRefundableReason)))
    );
}

#[test]
fn existing_requests_keep_their_reason_code() {
    let s = setup();
    let refund_id = try_request(&s, 1, RefundReasonCode::CustomerRequest).unwrap();
    declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]).unwrap();

    // Declaring doesn't touch existing requests, and an amendment that keeps
    // the same code is still allowed.
    s.client.amend_refund_request(
        &s.merchant,
        &refund_id,
        &50,
        &String::from_str(&s.env, "smaller"),
        &RefundReasonCode::CustomerRequest,
    );
    s.client.approve_refund(&s.admin, &refund_id);
    s.client.process_refund(&s.admin, &refund_id);
    assert_eq!(
        s.client.get_refund(&refund_id).status,
        RefundStatus::Processed
    );
}

#[test]
fn admin_can_override_with_admin_override_policy() {
    let s = setup();
    let refund_id = try_request(&s, 1, RefundReasonCode::CustomerRequest).unwrap();
    s.client
        .reject_refund(&s.admin, &refund_id, &String::from_str(&s.env, "no"));
    declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]).unwrap();
    assert_eq!(
        try_request(&s, 1, RefundReasonCode::CustomerRequest),
        BLOCKED
    );

    // The merchant's list never binds the admin: the rejected request is
    // reinstated and paid out.
    s.client.admin_override_policy(
        &s.admin,
        &refund_id,
        &RefundStatus::Approved,
        &100,
        &String::from_str(&s.env, "policy exception"),
    );
    s.client.process_refund(&s.admin, &refund_id);

    let refund = s.client.get_refund(&refund_id);
    assert_eq!(refund.status, RefundStatus::Processed);
    assert_eq!(refund.reason_code, RefundReasonCode::CustomerRequest);
    assert_eq!(s.client.get_admin_override_history_count(), 1);
}

#[test]
fn declaration_emits_event() {
    let s = setup();
    declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]).unwrap();
    let expected = Symbol::new(&s.env, "non_refundable_reasons_set");
    let found = s.env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(&s.env, &t).ok())
            .is_some_and(|sym| sym == expected)
    });
    assert!(found);
}

#[test]
fn declaration_respects_function_pause() {
    let s = setup();
    s.client.pause_function(
        &s.admin,
        &String::from_str(&s.env, "set_non_refundable_reasons"),
        &String::from_str(&s.env, "maintenance"),
    );
    assert_eq!(
        declare(&s, vec![&s.env, RefundReasonCode::CustomerRequest]),
        Err(Error::Core(CoreError::FunctionPaused))
    );
}
