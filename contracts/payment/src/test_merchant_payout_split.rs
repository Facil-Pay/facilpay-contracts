#![cfg(test)]

//! Issue #956: payouts split across multiple merchant addresses.

use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    token, vec, Address, Env, String, Symbol, TryFromVal, Vec,
};

use crate::{
    Currency, Error, FeatureError, PaymentContract, PaymentContractClient, PayoutFrequency,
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

fn balance(s: &Setup, who: &Address) -> i128 {
    token::Client::new(&s.env, &s.token).balance(who)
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

fn set_err(s: &Setup, recipients: Vec<(Address, u32)>) -> Option<Error> {
    s.client
        .try_set_payout_split(&s.merchant, &s.token, &recipients)
        .err()
        .and_then(|e| e.ok())
}

#[test]
fn split_is_stored_and_emits_event() {
    let s = setup();
    let a = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    let recipients = vec![&s.env, (a.clone(), 6_000u32), (b.clone(), 4_000u32)];
    s.client
        .set_payout_split(&s.merchant, &s.token, &recipients);

    assert_eq!(
        s.client.get_payout_split(&s.merchant, &s.token),
        Some(recipients)
    );
    assert!(has_event(&s.env, "payout_split_set"));
}

#[test]
fn get_returns_none_when_unset() {
    let s = setup();
    assert_eq!(s.client.get_payout_split(&s.merchant, &s.token), None);
}

#[test]
fn shares_must_sum_to_10000() {
    let s = setup();
    let a = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    let short = vec![&s.env, (a.clone(), 6_000u32), (b.clone(), 3_999u32)];
    assert_eq!(
        set_err(&s, short),
        Some(Error::Feature(FeatureError::InvalidSplitShares))
    );
    let over = vec![&s.env, (a.clone(), 6_000u32), (b.clone(), 4_001u32)];
    assert_eq!(
        set_err(&s, over),
        Some(Error::Feature(FeatureError::InvalidSplitShares))
    );
}

#[test]
fn zero_share_and_empty_split_are_rejected() {
    let s = setup();
    let a = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    let zero = vec![&s.env, (a.clone(), 10_000u32), (b.clone(), 0u32)];
    assert_eq!(
        set_err(&s, zero),
        Some(Error::Feature(FeatureError::InvalidSplitShares))
    );
    let empty: Vec<(Address, u32)> = Vec::new(&s.env);
    assert_eq!(
        set_err(&s, empty),
        Some(Error::Feature(FeatureError::InvalidSplitShares))
    );
}

#[test]
fn more_than_ten_recipients_is_rejected() {
    let s = setup();
    let mut recipients: Vec<(Address, u32)> = Vec::new(&s.env);
    for _ in 0..11 {
        recipients.push_back((Address::generate(&s.env), 909u32));
    }
    assert_eq!(
        set_err(&s, recipients),
        Some(Error::Feature(FeatureError::TooManyRecipients))
    );
}

#[test]
fn immediate_settlement_is_split_across_recipients() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Immediate, &s.token, &0);
    let a = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    s.client.set_payout_split(
        &s.merchant,
        &s.token,
        &vec![&s.env, (a.clone(), 6_000u32), (b.clone(), 4_000u32)],
    );

    pay(&s, 1_000);

    assert_eq!(balance(&s, &a), 600);
    assert_eq!(balance(&s, &b), 400);
    assert_eq!(balance(&s, &s.merchant), 0);
}

#[test]
fn scheduled_payout_is_split_and_remainder_goes_to_last_recipient() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Daily, &s.token, &0);
    let a = Address::generate(&s.env);
    let b = Address::generate(&s.env);
    let c = Address::generate(&s.env);
    s.client.set_payout_split(
        &s.merchant,
        &s.token,
        &vec![
            &s.env,
            (a.clone(), 3_333u32),
            (b.clone(), 3_333u32),
            (c.clone(), 3_334u32),
        ],
    );

    pay(&s, 1_000);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 1_000);

    s.env.ledger().set_timestamp(10_000 + DAY);
    s.client.trigger_scheduled_payout(&s.merchant);

    assert_eq!(balance(&s, &a), 333);
    assert_eq!(balance(&s, &b), 333);
    assert_eq!(balance(&s, &c), 334);
    assert_eq!(balance(&s, &s.merchant), 0);
    assert_eq!(s.client.get_accumulated_balance(&s.merchant), 0);
}

#[test]
fn split_applies_only_to_its_token() {
    let s = setup();
    s.client
        .set_payout_schedule(&s.merchant, &PayoutFrequency::Immediate, &s.token, &0);
    let a = Address::generate(&s.env);
    let other_token = s
        .env
        .register_stellar_asset_contract_v2(s.admin.clone())
        .address();
    s.client.set_payout_split(
        &s.merchant,
        &other_token,
        &vec![&s.env, (a.clone(), 10_000u32)],
    );

    pay(&s, 1_000);

    assert_eq!(balance(&s, &a), 0);
    assert_eq!(balance(&s, &s.merchant), 1_000);
}
