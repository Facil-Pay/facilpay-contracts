#![cfg(test)]
//! Tests for #957: read-only proration preview for seat quantity changes.

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, token, Address, Env, String};

struct Fixture<'a> {
    client: PaymentContractClient<'a>,
    customer: Address,
    merchant: Address,
    token: Address,
    sub_id: u64,
    env: Env,
}

fn setup<'a>(proration: bool) -> Fixture<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    client.initialize(&Address::generate(&env));
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    token::StellarAssetClient::new(&env, &token).mint(&customer, &1_000_000);
    token::Client::new(&env, &token).approve(&customer, &contract_id, &1_000_000, &10_000);
    let sub_id = client.create_subscription(
        &customer,
        &merchant,
        &100,
        &token,
        &Currency::USDC,
        &1_000,
        &0,
        &0,
        &String::from_str(&env, ""),
        &0,
    );
    if proration {
        client.set_subscription_proration(&customer, &sub_id, &true);
    }
    Fixture {
        client,
        customer,
        merchant,
        token,
        sub_id,
        env,
    }
}

fn merchant_balance(f: &Fixture) -> i128 {
    token::Client::new(&f.env, &f.token).balance(&f.merchant)
}

#[test]
fn quote_charge_matches_amount_actually_charged() {
    let f = setup(true);
    f.env.ledger().set_timestamp(1_500);
    let next_payment_at = f.client.get_subscription(&f.sub_id).next_payment_at;
    let remaining = next_payment_at - 1_500;
    // (300 - 100) * remaining / 1000
    let expected = 200 * remaining as i128 / 1_000;

    let (charge, credit) = f.client.quote_quantity_change(&f.sub_id, &3);
    assert_eq!((charge, credit), (expected, 0));

    let before = merchant_balance(&f);
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &3);
    assert_eq!(merchant_balance(&f) - before, charge);
}

#[test]
fn quote_credit_matches_seat_credit_stored() {
    let f = setup(true);
    f.env.ledger().set_timestamp(1_500);
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &3);

    let (charge, credit) = f.client.quote_quantity_change(&f.sub_id, &1);
    assert_eq!(charge, 0);
    assert!(credit > 0);

    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &1);
    assert_eq!(f.client.get_subscription_seat_credit(&f.sub_id), credit);
}

#[test]
fn quote_is_read_only() {
    let f = setup(true);
    f.env.ledger().set_timestamp(1_500);
    let before = merchant_balance(&f);
    let seats_before = f.client.get_subscription_seats(&f.sub_id);

    f.client.quote_quantity_change(&f.sub_id, &5);

    assert_eq!(merchant_balance(&f), before);
    assert_eq!(f.client.get_subscription_seats(&f.sub_id), seats_before);
    assert_eq!(f.client.get_subscription_seat_credit(&f.sub_id), 0);
}

#[test]
fn quote_is_zero_without_proration() {
    let f = setup(false);
    f.env.ledger().set_timestamp(1_500);
    assert_eq!(f.client.quote_quantity_change(&f.sub_id, &3), (0, 0));
}

#[test]
fn quote_validates_like_update() {
    let f = setup(true);
    f.client
        .set_subscription_seat_bounds(&f.merchant, &f.sub_id, &Some(2), &Some(5));
    assert_eq!(
        f.client.try_quote_quantity_change(&f.sub_id, &6),
        Err(Ok(Error::Subscription(SubscriptionError::SeatsOutOfBounds)))
    );
    assert_eq!(
        f.client.try_quote_quantity_change(&f.sub_id, &1),
        Err(Ok(Error::Subscription(SubscriptionError::SeatsOutOfBounds)))
    );
    assert_eq!(
        f.client.try_quote_quantity_change(&f.sub_id, &0),
        Err(Ok(Error::Subscription(SubscriptionError::InvalidQuantity)))
    );
    assert_eq!(
        f.client.try_quote_quantity_change(&999, &2),
        Err(Ok(Error::Subscription(SubscriptionError::NotFound)))
    );
}

#[test]
fn quote_rejects_inactive_subscription() {
    let f = setup(true);
    f.client.cancel_subscription(&f.customer, &f.sub_id);
    assert_eq!(
        f.client.try_quote_quantity_change(&f.sub_id, &2),
        Err(Ok(Error::Subscription(SubscriptionError::NotActive)))
    );
}
