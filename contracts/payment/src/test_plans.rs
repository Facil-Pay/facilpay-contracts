#![cfg(test)]
//! Tests for #951: merchant subscription plan catalogue.

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    token, vec, Address, Env, Event, String,
};

struct Fixture<'a> {
    client: PaymentContractClient<'a>,
    customer: Address,
    merchant: Address,
    token: Address,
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
    Fixture {
        client,
        customer,
        merchant,
        token,
        env,
    }
}

/// Creates a 100-per-interval-1000 plan owned by the fixture merchant.
fn create_plan(f: &Fixture<'_>, trial_seconds: u64) -> u64 {
    f.client.create_plan(
        &f.merchant,
        &f.token,
        &Currency::USDC,
        &100i128,
        &1_000u64,
        &trial_seconds,
        &String::from_str(&f.env, "pro"),
    )
}

fn create_plan_error(f: &Fixture<'_>, amount: i128, interval: u64, trial_seconds: u64) -> Error {
    f.client
        .try_create_plan(
            &f.merchant,
            &f.token,
            &Currency::USDC,
            &amount,
            &interval,
            &trial_seconds,
            &String::from_str(&f.env, ""),
        )
        .unwrap_err()
        .unwrap()
}

fn assert_last_event(f: &Fixture<'_>, event: &impl Event) {
    let all = f.env.events().all();
    assert_eq!(
        all.slice(all.len() - 1..),
        vec![
            &f.env,
            (
                f.client.address.clone(),
                event.topics(&f.env),
                event.data(&f.env)
            )
        ]
    );
}

#[test]
fn create_plan_stores_plan_and_indexes_merchant() {
    let f = setup();
    let plan_id = create_plan(&f, 0);
    assert_eq!(plan_id, 1);

    let plan = f.client.get_plan(&plan_id);
    assert_eq!(plan.merchant, f.merchant);
    assert_eq!(plan.token, f.token);
    assert_eq!(plan.amount, 100);
    assert_eq!(plan.interval, 1_000);
    assert!(plan.active);

    assert_eq!(
        f.client.get_merchant_plans(&f.merchant, &0u64),
        vec![&f.env, 1u64]
    );
    assert!(f.client.get_merchant_plans(&f.merchant, &1u64).is_empty());
}

#[test]
fn merchant_plans_are_paginated_100_per_page() {
    let f = setup();
    for _ in 0..101 {
        create_plan(&f, 0);
    }
    let first = f.client.get_merchant_plans(&f.merchant, &0u64);
    assert_eq!(first.len(), 100);
    assert_eq!(first.get(0), Some(1));
    assert_eq!(
        f.client.get_merchant_plans(&f.merchant, &1u64),
        vec![&f.env, 101u64]
    );
}

#[test]
fn create_plan_validates_terms() {
    let f = setup();
    assert_eq!(
        create_plan_error(&f, 0, 1_000, 0),
        Error::Basic(BasicError::InvalidAmount)
    );
    assert_eq!(
        create_plan_error(&f, 100, 0, 0),
        Error::Basic(BasicError::InvalidInterval)
    );
    assert_eq!(
        create_plan_error(&f, 100, 1_000, MAX_TRIAL_DURATION + 1),
        Error::Subscription(SubscriptionError::MaxTrialDurationExceeded)
    );
}

#[test]
fn subscribe_to_plan_copies_terms_and_records_plan() {
    let f = setup();
    let plan_id = create_plan(&f, 3_600);

    let sub_id = f.client.subscribe_to_plan(&f.customer, &plan_id);
    let sub = f.client.get_subscription(&sub_id);
    assert_eq!(sub.customer, f.customer);
    assert_eq!(sub.merchant, f.merchant);
    assert_eq!(sub.token, f.token);
    assert_eq!(sub.amount, 100);
    assert_eq!(sub.interval, 1_000);
    assert_eq!(sub.trial_data.ends_at, 1_000 + 3_600);
    assert_eq!(f.client.get_subscription_plan(&sub_id), Some(plan_id));

    let direct = f.client.create_subscription(
        &f.customer,
        &f.merchant,
        &100i128,
        &f.token,
        &Currency::USDC,
        &1_000u64,
        &0u64,
        &0u64,
        &String::from_str(&f.env, ""),
        &0u64,
    );
    assert_eq!(f.client.get_subscription_plan(&direct), None);
}

#[test]
fn deactivated_plan_rejects_new_subscribers_but_existing_keeps_billing() {
    let f = setup();
    let plan_id = create_plan(&f, 0);
    let sub_id = f.client.subscribe_to_plan(&f.customer, &plan_id);

    f.client.deactivate_plan(&f.merchant, &plan_id);
    assert!(!f.client.get_plan(&plan_id).active);

    let newcomer = Address::generate(&f.env);
    assert_eq!(
        f.client
            .try_subscribe_to_plan(&newcomer, &plan_id)
            .unwrap_err()
            .unwrap(),
        Error::Plan(PlanError::PlanInactive)
    );

    // The subscription created before deactivation still bills.
    f.env.ledger().set_timestamp(1_000 + 1_000 + 1);
    f.client.execute_recurring_payment(&sub_id);
    assert_eq!(f.client.get_subscription(&sub_id).payment_count, 1);
}

#[test]
fn deactivate_plan_requires_owner_and_is_not_repeatable() {
    let f = setup();
    let plan_id = create_plan(&f, 0);
    let other = Address::generate(&f.env);

    assert_eq!(
        f.client
            .try_deactivate_plan(&other, &plan_id)
            .unwrap_err()
            .unwrap(),
        Error::Basic(BasicError::Unauthorized)
    );

    f.client.deactivate_plan(&f.merchant, &plan_id);
    assert_eq!(
        f.client
            .try_deactivate_plan(&f.merchant, &plan_id)
            .unwrap_err()
            .unwrap(),
        Error::Plan(PlanError::PlanInactive)
    );
}

#[test]
fn unknown_plan_is_not_found() {
    let f = setup();
    assert_eq!(
        f.client.try_get_plan(&99u64).unwrap_err().unwrap(),
        Error::Plan(PlanError::PlanNotFound)
    );
    assert_eq!(
        f.client
            .try_subscribe_to_plan(&f.customer, &99u64)
            .unwrap_err()
            .unwrap(),
        Error::Plan(PlanError::PlanNotFound)
    );
    assert_eq!(
        f.client
            .try_deactivate_plan(&f.merchant, &99u64)
            .unwrap_err()
            .unwrap(),
        Error::Plan(PlanError::PlanNotFound)
    );
}

#[test]
fn plan_lifecycle_emits_events() {
    let f = setup();
    let plan_id = create_plan(&f, 0);
    assert_last_event(
        &f,
        &PlanCreated {
            plan_id,
            merchant: f.merchant.clone(),
            token: f.token.clone(),
            amount: 100,
            interval: 1_000,
            trial_seconds: 0,
        },
    );

    f.client.deactivate_plan(&f.merchant, &plan_id);
    assert_last_event(
        &f,
        &PlanDeactivated {
            plan_id,
            merchant: f.merchant.clone(),
        },
    );
}
