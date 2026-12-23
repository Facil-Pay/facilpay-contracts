#![cfg(test)]

//! Issue #971: loyalty tiers with accrual multipliers.

use soroban_sdk::{
    testutils::{Address as _, Events},
    token, vec, Address, Env, String, Symbol, TryFromVal, Vec,
};

use crate::{
    Currency, Error, FeatureExtError, LoyaltyConfig, PaymentContract, PaymentContractClient,
};

struct Setup<'a> {
    env: Env,
    client: PaymentContractClient<'a>,
    admin: Address,
    customer: Address,
    merchant: Address,
    token: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token).mint(&customer, &1_000_000);
    token::Client::new(&env, &token).approve(&customer, &contract_id, &1_000_000, &100_000);

    client.configure_loyalty(
        &admin,
        &LoyaltyConfig {
            points_per_unit: 100,
            redemption_rate: 1,
            expiry_seconds: 1_000_000,
            active: true,
        },
    );

    Setup {
        merchant: Address::generate(&env),
        env,
        client,
        admin,
        customer,
        token,
    }
}

fn create(s: &Setup, amount: i128) -> u64 {
    s.client.create_payment(
        &s.customer,
        &s.merchant,
        &amount,
        &s.token,
        &Currency::USDC,
        &0,
        &String::from_str(&s.env, ""),
    )
}

fn has_event(env: &Env, name: &str) -> bool {
    let expected = Symbol::new(env, name);
    env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(env, &t).ok())
            .is_some_and(|sym| sym == expected)
    })
}

#[test]
fn set_loyalty_tiers_rejects_unsorted_or_invalid_tiers() {
    let s = setup();
    let invalid = Err(Ok(Error::FeatureExt(FeatureExtError::InvalidLoyaltyTiers)));

    let duplicate: Vec<(i128, u32)> = vec![&s.env, (1_000, 15_000), (1_000, 20_000)];
    let descending: Vec<(i128, u32)> = vec![&s.env, (5_000, 15_000), (1_000, 20_000)];
    let zero_multiplier: Vec<(i128, u32)> = vec![&s.env, (1_000, 0)];
    let negative_threshold: Vec<(i128, u32)> = vec![&s.env, (-1, 10_000)];

    for tiers in [duplicate, descending, zero_multiplier, negative_threshold] {
        assert_eq!(s.client.try_set_loyalty_tiers(&s.admin, &tiers), invalid);
    }

    let valid: Vec<(i128, u32)> = vec![&s.env, (1_000, 15_000), (5_000, 20_000)];
    assert!(s.client.try_set_loyalty_tiers(&s.admin, &valid).is_ok());
}

#[test]
fn completed_payments_accrue_at_tier_multiplier_and_emit_on_crossing() {
    let s = setup();
    let tiers: Vec<(i128, u32)> = vec![&s.env, (1_000, 15_000), (5_000, 20_000)];
    s.client.set_loyalty_tiers(&s.admin, &tiers);
    assert_eq!(s.client.get_customer_loyalty_tier(&s.customer), None);

    // Lifetime volume 1_000 reaches tier 0 (1.5x): 1_000 / 100 = 10 base points -> 15.
    let first = create(&s, 1_000);
    assert!(has_event(&s.env, "LoyaltyTierChanged"));
    assert_eq!(
        s.client.get_customer_loyalty_tier(&s.customer),
        Some((0, 15_000))
    );
    s.client.complete_payment(&s.admin, &first);
    assert_eq!(
        s.client.get_loyalty_balance(&s.customer).unwrap().points,
        15
    );

    // Lifetime volume 5_000 reaches tier 1 (2x): 4_000 / 100 = 40 base points -> 80.
    let second = create(&s, 4_000);
    assert!(has_event(&s.env, "LoyaltyTierChanged"));
    assert_eq!(
        s.client.get_customer_loyalty_tier(&s.customer),
        Some((1, 20_000))
    );
    s.client.complete_payment(&s.admin, &second);
    assert_eq!(
        s.client.get_loyalty_balance(&s.customer).unwrap().points,
        95
    );
}

#[test]
fn no_tier_change_event_while_customer_stays_in_same_tier() {
    let s = setup();
    let tiers: Vec<(i128, u32)> = vec![&s.env, (1_000, 15_000)];
    s.client.set_loyalty_tiers(&s.admin, &tiers);

    create(&s, 1_000);
    assert!(has_event(&s.env, "LoyaltyTierChanged"));

    create(&s, 100);
    assert!(!has_event(&s.env, "LoyaltyTierChanged"));
}
