#![cfg(test)]
//! Tests for #965: per-(merchant, token) monthly recurring revenue counter.

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, token, Address, Env, String};

const MONTH: u64 = 30 * 86400;

struct Fixture<'a> {
    env: Env,
    contract_id: Address,
    client: PaymentContractClient<'a>,
    merchant: Address,
    customer: Address,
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
    Fixture {
        env,
        contract_id,
        client,
        merchant,
        customer,
    }
}

fn new_token(f: &Fixture) -> Address {
    let token = f
        .env
        .register_stellar_asset_contract_v2(Address::generate(&f.env))
        .address();
    token::StellarAssetClient::new(&f.env, &token).mint(&f.customer, &1_000_000);
    token::Client::new(&f.env, &token).approve(&f.customer, &f.contract_id, &1_000_000, &10_000);
    token
}

fn subscribe(f: &Fixture, token: &Address, amount: i128, interval: u64, duration: u64) -> u64 {
    f.client.create_subscription(
        &f.customer,
        &f.merchant,
        &amount,
        token,
        &Currency::USDC,
        &interval,
        &duration,
        &0,
        &String::from_str(&f.env, ""),
        &0,
    )
}

fn mrr(f: &Fixture, token: &Address) -> i128 {
    f.client.get_merchant_mrr(&f.merchant, token)
}

/// Full recomputation over the given subscriptions, for comparison with the counter.
fn recomputed_mrr(f: &Fixture, ids: &[u64], token: &Address) -> i128 {
    ids.iter().fold(0, |total, id| {
        let sub = f.client.get_subscription(id);
        let counted = sub.merchant == f.merchant
            && sub.token == *token
            && sub.status == SubscriptionStatus::Active;
        if counted {
            total + sub.amount * MONTH as i128 / sub.interval as i128
        } else {
            total
        }
    })
}

#[test]
fn mrr_is_zero_without_subscriptions() {
    let f = setup();
    let token = new_token(&f);
    assert_eq!(mrr(&f, &token), 0);
}

#[test]
fn mrr_follows_create_pause_resume_and_cancel() {
    let f = setup();
    let usdc = new_token(&f);
    let eurc = new_token(&f);

    let monthly = subscribe(&f, &usdc, 100, MONTH, 0);
    let bimonthly = subscribe(&f, &usdc, 1_200, 2 * MONTH, 0);
    let other_token = subscribe(&f, &eurc, 50, MONTH, 0);
    let ids = [monthly, bimonthly, other_token];

    assert_eq!(mrr(&f, &usdc), 700);
    assert_eq!(mrr(&f, &eurc), 50);
    assert_eq!(recomputed_mrr(&f, &ids, &usdc), 700);

    f.client.pause_subscription(&f.customer, &monthly);
    assert_eq!(mrr(&f, &usdc), 600);
    assert_eq!(recomputed_mrr(&f, &ids, &usdc), 600);

    f.client.resume_subscription(&f.customer, &monthly);
    assert_eq!(mrr(&f, &usdc), 700);
    assert_eq!(recomputed_mrr(&f, &ids, &usdc), 700);

    f.client.cancel_subscription(&f.customer, &bimonthly);
    assert_eq!(mrr(&f, &usdc), 100);
    assert_eq!(recomputed_mrr(&f, &ids, &usdc), 100);
    assert_eq!(mrr(&f, &eurc), 50);
}

#[test]
fn mrr_follows_quantity_and_price_changes_at_renewal() {
    let f = setup();
    let token = new_token(&f);
    let sub = subscribe(&f, &token, 100, MONTH, 0);

    f.client.update_subscription_quantity(&f.customer, &sub, &3);
    assert_eq!(mrr(&f, &token), 300);
    assert_eq!(recomputed_mrr(&f, &[sub], &token), 300);

    // The accepted price is applied when the next renewal is charged.
    f.client
        .propose_subscription_price(&f.merchant, &sub, &500, &0);
    f.client.accept_subscription_price(&f.customer, &sub);
    assert_eq!(mrr(&f, &token), 300);

    f.env.ledger().set_timestamp(1_000 + MONTH);
    f.client.execute_recurring_payment(&sub);
    assert_eq!(f.client.get_subscription(&sub).amount, 1_500);
    assert_eq!(mrr(&f, &token), 1_500);
    assert_eq!(recomputed_mrr(&f, &[sub], &token), 1_500);
}

#[test]
fn mrr_drops_when_subscription_expires_at_renewal() {
    let f = setup();
    let token = new_token(&f);
    let sub = subscribe(&f, &token, 100, MONTH, 2 * MONTH);
    assert_eq!(mrr(&f, &token), 100);

    // The renewal at the end of the second cycle is the last one before `ends_at`.
    f.env.ledger().set_timestamp(1_000 + MONTH);
    f.client.execute_recurring_payment(&sub);
    assert_eq!(
        f.client.get_subscription(&sub).status,
        SubscriptionStatus::Expired
    );
    assert_eq!(mrr(&f, &token), 0);
}

#[test]
fn mrr_moves_to_new_token_when_token_change_applies() {
    let f = setup();
    let old_token = new_token(&f);
    let switched_to = new_token(&f);
    let sub = subscribe(&f, &old_token, 100, MONTH, 0);

    f.client
        .change_subscription_token(&f.customer, &sub, &switched_to);
    // The switch takes effect at the next billing cycle.
    assert_eq!(mrr(&f, &old_token), 100);
    assert_eq!(mrr(&f, &switched_to), 0);

    f.env.ledger().set_timestamp(1_000 + MONTH);
    f.client.execute_recurring_payment(&sub);
    assert_eq!(mrr(&f, &old_token), 0);
    assert_eq!(mrr(&f, &switched_to), 100);
    assert_eq!(recomputed_mrr(&f, &[sub], &switched_to), 100);
}
