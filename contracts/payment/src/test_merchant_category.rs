#![cfg(test)]
//! Tests for #962: merchant fee categories and category-based fee rates.

use soroban_sdk::{
    testutils::{Address as _, Events as _},
    vec, Address, BytesN, Env, Event, String, Vec,
};

use crate::{
    BasicError, Error, FeeConfig, MerchantCategorySet, PaymentContract, PaymentContractClient,
    PaymentError,
};

struct Fixture {
    env: Env,
    client: PaymentContractClient<'static>,
    admin: Address,
    token: Address,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    Fixture {
        token: Address::generate(&env),
        env,
        client,
        admin,
    }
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

fn set_base_fee(f: &Fixture, fee_bps: u32) {
    f.client.set_fee_config(
        &f.admin,
        &FeeConfig {
            fee_bps,
            min_fee: 0,
            max_fee: 0,
            treasury: f.admin.clone(),
            fee_token: f.token.clone(),
            active: true,
        },
    );
}

#[test]
fn test_set_merchant_category_stores_and_emits() {
    let f = setup();
    let merchant = register_merchant(&f);
    assert_eq!(f.client.get_merchant_category(&merchant), None);

    f.client.set_merchant_category(&f.admin, &merchant, &7);

    assert_eq!(f.client.get_merchant_category(&merchant), Some(7));
    assert_last_event(
        &f,
        &MerchantCategorySet {
            merchant: merchant.clone(),
            category: 7,
        },
    );
}

#[test]
fn test_set_merchant_category_requires_admin_and_registration() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let unregistered = Address::generate(&f.env);
    assert_eq!(
        f.client.try_set_merchant_category(&f.admin, &unregistered, &7),
        Err(Ok(Error::Payment(PaymentError::MerchantNotRegistered)))
    );

    let merchant = register_merchant(&f);
    assert_eq!(
        f.client.try_set_merchant_category(&stranger, &merchant, &7),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(f.client.get_merchant_category(&merchant), None);
}

#[test]
fn test_get_merchants_by_category_is_paginated() {
    let f = setup();
    let a = register_merchant(&f);
    let b = register_merchant(&f);
    let c = register_merchant(&f);
    for merchant in [&a, &b, &c] {
        f.client.set_merchant_category(&f.admin, merchant, &7);
    }

    assert_eq!(
        f.client.get_merchants_by_category(&7, &0, &2),
        vec![&f.env, a.clone(), b.clone()]
    );
    assert_eq!(
        f.client.get_merchants_by_category(&7, &2, &2),
        vec![&f.env, c.clone()]
    );
    assert_eq!(
        f.client.get_merchants_by_category(&7, &3, &2),
        Vec::<Address>::new(&f.env)
    );
    assert_eq!(
        f.client.get_merchants_by_category(&8, &0, &10),
        Vec::<Address>::new(&f.env)
    );
}

#[test]
fn test_recategorising_moves_merchant_between_indices() {
    let f = setup();
    let a = register_merchant(&f);
    let b = register_merchant(&f);
    f.client.set_merchant_category(&f.admin, &a, &1);
    f.client.set_merchant_category(&f.admin, &b, &1);

    // Setting the category a merchant already has changes nothing.
    f.client.set_merchant_category(&f.admin, &a, &1);
    assert_eq!(
        f.client.get_merchants_by_category(&1, &0, &10),
        vec![&f.env, a.clone(), b.clone()]
    );

    // Moving the first merchant swaps the last one into its slot.
    f.client.set_merchant_category(&f.admin, &a, &2);
    assert_eq!(f.client.get_merchant_category(&a), Some(2));
    assert_eq!(
        f.client.get_merchants_by_category(&1, &0, &10),
        vec![&f.env, b.clone()]
    );
    assert_eq!(
        f.client.get_merchants_by_category(&2, &0, &10),
        vec![&f.env, a.clone()]
    );

    // Moving the only remaining merchant empties the category.
    f.client.set_merchant_category(&f.admin, &b, &2);
    assert_eq!(
        f.client.get_merchants_by_category(&1, &0, &10),
        Vec::<Address>::new(&f.env)
    );
    assert_eq!(
        f.client.get_merchants_by_category(&2, &0, &10),
        vec![&f.env, a.clone(), b.clone()]
    );
}

#[test]
fn test_category_fee_bps_replaces_base_rate() {
    let f = setup();
    set_base_fee(&f, 100);
    let categorised = register_merchant(&f);
    let plain = register_merchant(&f);
    f.client.set_merchant_category(&f.admin, &categorised, &7);
    f.client.set_category_fee_bps(&f.admin, &7, &300);

    assert_eq!(f.client.get_category_fee_bps(&7), Some(300));
    assert_eq!(f.client.get_effective_fee_bps(&categorised), 300);
    assert_eq!(f.client.get_effective_fee_bps(&plain), 100);

    // A category without a configured rate falls back to the base rate.
    f.client.set_merchant_category(&f.admin, &plain, &8);
    assert_eq!(f.client.get_effective_fee_bps(&plain), 100);

    // Zero is a valid category rate.
    f.client.set_category_fee_bps(&f.admin, &8, &0);
    assert_eq!(f.client.get_effective_fee_bps(&plain), 0);
}

#[test]
fn test_set_category_fee_bps_requires_admin_and_valid_rate() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.client.try_set_category_fee_bps(&stranger, &7, &100),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(
        f.client.try_set_category_fee_bps(&f.admin, &7, &10_001),
        Err(Ok(Error::Basic(BasicError::InvalidBps)))
    );
    assert_eq!(f.client.get_category_fee_bps(&7), None);
}
