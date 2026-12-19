#![cfg(test)]

use super::*;
use soroban_sdk::testutils::Ledger;
use soroban_sdk::{testutils::Address as _, vec, Address, BytesN, Env, String};

fn setup(env: &Env) -> (EscrowContractClient, Address, Address) {
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin);
    (client, admin, contract_id)
}

fn setup_token(env: &Env, mint_to: &Address, contract_id: &Address, amount: i128) -> Address {
    let token_admin = Address::generate(env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::StellarAssetClient::new(env, &token_id);
    token_client.mint(mint_to, &amount);
    token_client.mint(contract_id, &amount);
    token_id
}

fn make_milestone(env: &Env, id: u64, amount: i128) -> VestingMilestone {
    VestingMilestone {
        milestone_id: id,
        unlock_timestamp: 2000,
        amount,
        released: false,
        description: String::from_str(env, "M"),
        approved_by: None,
        approved_at: None,
        deadline: None,
        claimed_missed: false,
        deliverable_hash: None,
    }
}

fn hash(env: &Env, byte: u8) -> BytesN<32> {
    BytesN::from_array(env, &[byte; 32])
}

/// Creates a vesting escrow with two milestones and returns (escrow_id, customer, merchant).
fn create_escrow(
    env: &Env,
    client: &EscrowContractClient,
    contract_id: &Address,
) -> (u64, Address, Address) {
    let customer = Address::generate(env);
    let merchant = Address::generate(env);
    let token = setup_token(env, &customer, contract_id, 5000);
    env.ledger().set_timestamp(1000);

    let milestones = vec![env, make_milestone(env, 1, 500), make_milestone(env, 2, 500)];
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &1000_i128,
        &token,
        &1000_u64,
        &5000_u64,
        &milestones,
    );
    (escrow_id, customer, merchant)
}

#[test]
fn test_submitted_deliverable_hash_is_returned_by_get_pending_milestones() {
    let env = Env::default();
    let (client, _admin, contract_id) = setup(&env);
    let (escrow_id, _customer, merchant) = create_escrow(&env, &client, &contract_id);

    let deliverable = hash(&env, 7);
    client.submit_milestone_deliverable(&merchant, &escrow_id, &1_u64, &deliverable);

    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.get(0).unwrap().deliverable_hash, Some(deliverable));
    assert_eq!(pending.get(1).unwrap().deliverable_hash, None);
}

#[test]
fn test_resubmission_before_approval_replaces_hash() {
    let env = Env::default();
    let (client, _admin, contract_id) = setup(&env);
    let (escrow_id, _customer, merchant) = create_escrow(&env, &client, &contract_id);

    client.submit_milestone_deliverable(&merchant, &escrow_id, &1_u64, &hash(&env, 1));
    client.submit_milestone_deliverable(&merchant, &escrow_id, &1_u64, &hash(&env, 2));

    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.get(0).unwrap().deliverable_hash, Some(hash(&env, 2)));
}

#[test]
fn test_submit_by_non_merchant_fails() {
    let env = Env::default();
    let (client, _admin, contract_id) = setup(&env);
    let (escrow_id, customer, _merchant) = create_escrow(&env, &client, &contract_id);

    let result =
        client.try_submit_milestone_deliverable(&customer, &escrow_id, &1_u64, &hash(&env, 1));
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));
}

#[test]
fn test_submit_for_unknown_milestone_fails() {
    let env = Env::default();
    let (client, _admin, contract_id) = setup(&env);
    let (escrow_id, _customer, merchant) = create_escrow(&env, &client, &contract_id);

    let result =
        client.try_submit_milestone_deliverable(&merchant, &escrow_id, &99_u64, &hash(&env, 1));
    assert_eq!(result, Err(Ok(Error::Action(ActionError::MilestoneNotFound))));
}

#[test]
fn test_submit_after_approval_fails() {
    let env = Env::default();
    let (client, admin, contract_id) = setup(&env);
    let (escrow_id, _customer, merchant) = create_escrow(&env, &client, &contract_id);

    client.submit_milestone_deliverable(&merchant, &escrow_id, &1_u64, &hash(&env, 1));
    client.approve_milestone(&admin, &escrow_id, &1_u64);

    let result =
        client.try_submit_milestone_deliverable(&merchant, &escrow_id, &1_u64, &hash(&env, 2));
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::InvalidStatus))));
}

#[test]
fn test_opt_in_by_non_customer_fails() {
    let env = Env::default();
    let (client, _admin, contract_id) = setup(&env);
    let (escrow_id, _customer, merchant) = create_escrow(&env, &client, &contract_id);

    let result = client.try_require_milestone_deliverable(&merchant, &escrow_id);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));
}

#[test]
fn test_approve_without_deliverable_fails_when_opted_in() {
    let env = Env::default();
    let (client, admin, contract_id) = setup(&env);
    let (escrow_id, customer, _merchant) = create_escrow(&env, &client, &contract_id);

    client.require_milestone_deliverable(&customer, &escrow_id);

    let result = client.try_approve_milestone(&admin, &escrow_id, &1_u64);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::MilestoneDeliverableMissing))));
}

#[test]
fn test_approve_with_deliverable_succeeds_when_opted_in() {
    let env = Env::default();
    let (client, admin, contract_id) = setup(&env);
    let (escrow_id, customer, merchant) = create_escrow(&env, &client, &contract_id);

    client.require_milestone_deliverable(&customer, &escrow_id);
    client.submit_milestone_deliverable(&merchant, &escrow_id, &1_u64, &hash(&env, 1));

    client.approve_milestone(&admin, &escrow_id, &1_u64);

    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.get(0).unwrap().approved_by, Some(admin));
}

#[test]
fn test_approve_without_deliverable_succeeds_when_not_opted_in() {
    let env = Env::default();
    let (client, admin, contract_id) = setup(&env);
    let (escrow_id, _customer, _merchant) = create_escrow(&env, &client, &contract_id);

    client.approve_milestone(&admin, &escrow_id, &1_u64);

    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.get(0).unwrap().approved_by, Some(admin));
}

#[test]
fn test_creation_ignores_preset_deliverable_hash() {
    let env = Env::default();
    let (client, _admin, contract_id) = setup(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = setup_token(&env, &customer, &contract_id, 5000);
    env.ledger().set_timestamp(1000);

    let mut preset = make_milestone(&env, 1, 1000);
    preset.deliverable_hash = Some(hash(&env, 9));
    let milestones = vec![&env, preset];
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &1000_i128,
        &token,
        &1000_u64,
        &5000_u64,
        &milestones,
    );

    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.get(0).unwrap().deliverable_hash, None);
}
