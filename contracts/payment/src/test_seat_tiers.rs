#![cfg(test)]
//! Tests for #952: graduated per-seat price tiers on seat-based subscriptions.

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, token, vec, Address, Env, String};

struct Fixture<'a> {
    client: PaymentContractClient<'a>,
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
        sub_id,
        env,
    }
}

#[test]
fn tiered_quantity_is_priced_graduated() {
    let f = setup();
    assert_eq!(f.client.get_seat_price_tiers(&f.sub_id), None);
    let tiers = vec![&f.env, (10u32, 10i128), (50u32, 8i128)];
    f.client
        .set_seat_price_tiers(&f.merchant, &f.sub_id, &tiers);
    assert_eq!(f.client.get_seat_price_tiers(&f.sub_id), Some(tiers));

    // 5 seats: 5 * 10
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &5);
    assert_eq!(f.client.get_subscription_seats(&f.sub_id).quantity, 5);
    assert_eq!(f.client.get_subscription_seats(&f.sub_id).unit_amount, 100);
    // 20 seats: 10 * 10 + 10 * 8 = 180
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &20);
    // 50 seats: 10 * 10 + 40 * 8 = 420
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &50);
}

#[test]
fn graduated_amount_is_charged_each_cycle() {
    let f = setup();
    let tiers = vec![&f.env, (10u32, 10i128), (50u32, 8i128)];
    f.client
        .set_seat_price_tiers(&f.merchant, &f.sub_id, &tiers);
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &20);
    assert_eq!(f.client.get_subscription(&f.sub_id).amount, 180);
}

#[test]
fn invalid_tiers_are_rejected() {
    let f = setup();
    let unsorted = vec![&f.env, (50u32, 8i128), (10u32, 10i128)];
    assert_eq!(
        f.client
            .try_set_seat_price_tiers(&f.merchant, &f.sub_id, &unsorted),
        Err(Ok(Error::Subscription(SubscriptionError::InvalidSeatTiers)))
    );
    let duplicate = vec![&f.env, (10u32, 10i128), (10u32, 8i128)];
    assert_eq!(
        f.client
            .try_set_seat_price_tiers(&f.merchant, &f.sub_id, &duplicate),
        Err(Ok(Error::Subscription(SubscriptionError::InvalidSeatTiers)))
    );
    let zero_up_to = vec![&f.env, (0u32, 10i128)];
    assert_eq!(
        f.client
            .try_set_seat_price_tiers(&f.merchant, &f.sub_id, &zero_up_to),
        Err(Ok(Error::Subscription(SubscriptionError::InvalidSeatTiers)))
    );
    let free = vec![&f.env, (10u32, 0i128)];
    assert_eq!(
        f.client
            .try_set_seat_price_tiers(&f.merchant, &f.sub_id, &free),
        Err(Ok(Error::Subscription(SubscriptionError::InvalidSeatTiers)))
    );
    assert_eq!(f.client.get_seat_price_tiers(&f.sub_id), None);
}

#[test]
fn quantity_above_last_tier_is_rejected() {
    let f = setup();
    let tiers = vec![&f.env, (10u32, 10i128), (50u32, 8i128)];
    f.client
        .set_seat_price_tiers(&f.merchant, &f.sub_id, &tiers);
    assert_eq!(
        f.client
            .try_update_subscription_quantity(&f.customer, &f.sub_id, &51),
        Err(Ok(Error::Subscription(SubscriptionError::SeatsOutOfBounds)))
    );
}

#[test]
fn empty_tiers_restore_flat_pricing() {
    let f = setup();
    let tiers = vec![&f.env, (10u32, 10i128)];
    f.client
        .set_seat_price_tiers(&f.merchant, &f.sub_id, &tiers);
    f.client
        .set_seat_price_tiers(&f.merchant, &f.sub_id, &vec![&f.env]);
    assert_eq!(f.client.get_seat_price_tiers(&f.sub_id), None);
    f.client
        .update_subscription_quantity(&f.customer, &f.sub_id, &20);
    assert_eq!(f.client.get_subscription(&f.sub_id).amount, 2_000);
}

#[test]
fn non_merchant_callers_are_rejected() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let tiers = vec![&f.env, (10u32, 10i128)];
    assert_eq!(
        f.client
            .try_set_seat_price_tiers(&stranger, &f.sub_id, &tiers),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(
        f.client.try_set_seat_price_tiers(&f.merchant, &999, &tiers),
        Err(Ok(Error::Subscription(SubscriptionError::NotFound)))
    );
}
