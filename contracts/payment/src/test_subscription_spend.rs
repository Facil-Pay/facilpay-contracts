#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, token, Address, Env, String};

const DAY: u64 = 86400;

fn setup(env: &Env) -> (PaymentContractClient<'_>, Address) {
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    env.mock_all_auths();
    client.initialize(&admin);
    (client, contract_id)
}

fn new_token(env: &Env, contract_id: &Address, customer: &Address) -> Address {
    let token_admin = Address::generate(env);
    let token = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    token::StellarAssetClient::new(env, &token).mint(customer, &1_000_000);
    token::Client::new(env, &token).approve(customer, contract_id, &1_000_000, &10_000);
    token
}

fn create_sub(
    env: &Env,
    client: &PaymentContractClient,
    customer: &Address,
    merchant: &Address,
    token: &Address,
    amount: i128,
    interval: u64,
    duration: u64,
    trial_period_seconds: u64,
) -> u64 {
    client.create_subscription(
        customer,
        merchant,
        &amount,
        token,
        &Currency::USDC,
        &interval,
        &duration,
        &0,
        &String::from_str(env, ""),
        &trial_period_seconds,
    )
}

#[test]
fn spend_counts_only_active_subscriptions_in_the_given_token() {
    let env = Env::default();
    let (client, contract_id) = setup(&env);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = new_token(&env, &contract_id, &customer);
    let other_token = new_token(&env, &contract_id, &customer);

    env.ledger().set_timestamp(1000);
    assert_eq!(
        client.get_customer_subscription_spend(&customer, &token),
        (0, 0, 0)
    );

    // Monthly: 100 per 30 days, first charge inside the window.
    create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        100,
        30 * DAY,
        0,
        0,
    );
    // Weekly: 10 per 7 days => 10 * 30 / 7 = 42 per month; 4 charges in 30 days.
    create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        10,
        7 * DAY,
        0,
        0,
    );
    // Different token: excluded.
    create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &other_token,
        500,
        30 * DAY,
        0,
        0,
    );
    // Paused: excluded.
    let paused = create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        999,
        30 * DAY,
        0,
        0,
    );
    client.pause_subscription(&customer, &paused);
    // Cancelled: excluded.
    let cancelled = create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        999,
        30 * DAY,
        0,
        0,
    );
    client.cancel_subscription(&customer, &cancelled);

    let (active, monthly, due) = client.get_customer_subscription_spend(&customer, &token);
    assert_eq!(active, 2);
    assert_eq!(monthly, 100 + 42);
    assert_eq!(due, 100 + 4 * 10);
}

#[test]
fn annual_interval_is_normalised_to_a_30_day_month() {
    let env = Env::default();
    let (client, contract_id) = setup(&env);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = new_token(&env, &contract_id, &customer);

    env.ledger().set_timestamp(1000);
    // 1200 per 365 days => 1200 * 30 / 365 = 98 per month; next charge is outside the window.
    create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        1200,
        365 * DAY,
        0,
        0,
    );

    let (active, monthly, due) = client.get_customer_subscription_spend(&customer, &token);
    assert_eq!(active, 1);
    assert_eq!(monthly, 98);
    assert_eq!(due, 0);
}

#[test]
fn due_excludes_cycles_at_or_after_ends_at() {
    let env = Env::default();
    let (client, contract_id) = setup(&env);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = new_token(&env, &contract_id, &customer);

    env.ledger().set_timestamp(1000);
    // Charges at +5d and +10d; the subscription ends at +12d, so +15d is never billed.
    create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        100,
        5 * DAY,
        12 * DAY,
        0,
    );

    let (_, _, due) = client.get_customer_subscription_spend(&customer, &token);
    assert_eq!(due, 2 * 100);
}

#[test]
fn due_skips_cycles_inside_a_free_trial() {
    let env = Env::default();
    let (client, contract_id) = setup(&env);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = new_token(&env, &contract_id, &customer);

    env.ledger().set_timestamp(1000);
    // 7-day trial with 5-day interval: the +5d cycle is free, billing starts at +10d.
    // Charges at +10d, +15d, +20d, +25d, +30d fall within the 30-day window.
    create_sub(
        &env,
        &client,
        &customer,
        &merchant,
        &token,
        100,
        5 * DAY,
        0,
        7 * DAY,
    );

    let (active, _, due) = client.get_customer_subscription_spend(&customer, &token);
    assert_eq!(active, 1);
    assert_eq!(due, 5 * 100);
}
