#![cfg(test)]

use crate::*;
use soroban_sdk::{testutils::Address as _, token, vec, Address, Env};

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
    token::StellarAssetClient::new(&env, &usdc).mint(&customer, &(AMOUNT * 10));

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

fn fee_config(fee_bps: i128, fee_recipient: &Address) -> EscrowFeeConfig {
    EscrowFeeConfig {
        fee_bps,
        fee_recipient: fee_recipient.clone(),
        enabled: true,
        max_fee: None,
    }
}

#[test]
fn test_discount_tiers_are_sorted_on_store() {
    let s = setup();
    s.client.set_reputation_fee_discounts(
        &s.admin,
        &vec![&s.env, (7000_u32, 500_u32), (5000_u32, 1000_u32)],
    );
    assert_eq!(
        s.client.get_reputation_fee_discounts(),
        vec![&s.env, (5000_u32, 1000_u32), (7000_u32, 500_u32)]
    );
}

#[test]
fn test_discount_above_10000_bps_is_rejected() {
    let s = setup();
    let result = s
        .client
        .try_set_reputation_fee_discounts(&s.admin, &vec![&s.env, (5000_u32, 10_001_u32)]);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::InvalidBps))));
}

#[test]
fn test_duplicate_min_score_is_rejected() {
    let s = setup();
    let result = s.client.try_set_reputation_fee_discounts(
        &s.admin,
        &vec![&s.env, (5000_u32, 100_u32), (5000_u32, 200_u32)],
    );
    assert_eq!(
        result,
        Err(Ok(Error::Basic(BasicError::DuplicateReputationTier)))
    );
}

#[test]
fn test_effective_fee_config_reflects_merchant_discount() {
    let s = setup();
    s.client
        .set_escrow_fee_config(&s.admin, &fee_config(400, &s.contract_id));
    s.client
        .set_reputation_fee_discounts(&s.admin, &vec![&s.env, (5000_u32, 2500_u32)]);

    // New merchant sits at the neutral 5000 score and qualifies for the tier.
    assert_eq!(
        s.client
            .get_effective_escrow_fee_config(&s.usdc, &Some(s.merchant.clone()))
            .fee_bps,
        300
    );
    assert_eq!(
        s.client
            .get_effective_escrow_fee_config(&s.usdc, &None)
            .fee_bps,
        400
    );
}

#[test]
fn test_no_discount_below_lowest_tier() {
    let s = setup();
    s.client
        .set_escrow_fee_config(&s.admin, &fee_config(400, &s.contract_id));
    s.client
        .set_reputation_fee_discounts(&s.admin, &vec![&s.env, (6000_u32, 2500_u32)]);

    assert_eq!(
        s.client
            .get_effective_escrow_fee_config(&s.usdc, &Some(s.merchant.clone()))
            .fee_bps,
        400
    );
}

#[test]
fn test_release_charges_discounted_fee() {
    let s = setup();
    s.client
        .set_escrow_fee_config(&s.admin, &fee_config(100, &s.contract_id));
    s.client
        .set_reputation_fee_discounts(&s.admin, &vec![&s.env, (5000_u32, 1000_u32)]);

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
    // Snapshot is the undiscounted rate; the discount applies at release.
    assert_eq!(s.client.get_escrow(&escrow_id).fee_bps, 100);

    s.client.release_escrow(&s.admin, &escrow_id, &false);

    // 100 bps less a 1000 bps discount is 90 bps: 90 of 10_000.
    assert_eq!(s.client.get_accumulated_escrow_fees(&s.usdc), 90);
    assert_eq!(
        token::Client::new(&s.env, &s.usdc).balance(&s.merchant),
        AMOUNT - 90
    );
}
