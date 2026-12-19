#![cfg(test)]

use crate::*;
use soroban_sdk::{testutils::Address as _, token, Address, Bytes, BytesN, Env, Symbol, TryFromVal};

const AMOUNT: i128 = 10_000;

struct Setup<'a> {
    env: Env,
    client: EscrowContractClient<'a>,
    contract_id: Address,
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
        contract_id,
        admin,
        customer,
        merchant,
        usdc,
    }
}

fn create_escrow(s: &Setup) -> u64 {
    s.client.create_escrow(
        &s.customer,
        &s.merchant,
        &AMOUNT,
        &s.usdc,
        &0_u64,
        &0_u64,
        &0_u64,
        &false,
    )
}

fn balance(s: &Setup, who: &Address) -> i128 {
    token::Client::new(&s.env, &s.usdc).balance(who)
}

fn has_event(env: &Env, name: &str) -> bool {
    let expected = Symbol::new(env, name);
    env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(env, &t).ok())
            .is_some_and(|s| s == expected)
    })
}

#[test]
fn release_pays_merchant_payout_address_when_set() {
    let s = setup();
    let cold_wallet = Address::generate(&s.env);

    s.client.set_escrow_payout_address(&s.merchant, &cold_wallet);
    assert!(has_event(&s.env, "escrow_payout_address_set"));

    let escrow_id = create_escrow(&s);
    s.client.release_escrow(&s.admin, &escrow_id, &false);

    assert_eq!(balance(&s, &cold_wallet), AMOUNT);
    assert_eq!(balance(&s, &s.merchant), 0);
}

#[test]
fn release_pays_merchant_when_no_payout_address_set() {
    let s = setup();

    let escrow_id = create_escrow(&s);
    s.client.release_escrow(&s.admin, &escrow_id, &false);

    assert_eq!(balance(&s, &s.merchant), AMOUNT);
}

#[test]
fn changing_payout_address_does_not_affect_in_flight_escrows() {
    let s = setup();
    let first_wallet = Address::generate(&s.env);
    let second_wallet = Address::generate(&s.env);

    // Escrow created before any payout address is set keeps paying the merchant.
    let before_set = create_escrow(&s);

    s.client.set_escrow_payout_address(&s.merchant, &first_wallet);
    // Escrow created while the first address is set is locked to it.
    let locked_to_first = create_escrow(&s);

    s.client.set_escrow_payout_address(&s.merchant, &second_wallet);

    s.client.release_escrow(&s.admin, &before_set, &false);
    s.client.release_escrow(&s.admin, &locked_to_first, &false);

    assert_eq!(balance(&s, &s.merchant), AMOUNT);
    assert_eq!(balance(&s, &first_wallet), AMOUNT);
    assert_eq!(balance(&s, &second_wallet), 0);

    // Escrows created after the change pay the new address.
    let after_change = create_escrow(&s);
    s.client.release_escrow(&s.admin, &after_change, &false);
    assert_eq!(balance(&s, &second_wallet), AMOUNT);
}

#[test]
fn payout_address_cannot_be_the_contract_itself() {
    let s = setup();

    assert_eq!(
        s.client.try_set_escrow_payout_address(&s.merchant, &s.contract_id),
        Err(Ok(Error::Action(ActionError::InvalidPayoutAddress)))
    );
}

#[test]
fn hashlock_claim_pays_merchant_payout_address() {
    let s = setup();
    let cold_wallet = Address::generate(&s.env);
    let relayer = Address::generate(&s.env);
    let preimage = Bytes::from_slice(&s.env, b"secret");
    let hash: BytesN<32> = s.env.crypto().sha256(&preimage).into();

    s.client.set_escrow_payout_address(&s.merchant, &cold_wallet);
    let escrow_id = s.client.create_hashlock_escrow(
        &s.customer,
        &s.merchant,
        &AMOUNT,
        &s.usdc,
        &hash,
        &1_000_u64,
        &0_i128,
    );
    s.client.claim_hashlock_escrow(&relayer, &escrow_id, &preimage);

    assert_eq!(balance(&s, &cold_wallet), AMOUNT);
    assert_eq!(balance(&s, &s.merchant), 0);
}
