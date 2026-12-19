#![cfg(test)]

use crate::*;
use soroban_sdk::{testutils::Address as _, token, Address, Env, Vec};

const AMOUNT_A: i128 = 1_000;
const AMOUNT_B: i128 = 400;

struct Setup<'a> {
    env: Env,
    client: EscrowContractClient<'a>,
    customer: Address,
    merchant: Address,
    token_a: Address,
    token_b: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token_a = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let token_b = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let asset_a = token::StellarAssetClient::new(&env, &token_a);
    let asset_b = token::StellarAssetClient::new(&env, &token_b);
    asset_a.mint(&customer, &(AMOUNT_A * 10));
    asset_b.mint(&customer, &(AMOUNT_B * 10));

    Setup {
        env,
        client,
        customer,
        merchant,
        token_a,
        token_b,
    }
}

fn create_escrow(s: &Setup, amount: i128, token: &Address) -> u64 {
    s.client.create_escrow(
        &s.customer,
        &s.merchant,
        &amount,
        token,
        &0_u64,
        &0_u64,
        &0_u64,
        &false,
    )
}

#[test]
fn test_unused_token_returns_zeroed_counters() {
    let s = setup();
    let counters = s.client.get_escrow_analytics_by_token(&s.token_a);
    assert_eq!(counters.volume, 0);
    assert_eq!(counters.released, 0);
    assert_eq!(counters.refunded, 0);
}

#[test]
fn test_per_token_counters_track_create_release_and_refund() {
    let s = setup();
    let released_id = create_escrow(&s, AMOUNT_A, &s.token_a);
    let refunded_id = create_escrow(&s, AMOUNT_B, &s.token_b);
    create_escrow(&s, 250, &s.token_a);

    let a = s.client.get_escrow_analytics_by_token(&s.token_a);
    assert_eq!(a.volume, AMOUNT_A + 250);
    assert_eq!(a.released, 0);
    assert_eq!(a.refunded, 0);

    s.client
        .release_escrow_with_tip(&s.customer, &released_id, &1_i128);
    s.client.refund_escrow(&s.customer, &refunded_id);

    let a = s.client.get_escrow_analytics_by_token(&s.token_a);
    assert_eq!(a.volume, AMOUNT_A + 250);
    assert_eq!(a.released, AMOUNT_A);
    assert_eq!(a.refunded, 0);

    let b = s.client.get_escrow_analytics_by_token(&s.token_b);
    assert_eq!(b.volume, AMOUNT_B);
    assert_eq!(b.released, 0);
    assert_eq!(b.refunded, AMOUNT_B);
}

#[test]
fn test_global_totals_remain_across_tokens() {
    let s = setup();
    create_escrow(&s, AMOUNT_A, &s.token_a);
    create_escrow(&s, AMOUNT_B, &s.token_b);

    let totals = s.client.get_escrow_analytics();
    assert_eq!(totals.total_escrows_created, 2);
    assert_eq!(totals.total_value_locked, AMOUNT_A + AMOUNT_B);
}

#[test]
fn test_multi_token_escrow_updates_each_token() {
    let s = setup();
    let mut tokens: Vec<TokenEntry> = Vec::new(&s.env);
    tokens.push_back(TokenEntry {
        token: s.token_a.clone(),
        amount: AMOUNT_A,
    });
    tokens.push_back(TokenEntry {
        token: s.token_b.clone(),
        amount: AMOUNT_B,
    });

    let escrow_id = s
        .client
        .create_multi_token_escrow(&s.customer, &s.merchant, &tokens, &0_u64);

    let a = s.client.get_escrow_analytics_by_token(&s.token_a);
    let b = s.client.get_escrow_analytics_by_token(&s.token_b);
    assert_eq!(a.volume, AMOUNT_A);
    assert_eq!(b.volume, AMOUNT_B);

    s.client.release_multi_token_escrow(&escrow_id);

    let a = s.client.get_escrow_analytics_by_token(&s.token_a);
    let b = s.client.get_escrow_analytics_by_token(&s.token_b);
    assert_eq!(a.released, AMOUNT_A);
    assert_eq!(b.released, AMOUNT_B);
    assert_eq!(a.refunded, 0);
    assert_eq!(b.refunded, 0);
}

#[test]
fn test_cancelled_multi_token_escrow_counts_refunds_per_token() {
    let s = setup();
    let mut tokens: Vec<TokenEntry> = Vec::new(&s.env);
    tokens.push_back(TokenEntry {
        token: s.token_a.clone(),
        amount: AMOUNT_A,
    });
    tokens.push_back(TokenEntry {
        token: s.token_b.clone(),
        amount: AMOUNT_B,
    });

    let escrow_id = s
        .client
        .create_multi_token_escrow(&s.customer, &s.merchant, &tokens, &0_u64);
    s.client.cancel_multi_token_escrow(&s.customer, &escrow_id);

    let a = s.client.get_escrow_analytics_by_token(&s.token_a);
    let b = s.client.get_escrow_analytics_by_token(&s.token_b);
    assert_eq!(a.volume, AMOUNT_A);
    assert_eq!(a.refunded, AMOUNT_A);
    assert_eq!(a.released, 0);
    assert_eq!(b.volume, AMOUNT_B);
    assert_eq!(b.refunded, AMOUNT_B);
    assert_eq!(b.released, 0);
}
