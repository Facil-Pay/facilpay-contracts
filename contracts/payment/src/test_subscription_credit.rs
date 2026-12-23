#![cfg(test)]
//! Tests for #975: merchant-issued service credits on subscriptions.

use super::*;
use soroban_sdk::{
    testutils::Address as _, testutils::Ledger, token, Address, Env, String, Symbol,
};

struct Fixture<'a> {
    client: PaymentContractClient<'a>,
    token: Address,
    customer: Address,
    merchant: Address,
    sub_id: u64,
    env: Env,
}

fn setup<'a>() -> Fixture<'a> {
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
    // Amount 100, interval 1_000: first renewal is due at t = 2_000.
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
    Fixture {
        client,
        token,
        customer,
        merchant,
        sub_id,
        env,
    }
}

#[test]
fn granted_credits_accumulate() {
    let f = setup();
    let reason = Symbol::new(&f.env, "outage");
    assert_eq!(f.client.get_subscription_credit(&f.sub_id), 0);
    f.client
        .grant_subscription_credit(&f.merchant, &f.sub_id, &30, &reason);
    f.client
        .grant_subscription_credit(&f.merchant, &f.sub_id, &20, &reason);
    assert_eq!(f.client.get_subscription_credit(&f.sub_id), 50);
}

#[test]
fn invalid_grants_are_rejected() {
    let f = setup();
    let reason = Symbol::new(&f.env, "outage");
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_grant_subscription_credit(&stranger, &f.sub_id, &10, &reason),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(
        f.client
            .try_grant_subscription_credit(&f.merchant, &f.sub_id, &0, &reason),
        Err(Ok(Error::Basic(BasicError::InvalidAmount)))
    );
    assert_eq!(
        f.client
            .try_grant_subscription_credit(&f.merchant, &999, &10, &reason),
        Err(Ok(Error::Subscription(SubscriptionError::NotFound)))
    );
    assert_eq!(f.client.get_subscription_credit(&f.sub_id), 0);
}

#[test]
fn credit_covers_renewal_before_customer_is_charged() {
    let f = setup();
    let token = token::Client::new(&f.env, &f.token);
    let reason = Symbol::new(&f.env, "outage");
    f.client
        .grant_subscription_credit(&f.merchant, &f.sub_id, &60, &reason);

    let customer_before = token.balance(&f.customer);
    let merchant_before = token.balance(&f.merchant);
    f.env.ledger().set_timestamp(2_000);
    f.client.execute_recurring_payment(&f.sub_id);

    // 60 of the 100 renewal is covered by credit; only 40 is charged.
    assert_eq!(customer_before - token.balance(&f.customer), 40);
    assert_eq!(token.balance(&f.merchant) - merchant_before, 40);
    assert_eq!(f.client.get_subscription_credit(&f.sub_id), 0);
}

#[test]
fn credit_larger_than_renewal_is_spread_over_cycles() {
    let f = setup();
    let token = token::Client::new(&f.env, &f.token);
    let reason = Symbol::new(&f.env, "outage");
    f.client
        .grant_subscription_credit(&f.merchant, &f.sub_id, &150, &reason);

    let customer_before = token.balance(&f.customer);
    f.env.ledger().set_timestamp(2_000);
    f.client.execute_recurring_payment(&f.sub_id);
    // First cycle is fully covered: no funds move.
    assert_eq!(token.balance(&f.customer), customer_before);
    assert_eq!(f.client.get_subscription_credit(&f.sub_id), 50);

    // Second cycle uses the remaining 50 and charges 50.
    f.env.ledger().set_timestamp(3_000);
    f.client.execute_recurring_payment(&f.sub_id);
    assert_eq!(customer_before - token.balance(&f.customer), 50);
    assert_eq!(f.client.get_subscription_credit(&f.sub_id), 0);
}

#[test]
fn grants_are_rejected_once_cancelled() {
    let f = setup();
    let reason = Symbol::new(&f.env, "outage");
    f.client.cancel_subscription(&f.customer, &f.sub_id);
    assert_eq!(
        f.client
            .try_grant_subscription_credit(&f.merchant, &f.sub_id, &10, &reason),
        Err(Ok(Error::Subscription(SubscriptionError::NotActive)))
    );
}
