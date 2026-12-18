#![cfg(test)]
//! Tests for #968: minimum term commitment with an early cancellation fee.

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, token, Address, Env, String};

struct Fixture<'a> {
    client: PaymentContractClient<'a>,
    customer: Address,
    merchant: Address,
    token: Address,
    contract_id: Address,
    sub_id: u64,
    env: Env,
}

fn setup<'a>(min_cycles: u64, early_cancel_fee: i128) -> Fixture<'a> {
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
    let sub_id = client.create_subscription_v2(
        &customer,
        &merchant,
        &100,
        &token,
        &Currency::USDC,
        &1_000,
        &0,
        &0,
        &String::from_str(&env, ""),
        &SubscriptionOptions {
            trial_period_seconds: 0,
            min_cycles,
            early_cancel_fee,
        },
    );
    Fixture {
        client,
        customer,
        merchant,
        token,
        contract_id,
        sub_id,
        env,
    }
}

fn balance(f: &Fixture, who: &Address) -> i128 {
    token::Client::new(&f.env, &f.token).balance(who)
}

fn bill_one_cycle(f: &Fixture) {
    let next_payment_at = f.client.get_subscription(&f.sub_id).next_payment_at;
    f.env.ledger().set_timestamp(next_payment_at);
    f.client.execute_recurring_payment(&f.sub_id);
}

#[test]
fn fee_is_shown_until_minimum_term_is_billed() {
    let f = setup(2, 50);
    assert_eq!(f.client.get_early_cancellation_fee(&f.sub_id), 50);

    bill_one_cycle(&f);
    assert_eq!(f.client.get_early_cancellation_fee(&f.sub_id), 50);

    bill_one_cycle(&f);
    assert_eq!(f.client.get_early_cancellation_fee(&f.sub_id), 0);
}

#[test]
fn customer_cancel_inside_term_pays_fee_to_merchant() {
    let f = setup(3, 50);
    bill_one_cycle(&f);

    let customer_before = balance(&f, &f.customer);
    let merchant_before = balance(&f, &f.merchant);
    f.client.cancel_subscription(&f.customer, &f.sub_id);

    assert_eq!(customer_before - balance(&f, &f.customer), 50);
    assert_eq!(balance(&f, &f.merchant) - merchant_before, 50);
    assert_eq!(f.client.get_subscription(&f.sub_id).status, SubscriptionStatus::Cancelled);
}

#[test]
fn customer_cancel_after_minimum_term_is_free() {
    let f = setup(2, 50);
    bill_one_cycle(&f);
    bill_one_cycle(&f);

    let customer_before = balance(&f, &f.customer);
    f.client.cancel_subscription(&f.customer, &f.sub_id);

    assert_eq!(balance(&f, &f.customer), customer_before);
    assert_eq!(f.client.get_subscription(&f.sub_id).status, SubscriptionStatus::Cancelled);
}

#[test]
fn merchant_cancel_never_charges_fee() {
    let f = setup(3, 50);

    let customer_before = balance(&f, &f.customer);
    let merchant_before = balance(&f, &f.merchant);
    f.client.cancel_subscription(&f.merchant, &f.sub_id);

    assert_eq!(balance(&f, &f.customer), customer_before);
    assert_eq!(balance(&f, &f.merchant), merchant_before);
}

#[test]
fn transferred_subscription_keeps_remaining_commitment() {
    let f = setup(3, 50);
    bill_one_cycle(&f);

    let new_customer = Address::generate(&f.env);
    token::StellarAssetClient::new(&f.env, &f.token).mint(&new_customer, &1_000_000);
    token::Client::new(&f.env, &f.token).approve(
        &new_customer,
        &f.contract_id,
        &1_000_000,
        &10_000,
    );
    f.client
        .transfer_subscription(&f.customer, &f.sub_id, &new_customer);

    assert_eq!(f.client.get_early_cancellation_fee(&f.sub_id), 50);

    let new_customer_before = balance(&f, &new_customer);
    f.client.cancel_subscription(&new_customer, &f.sub_id);
    assert_eq!(new_customer_before - balance(&f, &new_customer), 50);
}

#[test]
fn unpaid_fee_keeps_subscription_active() {
    let f = setup(3, 50);
    token::Client::new(&f.env, &f.token).approve(&f.customer, &f.contract_id, &0, &10_000);

    assert_eq!(
        f.client.try_cancel_subscription(&f.customer, &f.sub_id),
        Err(Ok(Error::Subscription(SubscriptionError::EarlyCancellationFeeUnpaid)))
    );
    assert_eq!(f.client.get_subscription(&f.sub_id).status, SubscriptionStatus::Active);
}

#[test]
fn fee_without_commitment_is_rejected() {
    let f = setup(0, 0);
    assert_eq!(
        f.client.try_create_subscription_v2(
            &f.customer,
            &f.merchant,
            &100,
            &f.token,
            &Currency::USDC,
            &1_000,
            &0,
            &0,
            &String::from_str(&f.env, ""),
            &SubscriptionOptions {
                trial_period_seconds: 0,
                min_cycles: 0,
                early_cancel_fee: 10,
            },
        ),
        Err(Ok(Error::Basic(BasicError::InvalidInput)))
    );
}

#[test]
fn negative_fee_is_rejected() {
    let f = setup(0, 0);
    assert_eq!(
        f.client.try_create_subscription_v2(
            &f.customer,
            &f.merchant,
            &100,
            &f.token,
            &Currency::USDC,
            &1_000,
            &0,
            &0,
            &String::from_str(&f.env, ""),
            &SubscriptionOptions {
                trial_period_seconds: 0,
                min_cycles: 2,
                early_cancel_fee: -1,
            },
        ),
        Err(Ok(Error::Basic(BasicError::InvalidAmount)))
    );
}

#[test]
fn fee_lookup_for_unknown_subscription_fails() {
    let f = setup(3, 50);
    assert_eq!(
        f.client.try_get_early_cancellation_fee(&999),
        Err(Ok(Error::Subscription(SubscriptionError::NotFound)))
    );
}
