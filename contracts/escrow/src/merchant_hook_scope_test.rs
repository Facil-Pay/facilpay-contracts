#![cfg(test)]
//! Issue #987: per-merchant scope for escrow notification hooks.

use crate::*;
use soroban_sdk::testutils::Address as _;
use soroban_sdk::{contract, contractimpl, token, Address, Env, Symbol, Vec};

const AMOUNT: i128 = 10_000;

/// Hook subscriber stub: answers `ping` and counts `on_escrow_event` calls.
#[contract]
pub struct CountingSubscriber;

#[contractimpl]
impl CountingSubscriber {
    pub fn ping() {}

    pub fn on_escrow_event(env: Env, _event_type: EscrowEventType, _escrow_id: u64) {
        let key = Symbol::new(&env, "count");
        let count: u32 = env.storage().instance().get(&key).unwrap_or(0);
        env.storage().instance().set(&key, &(count + 1));
    }
}

struct Setup<'a> {
    env: Env,
    client: EscrowContractClient<'a>,
    admin: Address,
    customer: Address,
    merchant: Address,
    usdc: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let usdc = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    token::StellarAssetClient::new(&env, &usdc).mint(&customer, &(AMOUNT * 100));

    Setup {
        env,
        client,
        admin,
        customer,
        merchant,
        usdc,
    }
}

fn created_events(env: &Env) -> Vec<EscrowEventType> {
    let mut events = Vec::new(env);
    events.push_back(EscrowEventType::Created);
    events
}

fn create_escrow_for(s: &Setup, merchant: &Address) -> u64 {
    s.client.create_escrow(
        &s.customer,
        merchant,
        &AMOUNT,
        &s.usdc,
        &0_u64,
        &0_u64,
        &0_u64,
        &false,
    )
}

fn deploy_subscriber(env: &Env) -> Address {
    env.register(CountingSubscriber, ())
}

fn calls(env: &Env, subscriber: &Address) -> u32 {
    env.as_contract(subscriber, || {
        let count: u32 = env
            .storage()
            .instance()
            .get(&Symbol::new(env, "count"))
            .unwrap_or(0);
        count
    })
}

#[test]
fn unscoped_hook_still_fires_for_every_merchant() {
    let s = setup();
    let other = Address::generate(&s.env);
    let sub = deploy_subscriber(&s.env);

    s.client.register_escrow_hook(&sub, &created_events(&s.env));
    create_escrow_for(&s, &s.merchant);
    create_escrow_for(&s, &other);

    assert_eq!(calls(&s.env, &sub), 2);
}

#[test]
fn merchant_scoped_hook_fires_only_for_that_merchant() {
    let s = setup();
    let other = Address::generate(&s.env);
    let sub = deploy_subscriber(&s.env);

    s.client.register_merchant_escrow_hook(
        &s.merchant,
        &sub,
        &s.merchant,
        &created_events(&s.env),
    );

    create_escrow_for(&s, &other);
    assert_eq!(calls(&s.env, &sub), 0);

    create_escrow_for(&s, &s.merchant);
    assert_eq!(calls(&s.env, &sub), 1);
}

#[test]
fn admin_can_register_merchant_scoped_hook() {
    let s = setup();
    let sub = deploy_subscriber(&s.env);

    s.client
        .register_merchant_escrow_hook(&s.admin, &sub, &s.merchant, &created_events(&s.env));

    create_escrow_for(&s, &s.merchant);
    assert_eq!(calls(&s.env, &sub), 1);
}

#[test]
fn other_callers_cannot_register_merchant_scoped_hook() {
    let s = setup();
    let stranger = Address::generate(&s.env);
    let sub = deploy_subscriber(&s.env);

    let result = s.client.try_register_merchant_escrow_hook(
        &stranger,
        &sub,
        &s.merchant,
        &created_events(&s.env),
    );
    assert!(result.is_err());
    assert_eq!(s.client.get_escrow_hooks(&EscrowEventType::Created).len(), 0);
}
