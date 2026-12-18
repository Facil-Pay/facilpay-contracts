#![cfg(test)]

use crate::*;
use soroban_sdk::{testutils::Address as _, token, Address, Env, Symbol, TryFromVal};

const AMOUNT: i128 = 10_000;
const FEE_BPS: i128 = 100; // 1% => 100 per AMOUNT
const PERIOD: u64 = 86_400;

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

    client.set_escrow_fee_config(
        &admin,
        &EscrowFeeConfig {
            fee_bps: FEE_BPS,
            fee_recipient: contract_id,
            enabled: true,
            max_fee: None,
        },
    );

    Setup {
        env,
        client,
        admin,
        customer,
        merchant,
        usdc,
    }
}

fn create_and_release(s: &Setup, amount: i128) -> u64 {
    let escrow_id = s.client.create_escrow(
        &s.customer,
        &s.merchant,
        &amount,
        &s.usdc,
        &0_u64,
        &0_u64,
        &0_u64,
        &false,
    );
    s.client.release_escrow(&s.admin, &escrow_id, &false);
    escrow_id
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
fn test_rebate_accrues_above_threshold_and_claims_from_fees() {
    let s = setup();
    // Rebate 50% of retained fees once period volume exceeds AMOUNT / 2.
    s.client
        .configure_escrow_fee_rebate(&s.admin, &(AMOUNT / 2), &5000_u32, &PERIOD);

    create_and_release(&s, AMOUNT);
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 100);

    let accrual = s
        .client
        .get_escrow_rebate_accrual(&s.merchant, &s.usdc)
        .unwrap();
    assert_eq!(accrual.period_volume, AMOUNT);
    assert_eq!(accrual.accrued_rebate, 50);

    let paid = s.client.claim_escrow_fee_rebate(&s.merchant, &s.usdc);
    assert_eq!(paid, 50);
    assert_eq!(
        token::Client::new(&s.env, &s.usdc).balance(&s.merchant),
        50
    );
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 50);
    assert_eq!(
        s.client
            .get_escrow_rebate_accrual(&s.merchant, &s.usdc)
            .unwrap()
            .accrued_rebate,
        0
    );
    assert!(has_event(&s.env, "escrow_fee_rebate_claimed"));
}

#[test]
fn test_no_rebate_when_volume_does_not_exceed_threshold() {
    let s = setup();
    s.client
        .configure_escrow_fee_rebate(&s.admin, &AMOUNT, &5000_u32, &PERIOD);

    create_and_release(&s, AMOUNT);
    assert_eq!(
        s.client
            .get_escrow_rebate_accrual(&s.merchant, &s.usdc)
            .unwrap()
            .accrued_rebate,
        0
    );
    assert_eq!(
        s.client.try_claim_escrow_fee_rebate(&s.merchant, &s.usdc),
        Err(Ok(Error::Action(ActionError::NoEscrowFeeRebateAvailable)))
    );
}

#[test]
fn test_rebate_never_exceeds_retained_fees() {
    let s = setup();
    // 100% rebate would equal the full fee; claims must still be bounded by the pool.
    s.client
        .configure_escrow_fee_rebate(&s.admin, &0_i128, &10000_u32, &PERIOD);

    create_and_release(&s, AMOUNT);
    assert_eq!(
        s.client
            .get_escrow_rebate_accrual(&s.merchant, &s.usdc)
            .unwrap()
            .accrued_rebate,
        100
    );

    // Admin withdraws the fee pool before the merchant claims.
    s.client.withdraw_escrow_fees(&s.admin, &s.usdc, &s.admin);
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 0);
    assert_eq!(
        s.client.try_claim_escrow_fee_rebate(&s.merchant, &s.usdc),
        Err(Ok(Error::Action(ActionError::NoEscrowFeeRebateAvailable)))
    );
    assert_eq!(token::Client::new(&s.env, &s.usdc).balance(&s.merchant), 0);
}

#[test]
fn test_claim_is_capped_by_available_fees_and_remainder_stays_accrued() {
    let s = setup();
    s.client
        .configure_escrow_fee_rebate(&s.admin, &0_i128, &10000_u32, &PERIOD);

    // Two releases: fee pool 200, accrued rebate 200.
    create_and_release(&s, AMOUNT);
    create_and_release(&s, AMOUNT);
    // Drain the pool, then one more release: pool 150, accrued rebate 200 + 150 = 350.
    s.client.withdraw_escrow_fees(&s.admin, &s.usdc, &s.admin);
    create_and_release(&s, 15_000);
    // The claim pays only what the pool holds; the rest stays accrued.
    let paid = s.client.claim_escrow_fee_rebate(&s.merchant, &s.usdc);
    assert_eq!(paid, 150);
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 0);
    assert_eq!(
        s.client
            .get_escrow_rebate_accrual(&s.merchant, &s.usdc)
            .unwrap()
            .accrued_rebate,
        200
    );
}

#[test]
fn test_period_rollover_keeps_unclaimed_rebate() {
    let s = setup();
    s.client
        .configure_escrow_fee_rebate(&s.admin, &0_i128, &5000_u32, &PERIOD);

    create_and_release(&s, AMOUNT);
    s.env.ledger().with_mut(|l| l.timestamp += PERIOD + 1);
    create_and_release(&s, AMOUNT);

    let accrual = s
        .client
        .get_escrow_rebate_accrual(&s.merchant, &s.usdc)
        .unwrap();
    assert_eq!(accrual.period_volume, AMOUNT);
    assert_eq!(accrual.accrued_rebate, 100);
}

#[test]
fn test_claim_without_configuration_fails() {
    let s = setup();
    assert_eq!(
        s.client.try_claim_escrow_fee_rebate(&s.merchant, &s.usdc),
        Err(Ok(Error::Action(ActionError::EscrowFeeRebateNotConfigured)))
    );
}

#[test]
fn test_configure_rejects_invalid_parameters() {
    let s = setup();
    let outsider = Address::generate(&s.env);

    assert_eq!(
        s.client
            .try_configure_escrow_fee_rebate(&outsider, &0_i128, &5000_u32, &PERIOD),
        Err(Ok(Error::Basic(BasicError::NotAnAdmin)))
    );
    assert_eq!(
        s.client
            .try_configure_escrow_fee_rebate(&s.admin, &0_i128, &10001_u32, &PERIOD),
        Err(Ok(Error::Basic(BasicError::InvalidBps)))
    );
    assert_eq!(
        s.client
            .try_configure_escrow_fee_rebate(&s.admin, &-1_i128, &5000_u32, &PERIOD),
        Err(Ok(Error::Action(ActionError::InvalidFeeRebateConfig)))
    );
    assert_eq!(
        s.client
            .try_configure_escrow_fee_rebate(&s.admin, &0_i128, &5000_u32, &0_u64),
        Err(Ok(Error::Action(ActionError::InvalidFeeRebateConfig)))
    );
}
