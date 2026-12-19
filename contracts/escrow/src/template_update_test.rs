#![cfg(test)]

use crate::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger as _, token, Address, Env, String};

const AMOUNT: i128 = 1_000;
const NEW_AMOUNT: i128 = 2_500;

struct Setup<'a> {
    env: Env,
    client: EscrowContractClient<'a>,
    customer: Address,
    merchant: Address,
    token: Address,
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
    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    token::StellarAssetClient::new(&env, &token).mint(&customer, &(NEW_AMOUNT * 100));

    Setup {
        env,
        client,
        customer,
        merchant,
        token,
    }
}

fn create_template(s: &Setup) -> u64 {
    s.client.create_template(
        &s.merchant,
        &s.token,
        &AMOUNT,
        &3600_u64,
        &String::from_str(&s.env, "retainer"),
    )
}

#[test]
fn update_template_changes_values_and_bumps_version() {
    let s = setup();
    let template_id = create_template(&s);
    assert_eq!(s.client.get_template(&template_id).version, 1);

    s.client.update_template(
        &s.merchant,
        &template_id,
        &NEW_AMOUNT,
        &7200_u64,
        &String::from_str(&s.env, "retainer v2"),
    );

    let template = s.client.get_template(&template_id);
    assert_eq!(template.amount, NEW_AMOUNT);
    assert_eq!(template.release_delay_seconds, 7200);
    assert_eq!(template.description, String::from_str(&s.env, "retainer v2"));
    assert_eq!(template.version, 2);
    assert!(template.active);
    assert_eq!(template.owner, s.merchant);
}

#[test]
fn update_template_does_not_change_existing_escrows() {
    let s = setup();
    let template_id = create_template(&s);
    let before = s.client.create_escrow_from_template(&s.customer, &template_id);

    s.client.update_template(
        &s.merchant,
        &template_id,
        &NEW_AMOUNT,
        &7200_u64,
        &String::from_str(&s.env, "retainer v2"),
    );

    let escrow = s.client.get_escrow_details(&s.customer, &before);
    assert_eq!(escrow.amount, AMOUNT);

    let after = s.client.create_escrow_from_template(&s.customer, &template_id);
    assert_eq!(
        s.client.get_escrow_details(&s.customer, &after).amount,
        NEW_AMOUNT
    );
}

#[test]
fn recurring_schedule_uses_new_values_on_next_trigger() {
    let s = setup();
    let template_id = create_template(&s);
    let schedule_id =
        s.client
            .create_recurring_escrow_schedule(&s.customer, &template_id, &1000_u64, &2u32);

    s.env.ledger().with_mut(|l| l.timestamp += 1000);
    let first = s.client.trigger_next_recurring_escrow(&schedule_id);
    assert_eq!(
        s.client.get_escrow_details(&s.customer, &first).amount,
        AMOUNT
    );

    s.client.update_template(
        &s.merchant,
        &template_id,
        &NEW_AMOUNT,
        &7200_u64,
        &String::from_str(&s.env, "retainer v2"),
    );

    s.env.ledger().with_mut(|l| l.timestamp += 1000);
    let second = s.client.trigger_next_recurring_escrow(&schedule_id);
    assert_eq!(
        s.client.get_escrow_details(&s.customer, &second).amount,
        NEW_AMOUNT
    );
}

#[test]
fn update_template_by_non_owner_fails() {
    let s = setup();
    let template_id = create_template(&s);
    let other = Address::generate(&s.env);

    let result = s.client.try_update_template(
        &other,
        &template_id,
        &NEW_AMOUNT,
        &7200_u64,
        &String::from_str(&s.env, "hijack"),
    );
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));
    assert_eq!(s.client.get_template(&template_id).version, 1);
}

#[test]
fn update_missing_template_fails() {
    let s = setup();
    let result = s.client.try_update_template(
        &s.merchant,
        &99_u64,
        &NEW_AMOUNT,
        &7200_u64,
        &String::from_str(&s.env, "x"),
    );
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::TemplateNotFound))));
}

#[test]
fn update_deactivated_template_fails() {
    let s = setup();
    let template_id = create_template(&s);
    s.client.deactivate_template(&s.merchant, &template_id);

    let result = s.client.try_update_template(
        &s.merchant,
        &template_id,
        &NEW_AMOUNT,
        &7200_u64,
        &String::from_str(&s.env, "x"),
    );
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::TemplateInactive))));
}

#[test]
fn update_template_rejects_non_positive_amount() {
    let s = setup();
    let template_id = create_template(&s);

    let result = s.client.try_update_template(
        &s.merchant,
        &template_id,
        &0_i128,
        &7200_u64,
        &String::from_str(&s.env, "x"),
    );
    assert_eq!(
        result,
        Err(Ok(Error::Escrow(EscrowError::InvalidTemplateParams)))
    );
    assert_eq!(s.client.get_template(&template_id).amount, AMOUNT);
}
