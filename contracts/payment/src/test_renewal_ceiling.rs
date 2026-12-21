#![cfg(test)]
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Env, String,
};

use crate::{
    BasicError, Currency, Error, PaymentContract, PaymentContractClient, SubscriptionError,
    SubscriptionStatus, RENEWAL_APPROVAL_GRACE_SECONDS,
};

fn setup() -> (Env, PaymentContractClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);
    (env, client)
}

/// Creates a 500-unit, 1-day subscription starting at t=1000 and returns its id and token.
fn setup_subscription(
    env: &Env,
    client: &PaymentContractClient<'_>,
    customer: &Address,
    merchant: &Address,
) -> (u64, Address) {
    let token_admin = Address::generate(env);
    let token_address = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();

    env.ledger().set_timestamp(1000);
    let sub_id = client.create_subscription(
        customer,
        merchant,
        &500i128,
        &token_address,
        &Currency::USDC,
        &86400u64,
        &0u64,
        &3u64,
        &String::from_str(env, ""),
        &0u64,
    );
    (sub_id, token_address)
}

/// Mints `amount` to `customer` and approves the payment contract to pull it.
fn fund_customer(env: &Env, token_address: &Address, customer: &Address, contract: &Address) {
    let token_admin_client = token::StellarAssetClient::new(env, token_address);
    token_admin_client.mint(customer, &10_000i128);
    let token_client = token::Client::new(env, token_address);
    token_client.approve(customer, contract, &10_000i128, &200_000u32);
}

/// Timestamp at which the subscription's first renewal is due.
const DUE_AT: u64 = 1000 + 86400 + 1;

#[test]
fn test_renewal_above_ceiling_is_held_for_approval() {
    let (env, client) = setup();
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let (sub_id, token_address) = setup_subscription(&env, &client, &customer, &merchant);
    fund_customer(&env, &token_address, &customer, &client.address);

    client.set_renewal_ceiling(&customer, &sub_id, &400i128);
    env.ledger().set_timestamp(DUE_AT);
    client.execute_recurring_payment(&sub_id);

    assert_eq!(
        client.get_subscription(&sub_id).status,
        SubscriptionStatus::AwaitingApproval
    );
    assert_eq!(
        token::Client::new(&env, &token_address).balance(&customer),
        10_000
    );
}

#[test]
fn test_renewal_within_ceiling_charges_normally() {
    let (env, client) = setup();
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let (sub_id, token_address) = setup_subscription(&env, &client, &customer, &merchant);
    fund_customer(&env, &token_address, &customer, &client.address);

    client.set_renewal_ceiling(&customer, &sub_id, &500i128);
    env.ledger().set_timestamp(DUE_AT);
    client.execute_recurring_payment(&sub_id);

    assert_eq!(
        client.get_subscription(&sub_id).status,
        SubscriptionStatus::Active
    );
    assert_eq!(
        token::Client::new(&env, &token_address).balance(&customer),
        9_500
    );
}

#[test]
fn test_unapproved_renewal_enters_dunning_after_grace_period() {
    let (env, client) = setup();
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let (sub_id, token_address) = setup_subscription(&env, &client, &customer, &merchant);
    fund_customer(&env, &token_address, &customer, &client.address);

    client.set_renewal_ceiling(&customer, &sub_id, &400i128);
    env.ledger().set_timestamp(DUE_AT);
    client.execute_recurring_payment(&sub_id);

    // Still inside the grace period: the renewal is not processed yet.
    env.ledger()
        .set_timestamp(DUE_AT + RENEWAL_APPROVAL_GRACE_SECONDS - 1);
    let result = client.try_execute_recurring_payment(&sub_id);
    assert_eq!(
        result,
        Err(Ok(Error::Subscription(
            SubscriptionError::RenewalAwaitingApproval
        )))
    );

    // Once the grace period has passed it enters the dunning flow.
    env.ledger()
        .set_timestamp(DUE_AT + RENEWAL_APPROVAL_GRACE_SECONDS);
    client.execute_recurring_payment(&sub_id);
    assert_eq!(
        client.get_subscription(&sub_id).status,
        SubscriptionStatus::InDunning
    );
    assert!(client.get_dunning_state(&sub_id).is_some());
    assert_eq!(
        token::Client::new(&env, &token_address).balance(&customer),
        10_000
    );
}

#[test]
fn test_approved_renewal_is_charged() {
    let (env, client) = setup();
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let (sub_id, token_address) = setup_subscription(&env, &client, &customer, &merchant);
    fund_customer(&env, &token_address, &customer, &client.address);

    client.set_renewal_ceiling(&customer, &sub_id, &400i128);
    env.ledger().set_timestamp(DUE_AT);
    client.execute_recurring_payment(&sub_id);

    client.approve_pending_renewal(&customer, &sub_id);
    assert_eq!(
        client.get_subscription(&sub_id).status,
        SubscriptionStatus::Active
    );

    client.execute_recurring_payment(&sub_id);
    assert_eq!(
        token::Client::new(&env, &token_address).balance(&customer),
        9_500
    );
}

#[test]
fn test_renewal_approval_errors() {
    let (env, client) = setup();
    let customer = Address::generate(&env);
    let other = Address::generate(&env);
    let merchant = Address::generate(&env);
    let (sub_id, token_address) = setup_subscription(&env, &client, &customer, &merchant);
    fund_customer(&env, &token_address, &customer, &client.address);

    // Non-positive ceilings are rejected.
    assert_eq!(
        client.try_set_renewal_ceiling(&customer, &sub_id, &0i128),
        Err(Ok(Error::Basic(BasicError::InvalidAmount)))
    );

    // Only the customer can set the ceiling.
    assert_eq!(
        client.try_set_renewal_ceiling(&other, &sub_id, &400i128),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );

    // Nothing is awaiting approval yet.
    assert_eq!(
        client.try_approve_pending_renewal(&customer, &sub_id),
        Err(Ok(Error::Subscription(
            SubscriptionError::NotAwaitingApproval
        )))
    );

    client.set_renewal_ceiling(&customer, &sub_id, &400i128);
    env.ledger().set_timestamp(DUE_AT);
    client.execute_recurring_payment(&sub_id);

    // Only the customer can approve the held renewal.
    assert_eq!(
        client.try_approve_pending_renewal(&other, &sub_id),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(client.get_renewal_ceiling(&sub_id), Some(400i128));
}
