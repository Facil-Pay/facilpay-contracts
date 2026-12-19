#![cfg(test)]
//! Tests for #958: time-bound platform fee promotions.

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    vec, Address, BytesN, Env, Event, String,
};

use crate::{
    BasicError, Error, FeeConfig, FeePromotion, FeePromotionCancelled, FeePromotionScheduled,
    FeatureExtError, PaymentContract, PaymentContractClient,
};

const NOW: u64 = 1_000;
const DAY: u64 = 86_400;

struct Fixture {
    env: Env,
    client: PaymentContractClient<'static>,
    admin: Address,
    token: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = NOW);

    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let f = Fixture {
        token: Address::generate(&env),
        env,
        client,
        admin,
    };
    f.client.set_fee_config(
        &f.admin,
        &FeeConfig {
            fee_bps: 100,
            min_fee: 0,
            max_fee: 0,
            treasury: f.admin.clone(),
            fee_token: f.token.clone(),
            active: true,
        },
    );
    f
}

fn set_time(f: &Fixture, timestamp: u64) {
    f.env.ledger().with_mut(|l| l.timestamp = timestamp);
}

fn assert_last_event(f: &Fixture, event: &impl Event) {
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

fn register_merchant(f: &Fixture) -> Address {
    let merchant = Address::generate(&f.env);
    f.client.register_merchant(
        &merchant,
        &String::from_str(&f.env, "Acme"),
        &BytesN::from_array(&f.env, &[1; 32]),
    );
    merchant
}

#[test]
fn test_schedule_fee_promotion_stores_and_emits() {
    let f = setup();
    assert_eq!(f.client.get_fee_promotion(), None);

    f.client.schedule_fee_promotion(&f.admin, &50, &(NOW + DAY), &(NOW + 30 * DAY));

    assert_eq!(
        f.client.get_fee_promotion(),
        Some(FeePromotion {
            fee_bps: 50,
            starts_at: NOW + DAY,
            ends_at: NOW + 30 * DAY,
        })
    );
    assert_last_event(
        &f,
        &FeePromotionScheduled {
            fee_bps: 50,
            starts_at: NOW + DAY,
            ends_at: NOW + 30 * DAY,
            scheduled_by: f.admin.clone(),
        },
    );
}

#[test]
fn test_schedule_fee_promotion_validates_input() {
    let f = setup();
    let merchant = Address::generate(&f.env);

    assert_eq!(
        f.client
            .try_schedule_fee_promotion(&f.admin, &10_001, &(NOW + 1), &(NOW + DAY)),
        Err(Ok(Error::Basic(BasicError::InvalidBps)))
    );
    assert_eq!(
        f.client
            .try_schedule_fee_promotion(&f.admin, &50, &(NOW + DAY), &(NOW + DAY)),
        Err(Ok(Error::FeatureExt(FeatureExtError::InvalidFeePromotion)))
    );
    assert_eq!(
        f.client
            .try_schedule_fee_promotion(&f.admin, &50, &(NOW + DAY), &NOW),
        Err(Ok(Error::FeatureExt(FeatureExtError::InvalidFeePromotion)))
    );
    assert_eq!(
        f.client
            .try_schedule_fee_promotion(&merchant, &50, &(NOW + 1), &(NOW + DAY)),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(f.client.get_fee_promotion(), None);
}

#[test]
fn test_effective_fee_uses_promotion_only_inside_window() {
    let f = setup();
    let merchant = Address::generate(&f.env);
    f.client.schedule_fee_promotion(&f.admin, &50, &(NOW + DAY), &(NOW + 2 * DAY));

    assert_eq!(f.client.get_effective_fee_bps(&merchant), 100);

    set_time(&f, NOW + DAY);
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 50);

    set_time(&f, NOW + 2 * DAY - 1);
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 50);

    // `ends_at` is exclusive.
    set_time(&f, NOW + 2 * DAY);
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 100);
}

#[test]
fn test_effective_fee_keeps_lower_category_rate_and_waiver() {
    let f = setup();
    let merchant = register_merchant(&f);
    f.client.schedule_fee_promotion(&f.admin, &50, &NOW, &(NOW + DAY));

    // Higher category rate: the promotion wins.
    f.client.set_category_fee_bps(&f.admin, &1, &80);
    f.client.set_merchant_category(&f.admin, &merchant, &1);
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 50);

    // Lower category rate: the negotiated rate still takes precedence.
    f.client.set_category_fee_bps(&f.admin, &1, &30);
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 30);

    // Waivers still apply on top of the promotional rate (50% off 50 bps).
    f.client.set_category_fee_bps(&f.admin, &1, &80);
    f.client.grant_fee_waiver(
        &f.admin,
        &merchant,
        &5000,
        &(NOW + DAY),
        &String::from_str(&f.env, "launch"),
    );
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 25);
}

#[test]
fn test_cancel_fee_promotion_restores_base_rate() {
    let f = setup();
    let merchant = Address::generate(&f.env);
    f.client.schedule_fee_promotion(&f.admin, &50, &NOW, &(NOW + DAY));
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 50);

    f.client.cancel_fee_promotion(&f.admin);

    assert_eq!(f.client.get_fee_promotion(), None);
    assert_eq!(f.client.get_effective_fee_bps(&merchant), 100);
    assert_last_event(
        &f,
        &FeePromotionCancelled {
            cancelled_by: f.admin.clone(),
        },
    );
}

#[test]
fn test_cancel_fee_promotion_requires_scheduled_promotion_and_admin() {
    let f = setup();
    let stranger = Address::generate(&f.env);

    assert_eq!(
        f.client.try_cancel_fee_promotion(&f.admin),
        Err(Ok(Error::FeatureExt(FeatureExtError::FeePromotionNotFound)))
    );

    f.client.schedule_fee_promotion(&f.admin, &50, &NOW, &(NOW + DAY));
    assert_eq!(
        f.client.try_cancel_fee_promotion(&stranger),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert!(f.client.get_fee_promotion().is_some());
}
