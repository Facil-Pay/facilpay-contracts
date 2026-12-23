#![cfg(test)]

use super::*;
use soroban_sdk::{testutils::Address as _, token, Address, Env, String, Vec};

fn setup(env: &Env) -> (PaymentContractClient<'_>, Address, Address) {
    env.mock_all_auths();
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (client, contract_id, admin)
}

fn new_token(env: &Env, spender: &Address, holders: &[&Address]) -> Address {
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    for h in holders {
        token::StellarAssetClient::new(env, &token).mint(h, &1_000_000);
        token::Client::new(env, &token).approve(h, spender, &1_000_000, &10_000);
    }
    token
}

fn pairs(env: &Env, items: &[(&Address, i128)]) -> Vec<(Address, i128)> {
    let mut v = Vec::new(env);
    for (token, amount) in items {
        v.push_back(((*token).clone(), *amount));
    }
    v
}

fn no_text(env: &Env) -> String {
    String::from_str(env, "")
}

#[test]
fn test_multi_token_link_charges_chosen_token_and_tracks_stats_per_token() {
    let env = Env::default();
    let (client, contract_id, _) = setup(&env);
    let merchant = Address::generate(&env);
    let alice = Address::generate(&env);
    let bob = Address::generate(&env);
    let usdc = new_token(&env, &contract_id, &[&alice, &bob]);
    let eurc = new_token(&env, &contract_id, &[&alice, &bob]);

    let link_id = client.create_multi_token_payment_link(
        &merchant,
        &pairs(&env, &[(&usdc, 250), (&eurc, 200)]),
        &Currency::USDC,
        &0,
        &0,
        &no_text(&env),
        &no_text(&env),
    );

    let accepted = client.get_payment_link_tokens(&link_id);
    assert_eq!(accepted.len(), 2);
    assert_eq!(accepted.get(1).unwrap(), (eurc.clone(), 200));

    env.ledger().set_timestamp(500);
    client.use_payment_link(&alice, &link_id, &usdc);
    client.use_payment_link(&alice, &link_id, &eurc);
    client.use_payment_link(&bob, &link_id, &eurc);

    let usdc_stats = client.get_payment_link_token_stats(&link_id, &usdc);
    assert_eq!(usdc_stats.usage_count, 1);
    assert_eq!(usdc_stats.total_collected, 250);
    assert_eq!(usdc_stats.unique_payers, 1);
    assert_eq!(usdc_stats.last_used_at, Some(500));

    let eurc_stats = client.get_payment_link_token_stats(&link_id, &eurc);
    assert_eq!(eurc_stats.usage_count, 2);
    assert_eq!(eurc_stats.total_collected, 400);
    assert_eq!(eurc_stats.unique_payers, 2);

    // Usage cap and usage_count are link-wide.
    assert_eq!(client.get_payment_link(&link_id).usage_count, 3);
}

#[test]
fn test_multi_token_link_rejects_token_not_on_link() {
    let env = Env::default();
    let (client, contract_id, _) = setup(&env);
    let merchant = Address::generate(&env);
    let alice = Address::generate(&env);
    let usdc = new_token(&env, &contract_id, &[&alice]);
    let other = new_token(&env, &contract_id, &[&alice]);
    let link_id = client.create_multi_token_payment_link(
        &merchant,
        &pairs(&env, &[(&usdc, 100)]),
        &Currency::USDC,
        &0,
        &0,
        &no_text(&env),
        &no_text(&env),
    );
    assert_eq!(
        client.try_use_payment_link(&alice, &link_id, &other),
        Err(Ok(Error::PaymentLink(PaymentLinkError::TokenNotAccepted)))
    );
    assert_eq!(
        client.try_get_payment_link_token_stats(&link_id, &other),
        Err(Ok(Error::PaymentLink(PaymentLinkError::TokenNotAccepted)))
    );
}

#[test]
fn test_single_token_link_accepts_only_its_token() {
    let env = Env::default();
    let (client, contract_id, _) = setup(&env);
    let merchant = Address::generate(&env);
    let alice = Address::generate(&env);
    let usdc = new_token(&env, &contract_id, &[&alice]);
    let other = new_token(&env, &contract_id, &[&alice]);
    let link_id = client.create_payment_link(
        &merchant,
        &100,
        &usdc,
        &Currency::USDC,
        &0,
        &0,
        &no_text(&env),
        &no_text(&env),
    );
    assert_eq!(
        client.get_payment_link_tokens(&link_id),
        pairs(&env, &[(&usdc, 100)])
    );
    assert_eq!(
        client.try_use_payment_link(&alice, &link_id, &other),
        Err(Ok(Error::PaymentLink(PaymentLinkError::TokenNotAccepted)))
    );
    client.use_payment_link(&alice, &link_id, &usdc);
    assert_eq!(
        client
            .get_payment_link_token_stats(&link_id, &usdc)
            .total_collected,
        100
    );
}

#[test]
fn test_multi_token_link_rejects_tokens_not_on_allowed_list() {
    let env = Env::default();
    let (client, contract_id, admin) = setup(&env);
    let merchant = Address::generate(&env);
    let alice = Address::generate(&env);
    let allowed = new_token(&env, &contract_id, &[&alice]);
    let blocked = new_token(&env, &contract_id, &[&alice]);
    client.add_allowed_token(&admin, &allowed);

    assert_eq!(
        client.try_create_multi_token_payment_link(
            &merchant,
            &pairs(&env, &[(&allowed, 100), (&blocked, 100)]),
            &Currency::USDC,
            &0,
            &0,
            &no_text(&env),
            &no_text(&env),
        ),
        Err(Ok(Error::Payment(PaymentError::TokenNotAllowed)))
    );
}

#[test]
fn test_multi_token_link_rejects_invalid_token_lists() {
    let env = Env::default();
    let (client, contract_id, _) = setup(&env);
    let merchant = Address::generate(&env);
    let alice = Address::generate(&env);
    let usdc = new_token(&env, &contract_id, &[&alice]);
    let eurc = new_token(&env, &contract_id, &[&alice]);
    let create = |list: Vec<(Address, i128)>| {
        client.try_create_multi_token_payment_link(
            &merchant,
            &list,
            &Currency::USDC,
            &0,
            &0,
            &no_text(&env),
            &no_text(&env),
        )
    };

    assert_eq!(
        create(Vec::new(&env)),
        Err(Ok(Error::PaymentLink(
            PaymentLinkError::InvalidPaymentLinkTokens
        )))
    );
    assert_eq!(
        create(pairs(&env, &[(&usdc, 100), (&usdc, 200)])),
        Err(Ok(Error::PaymentLink(
            PaymentLinkError::InvalidPaymentLinkTokens
        )))
    );
    assert_eq!(
        create(pairs(&env, &[(&usdc, 100), (&eurc, 0)])),
        Err(Ok(Error::Payment(PaymentError::InvalidPaymentLinkAmount)))
    );
    let mut too_many = Vec::new(&env);
    for _ in 0..=MAX_PAYMENT_LINK_TOKENS {
        too_many.push_back((Address::generate(&env), 1));
    }
    assert_eq!(
        create(too_many),
        Err(Ok(Error::PaymentLink(
            PaymentLinkError::InvalidPaymentLinkTokens
        )))
    );
}

#[test]
fn test_multi_token_link_has_no_single_link_stats() {
    let env = Env::default();
    let (client, contract_id, _) = setup(&env);
    let merchant = Address::generate(&env);
    let alice = Address::generate(&env);
    let usdc = new_token(&env, &contract_id, &[&alice]);
    let link_id = client.create_multi_token_payment_link(
        &merchant,
        &pairs(&env, &[(&usdc, 100)]),
        &Currency::USDC,
        &0,
        &0,
        &no_text(&env),
        &no_text(&env),
    );
    assert_eq!(
        client.try_get_payment_link_stats(&link_id),
        Err(Ok(Error::PaymentLink(
            PaymentLinkError::MultiTokenStatsRequired
        )))
    );
    let unused = client.get_payment_link_token_stats(&link_id, &usdc);
    assert_eq!(unused.usage_count, 0);
    assert_eq!(unused.total_collected, 0);
}
