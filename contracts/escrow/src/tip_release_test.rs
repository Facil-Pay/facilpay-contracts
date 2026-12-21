#![cfg(test)]

use crate::*;
use soroban_sdk::{testutils::Address as _, token, Address, Env};

const ESCROW_AMOUNT: i128 = 1_000;
const TIP: i128 = 50;

struct Setup<'a> {
    env: Env,
    client: EscrowContractClient<'a>,
    admin: Address,
    customer: Address,
    merchant: Address,
    token: Address,
    token_client: token::Client<'a>,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let token_client = token::Client::new(&env, &token);
    let token_admin = token::StellarAssetClient::new(&env, &token);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    token_admin.mint(&customer, &(ESCROW_AMOUNT + TIP));

    Setup {
        env,
        client,
        admin,
        customer,
        merchant,
        token,
        token_client,
    }
}

fn create_escrow(s: &Setup) -> u64 {
    s.client.create_escrow(
        &s.customer,
        &s.merchant,
        &ESCROW_AMOUNT,
        &s.token,
        &0_u64,
        &0_u64,
        &0_u64,
        &false,
    )
}

#[test]
fn test_release_with_tip_pays_tip_from_customer_fee_exempt() {
    let s = setup();
    let fee_recipient = Address::generate(&s.env);
    s.client.set_escrow_fee_config(
        &s.admin,
        &EscrowFeeConfig {
            fee_bps: 250,
            fee_recipient: fee_recipient.clone(),
            enabled: true,
            max_fee: None,
        },
    );
    let escrow_id = create_escrow(&s);

    s.client
        .release_escrow_with_tip(&s.customer, &escrow_id, &TIP);

    // Fee is 2.5% of the escrow amount only; the tip is not charged a fee.
    let fee = ESCROW_AMOUNT * 250 / 10_000;
    assert_eq!(s.token_client.balance(&fee_recipient), fee);
    assert_eq!(
        s.token_client.balance(&s.merchant),
        ESCROW_AMOUNT - fee + TIP
    );
    assert_eq!(s.token_client.balance(&s.customer), 0);
    assert!(s.client.is_escrow_released(&escrow_id));
}

#[test]
fn test_release_with_tip_rejects_non_positive_tip() {
    let s = setup();
    let escrow_id = create_escrow(&s);

    let result = s
        .client
        .try_release_escrow_with_tip(&s.customer, &escrow_id, &0_i128);
    assert_eq!(
        result,
        Err(Ok(Error::Action(ActionError::InvalidTipAmount)))
    );
    assert!(!s.client.is_escrow_released(&escrow_id));
}

#[test]
fn test_release_with_tip_only_customer_may_call() {
    let s = setup();
    let escrow_id = create_escrow(&s);

    let result = s
        .client
        .try_release_escrow_with_tip(&s.merchant, &escrow_id, &TIP);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));
    assert!(!s.client.is_escrow_released(&escrow_id));
}
