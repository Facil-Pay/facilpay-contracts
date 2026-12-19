#![cfg(test)]

//! Issue #991: a share of retained escrow fees is routed to the insurance pool.

use crate::*;
use soroban_sdk::{testutils::Address as _, token, Address, Env};

const AMOUNT: i128 = 10_000;
// 2.5% fee on AMOUNT => 250 retained per release.
const FEE_BPS: i128 = 250;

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
    token::StellarAssetClient::new(&env, &usdc).mint(&customer, &(AMOUNT * 10));

    client.set_escrow_fee_config(
        &admin,
        &EscrowFeeConfig {
            fee_bps: FEE_BPS,
            fee_recipient: contract_id.clone(),
            enabled: true,
            max_fee: None,
        },
    );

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

fn release_one(s: &Setup) {
    let escrow_id = s.client.create_escrow(
        &s.customer,
        &s.merchant,
        &AMOUNT,
        &s.usdc,
        &0_u64,
        &0_u64,
        &0_u64,
        &false,
    );
    s.client.release_escrow(&s.admin, &escrow_id, &false);
}

#[test]
fn test_insurance_fee_share_defaults_to_zero_and_is_readable() {
    let s = setup();
    assert_eq!(s.client.get_insurance_fee_share_bps(), 0);

    s.client.set_insurance_fee_share_bps(&s.admin, &4_000);
    assert_eq!(s.client.get_insurance_fee_share_bps(), 4_000);
}

#[test]
fn test_insurance_fee_share_is_admin_only_and_bounded() {
    let s = setup();
    let stranger = Address::generate(&s.env);
    assert_eq!(
        s.client.try_set_insurance_fee_share_bps(&stranger, &4_000),
        Err(Ok(Error::Basic(BasicError::NotAnAdmin)))
    );
    assert_eq!(
        s.client.try_set_insurance_fee_share_bps(&s.admin, &10_001),
        Err(Ok(Error::Basic(BasicError::InvalidBps)))
    );
    assert_eq!(
        s.client.try_set_insurance_fee_share_bps(&s.admin, &-1),
        Err(Ok(Error::Basic(BasicError::InvalidBps)))
    );
    assert_eq!(s.client.get_insurance_fee_share_bps(), 0);
}

#[test]
fn test_retained_fee_is_split_between_insurance_pool_and_fee_balance() {
    let s = setup();
    s.client.set_insurance_fee_share_bps(&s.admin, &4_000);

    release_one(&s);

    // Fee is 250; 40% (100) goes to the insurance pool, 150 stays withdrawable.
    assert_eq!(s.client.get_insurance_pool(&s.usdc).balance, 100);
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 150);
}

#[test]
fn test_withdraw_escrow_fees_cannot_take_insurance_share() {
    let s = setup();
    s.client.set_insurance_fee_share_bps(&s.admin, &4_000);
    release_one(&s);

    let treasury = Address::generate(&s.env);
    let withdrawn = s.client.withdraw_escrow_fees(&s.admin, &s.usdc, &treasury);

    assert_eq!(withdrawn, 150);
    assert_eq!(token::Client::new(&s.env, &s.usdc).balance(&treasury), 150);
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 0);
    assert_eq!(s.client.get_insurance_pool(&s.usdc).balance, 100);
    assert_eq!(
        token::Client::new(&s.env, &s.usdc).balance(&s.contract_id),
        100
    );
}

#[test]
fn test_zero_share_keeps_full_fee_withdrawable() {
    let s = setup();
    release_one(&s);

    assert_eq!(s.client.get_insurance_pool(&s.usdc).balance, 0);
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), FEE_BPS);
}
