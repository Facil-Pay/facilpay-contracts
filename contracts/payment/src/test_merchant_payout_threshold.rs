#![cfg(test)]

//! Issue #954: minimum payout threshold for scheduled payouts.

use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    token, Address, Env, String, Symbol, TryFromVal,
};

use crate::{
    Currency, Error, FeatureExtError, PaymentContract, PaymentContractClient, PayoutFrequency,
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

#[test]
fn below_threshold_defers_payout_and_keeps_balance() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &1_000);
    pay(&s, 400);

    s.env.ledger().set_timestamp(10_000 + DAY);
    s.client.trigger_scheduled_payout(&s.merchant);

    assert_eq!(merchant_balance(&s), 0);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 400);
    assert!(has_event(&s.env, "payout_deferred"));
    // The schedule still rolls forward by one period
    let schedule = s.client.get_payout_schedule(&s.merchant).unwrap();
    assert_eq!(schedule.next_payout_at, 10_000 + 2 * DAY);
}

#[test]
fn deferred_balance_is_paid_once_threshold_is_reached() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &1_000);
    pay(&s, 400);
    s.env.ledger().set_timestamp(10_000 + DAY);
    s.client.trigger_scheduled_payout(&s.merchant);

    pay(&s, 700);
    s.env.ledger().set_timestamp(10_000 + 2 * DAY);
    s.client.trigger_scheduled_payout(&s.merchant);

    assert_eq!(merchant_balance(&s), 1_100);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 0);
}

#[test]
fn balance_equal_to_threshold_is_paid_out() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &1_000);
    pay(&s, 1_000);

    s.env.ledger().set_timestamp(10_000 + DAY);
    s.client.trigger_scheduled_payout(&s.merchant);

    assert_eq!(merchant_balance(&s), 1_000);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 0);
    assert!(!has_event(&s.env, "payout_deferred"));
}

#[test]
fn threshold_defaults_to_zero_and_rejects_negative_values() {
    let s = setup();
    assert_eq!(s.client.get_min_payout_amount(&s.merchant), 0);

    assert_eq!(
        s.client
            .try_set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &-1)
            .err()
            .and_then(|e| e.ok()),
        Some(Error::FeatureExt(FeatureExtError::InvalidMinPayoutAmount))
    );
    assert!(s.client.get_payout_schedule(&s.merchant).is_none());
}
