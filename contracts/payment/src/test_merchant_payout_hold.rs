#![cfg(test)]

//! Issue #963: admin payout hold for merchants under review.

use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    token, Address, Env, String, Symbol, TryFromVal,
};

use crate::{
    BasicError, Currency, Error, FeatureExtError, PaymentContract, PaymentContractClient,
    PaymentError, PayoutFrequency,
};

const DAY: u64 = 86_400;

struct Setup<'a> {
    env: Env,
    client: PaymentContractClient<'a>,
    admin: Address,
    customer: Address,
    merchant: Address,
    token: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(10_000);
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token).mint(&customer, &1_000_000);
    token::Client::new(&env, &token).approve(&customer, &contract_id, &1_000_000, &100_000);

    Setup {
        merchant: Address::generate(&env),
        env,
        client,
        admin,
        customer,
        token,
    }
}

fn pay(s: &Setup, amount: i128) {
    let payment_id = s.client.create_payment(
        &s.customer,
        &s.merchant,
        &amount,
        &s.token,
        &Currency::USDC,
        &0,
        &String::from_str(&s.env, ""),
    );
    s.client.complete_payment(&s.admin, &payment_id);
}

fn merchant_balance(s: &Setup) -> i128 {
    token::Client::new(&s.env, &s.token).balance(&s.merchant)
}

fn has_event(env: &Env, name: &str) -> bool {
    let expected = Symbol::new(env, name);
    env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(env, &t).ok())
            .is_some_and(|sym| sym == expected)
    })
}

fn trigger_err(s: &Setup) -> Option<Error> {
    s.client
        .try_trigger_scheduled_payout(&s.merchant)
        .err()
        .and_then(|e| e.ok())
}

#[test]
fn held_settlement_accumulates_and_is_visible_in_balance() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &0);
    s.client.hold_merchant_payouts(&s.admin, &s.merchant, &7);

    pay(&s, 1_000);

    assert_eq!(merchant_balance(&s), 0);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 1_000);
    assert!(has_event(&s.env, "merchant_payouts_held"));
}

#[test]
fn held_immediate_schedule_still_accumulates() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Immediate, &s.token, &0);
    s.client.hold_merchant_payouts(&s.admin, &s.merchant, &7);

    pay(&s, 500);

    assert_eq!(merchant_balance(&s), 0);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 500);
}

#[test]
fn held_trigger_is_rejected_then_pays_out_after_release() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &0);
    s.client.hold_merchant_payouts(&s.admin, &s.merchant, &7);
    pay(&s, 1_000);

    s.env.ledger().set_timestamp(10_000 + DAY);
    assert_eq!(
        trigger_err(&s),
        Some(Error::FeatureExt(FeatureExtError::PayoutsHeld))
    );
    assert_eq!(merchant_balance(&s), 0);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 1_000);

    s.client.release_merchant_payouts(&s.admin, &s.merchant);
    assert!(has_event(&s.env, "merchant_payouts_released"));

    s.client.trigger_scheduled_payout(&s.merchant);
    assert_eq!(merchant_balance(&s), 1_000);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 0);
}

#[test]
fn held_merchant_cannot_release_rolling_reserve() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &0);
    s.client.hold_merchant_payouts(&s.admin, &s.merchant, &7);

    let res = s.client.try_release_rolling_reserve(&s.merchant);
    assert_eq!(
        res.err().and_then(|e| e.ok()),
        Some(Error::FeatureExt(FeatureExtError::PayoutsHeld))
    );
}

#[test]
fn hold_requires_admin_and_a_payout_schedule() {
    let s = setup();
    let stranger = Address::generate(&s.env);

    assert_eq!(
        s.client
            .try_hold_merchant_payouts(&stranger, &s.merchant, &7)
            .err()
            .and_then(|e| e.ok()),
        Some(Error::Basic(BasicError::Unauthorized))
    );
    assert_eq!(
        s.client
            .try_hold_merchant_payouts(&s.admin, &s.merchant, &7)
            .err()
            .and_then(|e| e.ok()),
        Some(Error::Payment(PaymentError::PayoutScheduleNotFound))
    );
}

#[test]
fn double_hold_and_release_without_hold_are_rejected() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &0);

    assert_eq!(
        s.client
            .try_release_merchant_payouts(&s.admin, &s.merchant)
            .err()
            .and_then(|e| e.ok()),
        Some(Error::FeatureExt(FeatureExtError::PayoutsNotHeld))
    );

    s.client.hold_merchant_payouts(&s.admin, &s.merchant, &7);
    assert_eq!(
        s.client
            .try_hold_merchant_payouts(&s.admin, &s.merchant, &9)
            .err()
            .and_then(|e| e.ok()),
        Some(Error::FeatureExt(FeatureExtError::PayoutsAlreadyHeld))
    );
}
