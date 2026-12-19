#![cfg(test)]
//! Tests for #973: seat changes scheduled for the next successful renewal.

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
        customer,
        merchant,
        token,
        contract_id,
        sub_id,
        env,
    }
}

#[test]
fn scheduled_change_applies_at_renewal() {
    let f = setup();
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &5);
    f.client
        .schedule_quantity_change(&f.customer, &f.sub_id, &3);

    // Nothing changes until the renewal is charged.
    assert_eq!(f.client.get_subscription_seats(&f.sub_id).quantity, 5);
    assert_eq!(f.client.get_subscription(&f.sub_id).amount, 500);

    let next_payment_at = f.client.get_subscription(&f.sub_id).next_payment_at;
    f.env.ledger().set_timestamp(next_payment_at);
    let balance_before = token::Client::new(&f.env, &f.token).balance(&f.customer);
    f.client.execute_recurring_payment(&f.sub_id);

    // The renewal bills the scheduled seat count and the change is consumed.
    assert_eq!(
        balance_before - token::Client::new(&f.env, &f.token).balance(&f.customer),
        300
    );
    assert_eq!(f.client.get_subscription_seats(&f.sub_id).quantity, 3);
    assert_eq!(f.client.get_subscription(&f.sub_id).amount, 300);
    assert_eq!(
        f.client
            .try_cancel_scheduled_quantity_change(&f.customer, &f.sub_id),
        Err(Ok(Error::Subscription(
            SubscriptionError::NoQuantityChangeScheduled
        )))
    );
}

#[test]
fn only_one_change_can_be_pending() {
    let f = setup();
    f.client
        .schedule_quantity_change(&f.customer, &f.sub_id, &3);
    assert_eq!(
        f.client
            .try_schedule_quantity_change(&f.customer, &f.sub_id, &4),
        Err(Ok(Error::Subscription(
            SubscriptionError::QuantityChangeAlreadyScheduled
        )))
    );

    f.client
        .cancel_scheduled_quantity_change(&f.customer, &f.sub_id);
    f.client
        .schedule_quantity_change(&f.customer, &f.sub_id, &4);
}

#[test]
fn immediate_update_discards_pending_change() {
    let f = setup();
    f.client
        .schedule_quantity_change(&f.customer, &f.sub_id, &3);
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &7);

    assert_eq!(
        f.client
            .try_cancel_scheduled_quantity_change(&f.customer, &f.sub_id),
        Err(Ok(Error::Subscription(
            SubscriptionError::NoQuantityChangeScheduled
        )))
    );
}

#[test]
fn change_stays_pending_when_renewal_fails() {
    let f = setup();
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &5);
    f.client
        .schedule_quantity_change(&f.customer, &f.sub_id, &3);

    // Revoke the allowance so the renewal transfer fails.
    token::Client::new(&f.env, &f.token).approve(&f.customer, &f.contract_id, &0, &10_000);
    let next_payment_at = f.client.get_subscription(&f.sub_id).next_payment_at;
    f.env.ledger().set_timestamp(next_payment_at);
    let _ = f.client.try_execute_recurring_payment(&f.sub_id);

    assert_eq!(f.client.get_subscription_seats(&f.sub_id).quantity, 5);
    // Still pending: cancelling succeeds (it does not depend on the subscription being Active).
    f.client
        .cancel_scheduled_quantity_change(&f.customer, &f.sub_id);
}

#[test]
fn schedule_rejects_invalid_requests() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_schedule_quantity_change(&stranger, &f.sub_id, &2),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(
        f.client
            .try_schedule_quantity_change(&f.customer, &f.sub_id, &0),
        Err(Ok(Error::Subscription(SubscriptionError::InvalidQuantity)))
    );
    assert_eq!(
        f.client
            .try_schedule_quantity_change(&f.customer, &999, &2),
        Err(Ok(Error::Subscription(SubscriptionError::NotFound)))
    );
    f.client
        .set_subscription_seat_bounds(&f.merchant, &f.sub_id, &Some(2), &Some(5));
    assert_eq!(
        f.client
            .try_schedule_quantity_change(&f.customer, &f.sub_id, &6),
        Err(Ok(Error::Subscription(SubscriptionError::SeatsOutOfBounds)))
    );
}
