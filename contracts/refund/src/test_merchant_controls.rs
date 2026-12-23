#![cfg(test)]
//! Voucher redemption history, notice-period reserve withdrawals, refund
//! policy terms hashes and per-merchant refund pauses.

use super::*;
use soroban_sdk::testutils::{Address as _, Events, Ledger};
use soroban_sdk::{token, Address, BytesN, Env, String, Symbol, TryFromVal};

const EXPIRY: u64 = 100_000;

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

    let merchant = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let sac = token::StellarAssetClient::new(&env, &token);
    sac.mint(&contract_id, &1_000_000);
    sac.mint(&merchant, &100_000);

    Setup {
        customer: Address::generate(&env),
        env,
        client,
        admin,
        merchant,
        token,
    }
}

fn request(s: &Setup, payment_id: u64, amount: i128) -> u64 {
    s.client.request_refund(
        &s.merchant,
        &payment_id,
        &s.customer,
        &amount,
        &amount,
        &s.token,
        &String::from_str(&s.env, "store credit"),
        &RefundReasonCode::CustomerRequest,
        &s.env.ledger().timestamp(),
    )
}

fn issue_voucher(s: &Setup, payment_id: u64, amount: i128) -> u64 {
    let refund_id = request(s, payment_id, amount);
    s.client.approve_refund(&s.admin, &refund_id);
    s.client.issue_refund_voucher(&s.admin, &refund_id, &EXPIRY)
}

fn has_event(env: &Env, name: &str) -> bool {
    let expected = Symbol::new(env, name);
    env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(env, &t).ok())
            .is_some_and(|s| s == expected)
    })
}

// ── Voucher redemption history ───────────────────────────────────────────

#[test]
fn partial_redemptions_are_recorded_in_order() {
    let s = setup();
    let voucher_id = issue_voucher(&s, 1, 1_000);

    s.env.ledger().set_timestamp(2_000);
    s.client
        .redeem_voucher_amount_for_payment(&s.customer, &voucher_id, &300, &77);
    s.env.ledger().set_timestamp(3_000);
    s.client
        .redeem_voucher_amount(&s.customer, &voucher_id, &200);

    let history = s.client.get_voucher_redemptions(&voucher_id, &0, &10);
    assert_eq!(history.len(), 2);
    let first = history.get(0).unwrap();
    assert_eq!(first.amount, 300);
    assert_eq!(first.remaining_balance, 700);
    assert_eq!(first.timestamp, 2_000);
    assert_eq!(first.payment_id, Some(77));
    let second = history.get(1).unwrap();
    assert_eq!(second.amount, 200);
    assert_eq!(second.remaining_balance, 500);
    assert_eq!(second.payment_id, None);

    let page = s.client.get_voucher_redemptions(&voucher_id, &1, &1);
    assert_eq!(page.len(), 1);
    assert_eq!(page.get(0).unwrap().amount, 200);
    assert_eq!(s.client.get_voucher_redemption_count(&voucher_id), 2);
}

#[test]
fn full_redemption_records_the_payment() {
    let s = setup();
    let voucher_id = issue_voucher(&s, 1, 1_000);
    s.client
        .redeem_voucher_amount(&s.customer, &voucher_id, &400);
    s.client
        .redeem_refund_voucher(&s.customer, &voucher_id, &55);

    let history = s.client.get_voucher_redemptions(&voucher_id, &0, &10);
    assert_eq!(history.len(), 2);
    let last = history.get(1).unwrap();
    assert_eq!(last.amount, 600);
    assert_eq!(last.remaining_balance, 0);
    assert_eq!(last.payment_id, Some(55));
}

#[test]
fn history_is_bounded_and_keeps_the_newest() {
    let s = setup();
    let max = RefundContract::MAX_VOUCHER_REDEMPTION_HISTORY;
    let voucher_id = issue_voucher(&s, 1, 10_000);
    for _ in 0..(max + 5) {
        s.client.redeem_voucher_amount(&s.customer, &voucher_id, &1);
    }

    assert_eq!(
        s.client.get_voucher_redemption_count(&voucher_id),
        (max + 5) as u64
    );
    let history = s.client.get_voucher_redemptions(&voucher_id, &0, &1_000);
    assert_eq!(history.len(), max);
    // Oldest retained is the 6th redemption: remaining 10_000 - 6.
    assert_eq!(history.get(0).unwrap().remaining_balance, 10_000 - 6);
    assert_eq!(
        history.get(max - 1).unwrap().remaining_balance,
        10_000 - (max as i128 + 5)
    );
    assert_eq!(
        s.client
            .get_voucher_redemptions(&voucher_id, &max, &10)
            .len(),
        0
    );
}

#[test]
fn merged_voucher_starts_its_own_history() {
    let s = setup();
    let a = issue_voucher(&s, 1, 500);
    let b = issue_voucher(&s, 2, 500);
    s.client.redeem_voucher_amount(&s.customer, &a, &100);

    let merged = s
        .client
        .merge_vouchers(&s.customer, &soroban_sdk::vec![&s.env, a, b]);
    s.client.redeem_voucher_amount(&s.customer, &merged, &50);

    assert_eq!(s.client.get_voucher_redemptions(&a, &0, &10).len(), 1);
    assert_eq!(s.client.get_voucher_redemptions(&b, &0, &10).len(), 0);
    let merged_history = s.client.get_voucher_redemptions(&merged, &0, &10);
    assert_eq!(merged_history.len(), 1);
    assert_eq!(merged_history.get(0).unwrap().amount, 50);
}

#[test]
fn history_of_unknown_voucher_errors() {
    let s = setup();
    let err = s
        .client
        .try_get_voucher_redemptions(&999, &0, &10)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Ext(ExtError::VoucherNotFound));
}

// ── Notice-period reserve withdrawals ────────────────────────────────────

#[test]
fn notice_blocks_immediate_withdrawal() {
    let s = setup();
    s.client
        .deposit_refund_reserve(&s.merchant, &s.token, &5_000);
    s.client.set_reserve_withdrawal_notice(&s.admin, &3_600);
    assert!(has_event(&s.env, "reserve_withdrawal_notice_set"));

    let err = s
        .client
        .try_withdraw_refund_reserve(&s.merchant, &s.token, &100)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Aux(AuxError::ReserveWithdrawalNoticeRequired));
}

#[test]
fn request_then_execute_after_notice() {
    let s = setup();
    s.client
        .deposit_refund_reserve(&s.merchant, &s.token, &5_000);
    s.client.set_reserve_withdrawal_notice(&s.admin, &3_600);

    let id = s
        .client
        .request_reserve_withdrawal(&s.merchant, &s.token, &2_000);
    assert!(has_event(&s.env, "reserve_withdrawal_requested"));
    let req = s.client.get_reserve_withdrawal(&id).unwrap();
    assert_eq!(req.executable_at, 1_000 + 3_600);

    let early = s
        .client
        .try_execute_reserve_withdrawal(&s.merchant, &id)
        .unwrap_err()
        .unwrap();
    assert_eq!(early, Error::Aux(AuxError::ReserveWithdrawalNotReady));

    s.env.ledger().set_timestamp(1_000 + 3_600);
    let before = token::Client::new(&s.env, &s.token).balance(&s.merchant);
    let new_balance = s.client.execute_reserve_withdrawal(&s.merchant, &id);
    assert!(has_event(&s.env, "reserve_withdrawal_executed"));
    assert_eq!(new_balance, 3_000);
    assert_eq!(
        token::Client::new(&s.env, &s.token).balance(&s.merchant),
        before + 2_000
    );
    assert_eq!(
        s.client
            .get_pending_reserve_withdrawals(&s.merchant, &s.token),
        0
    );
    assert!(s.client.get_reserve_withdrawal(&id).is_none());
}

#[test]
fn pending_withdrawals_reduce_available_balance() {
    let s = setup();
    s.client
        .deposit_refund_reserve(&s.merchant, &s.token, &5_000);
    s.client.set_reserve_withdrawal_notice(&s.admin, &60);

    s.client
        .request_reserve_withdrawal(&s.merchant, &s.token, &4_000);
    assert_eq!(
        s.client.get_available_refund_reserve(&s.merchant, &s.token),
        1_000
    );
    let err = s
        .client
        .try_request_reserve_withdrawal(&s.merchant, &s.token, &1_001)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Ext(ExtError::InsufficientRefundReserve));
    s.client
        .request_reserve_withdrawal(&s.merchant, &s.token, &1_000);
}

#[test]
fn cancel_releases_the_pending_amount() {
    let s = setup();
    s.client
        .deposit_refund_reserve(&s.merchant, &s.token, &5_000);
    s.client.set_reserve_withdrawal_notice(&s.admin, &60);
    let id = s
        .client
        .request_reserve_withdrawal(&s.merchant, &s.token, &5_000);

    let other = Address::generate(&s.env);
    let err = s
        .client
        .try_cancel_reserve_withdrawal(&other, &id)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Core(CoreError::Unauthorized));

    s.client.cancel_reserve_withdrawal(&s.merchant, &id);
    assert!(has_event(&s.env, "reserve_withdrawal_cancelled"));
    assert_eq!(
        s.client.get_available_refund_reserve(&s.merchant, &s.token),
        5_000
    );
    let gone = s
        .client
        .try_execute_reserve_withdrawal(&s.merchant, &id)
        .unwrap_err()
        .unwrap();
    assert_eq!(gone, Error::Aux(AuxError::ReserveWithdrawalNotFound));
}

#[test]
fn immediate_withdrawal_without_notice_respects_pending() {
    let s = setup();
    s.client
        .deposit_refund_reserve(&s.merchant, &s.token, &5_000);
    // Notice of 0: requests execute straight away, immediate withdrawal allowed.
    s.client
        .request_reserve_withdrawal(&s.merchant, &s.token, &4_500);
    let err = s
        .client
        .try_withdraw_refund_reserve(&s.merchant, &s.token, &600)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Ext(ExtError::InsufficientRefundReserve));
    s.client
        .withdraw_refund_reserve(&s.merchant, &s.token, &500);
}

// ── Refund policy terms hash ─────────────────────────────────────────────

fn one_tier(env: &Env) -> soroban_sdk::Vec<RefundTier> {
    soroban_sdk::vec![
        env,
        RefundTier {
            days_from_purchase: 30,
            max_refund_bps: 10_000,
        }
    ]
}

#[test]
fn terms_hash_is_versioned_and_returned() {
    let s = setup();
    s.client.set_refund_policy(&s.merchant, &one_tier(&s.env));
    // Setting the hash already in place (none) changes nothing and returns
    // the current version.
    let v1 = s.client.set_refund_policy_terms_hash(&s.merchant, &None);

    let hash = BytesN::from_array(&s.env, &[7u8; 32]);
    let v2 = s
        .client
        .set_refund_policy_terms_hash(&s.merchant, &Some(hash.clone()));
    assert_eq!(v2, v1 + 1);
    assert!(has_event(&s.env, "refund_policy_terms_hash_set"));

    let effective = s.client.get_effective_refund_policy(&s.merchant).unwrap();
    assert_eq!(effective.terms_hash, Some(hash.clone()));
    let stored = s
        .client
        .get_refund_policy_version(&s.merchant, &v2)
        .unwrap();
    assert_eq!(stored.policy.terms_hash, Some(hash.clone()));

    // Same hash: no new version.
    let same = s
        .client
        .set_refund_policy_terms_hash(&s.merchant, &Some(hash.clone()));
    assert_eq!(same, v2);

    // Tier changes keep the hash.
    s.client.set_refund_policy(&s.merchant, &one_tier(&s.env));
    let effective = s.client.get_effective_refund_policy(&s.merchant).unwrap();
    assert_eq!(effective.terms_hash, Some(hash));

    // Clearing is a change too.
    let v4 = s.client.set_refund_policy_terms_hash(&s.merchant, &None);
    assert_eq!(v4, v2 + 2);
    let effective = s.client.get_effective_refund_policy(&s.merchant).unwrap();
    assert_eq!(effective.terms_hash, None);
}

#[test]
fn terms_hash_needs_a_policy() {
    let s = setup();
    let err = s
        .client
        .try_set_refund_policy_terms_hash(&s.merchant, &None)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Core(CoreError::PolicyNotFound));
}

// ── Per-merchant refund pause ────────────────────────────────────────────

#[test]
fn paused_merchant_rejects_new_requests_but_existing_continue() {
    let s = setup();
    let open = request(&s, 1, 100);

    s.client.pause_merchant_refunds(&s.admin, &s.merchant, &42);
    assert!(has_event(&s.env, "merchant_refund_paused"));
    let state = s
        .client
        .get_merchant_refund_pause_state(&s.merchant)
        .unwrap();
    assert_eq!(state.reason_code, 42);
    assert_eq!(state.paused_by, s.admin);

    let err = s
        .client
        .try_request_refund(
            &s.merchant,
            &2,
            &s.customer,
            &100,
            &100,
            &s.token,
            &String::from_str(&s.env, "x"),
            &RefundReasonCode::CustomerRequest,
            &s.env.ledger().timestamp(),
        )
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Aux(AuxError::MerchantRefundsPaused));

    // The request made before the pause still goes through.
    s.client.approve_refund(&s.admin, &open);

    // Other merchants are unaffected.
    let other = Address::generate(&s.env);
    s.client.request_refund(
        &other,
        &3,
        &s.customer,
        &100,
        &100,
        &s.token,
        &String::from_str(&s.env, "x"),
        &RefundReasonCode::CustomerRequest,
        &s.env.ledger().timestamp(),
    );

    s.client.unpause_merchant_refunds(&s.admin, &s.merchant);
    assert!(has_event(&s.env, "merchant_refund_unpaused"));
    assert!(s
        .client
        .get_merchant_refund_pause_state(&s.merchant)
        .is_none());
    request(&s, 4, 100);
}

#[test]
fn pause_errors() {
    let s = setup();
    let not_admin = Address::generate(&s.env);
    assert!(s
        .client
        .try_pause_merchant_refunds(&not_admin, &s.merchant, &1)
        .is_err());

    let err = s
        .client
        .try_unpause_merchant_refunds(&s.admin, &s.merchant)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Aux(AuxError::MerchantRefundsNotPaused));

    s.client.pause_merchant_refunds(&s.admin, &s.merchant, &1);
    let err = s
        .client
        .try_pause_merchant_refunds(&s.admin, &s.merchant, &2)
        .unwrap_err()
        .unwrap();
    assert_eq!(err, Error::Aux(AuxError::MerchantRefundsAlreadyPaused));
}
