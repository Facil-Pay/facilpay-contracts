#![cfg(test)]

//! Subscription transfers and batch recurring execution (#772), as documented
//! in the README.

use super::*;
use soroban_sdk::{testutils::Address as _, testutils::Ledger, token, vec, Address, Env, String};

const START: u64 = 1_000;
const INTERVAL: u64 = 100;

struct Setup<'a> {
    env: Env,
    client: PaymentContractClient<'a>,
    admin: Address,
    contract_id: Address,
    customer: Address,
    merchant: Address,
    token: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);
    let contract_id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    let customer = Address::generate(&env);
    Setup {
        merchant: Address::generate(&env),
        customer,
        env,
        client,
        admin,
        contract_id,
        token,
    }
}

/// Mints to `who` and approves the payment contract to pull from them.
fn fund(s: &Setup, who: &Address) {
    token::StellarAssetClient::new(&s.env, &s.token).mint(who, &1_000_000);
    token::Client::new(&s.env, &s.token).approve(who, &s.contract_id, &1_000_000, &10_000);
}

fn create_sub(s: &Setup) -> u64 {
    s.client.create_subscription(
        &s.customer,
        &s.merchant,
        &100,
        &s.token,
        &Currency::USDC,
        &INTERVAL,
        &0,
        &0,
        &String::from_str(&s.env, ""),
        &0,
    )
}

fn customer_sub_ids(s: &Setup, customer: &Address) -> Vec<u64> {
    let mut ids = Vec::new(&s.env);
    for sub in s
        .client
        .get_subscriptions_by_customer(customer, &10, &0)
        .iter()
    {
        ids.push_back(sub.id);
    }
    ids
}

// ── transfer_subscription ────────────────────────────────────────────────────

#[test]
fn active_subscription_moves_to_new_customer() {
    let s = setup();
    fund(&s, &s.customer);
    let first = create_sub(&s);
    let second = create_sub(&s);
    let third = create_sub(&s);
    let new_customer = Address::generate(&s.env);

    s.client
        .transfer_subscription(&s.customer, &first, &new_customer);

    assert_eq!(s.client.get_subscription(&first).customer, new_customer);
    assert_eq!(customer_sub_ids(&s, &new_customer), vec![&s.env, first]);
    // The last entry fills the vacated slot.
    assert_eq!(
        customer_sub_ids(&s, &s.customer),
        vec![&s.env, third, second]
    );
}

#[test]
fn transferred_subscription_charges_the_new_customer() {
    let s = setup();
    fund(&s, &s.customer);
    let id = create_sub(&s);
    let new_customer = Address::generate(&s.env);
    fund(&s, &new_customer);

    s.client
        .transfer_subscription(&s.merchant, &id, &new_customer);
    s.env.ledger().set_timestamp(START + INTERVAL);
    s.client.execute_recurring_payment(&id);

    let token = token::Client::new(&s.env, &s.token);
    assert_eq!(token.balance(&s.customer), 1_000_000);
    assert_eq!(token.balance(&new_customer), 1_000_000 - 100);
}

#[test]
fn paused_subscription_can_be_transferred_and_stays_paused() {
    let s = setup();
    fund(&s, &s.customer);
    let id = create_sub(&s);
    s.client.pause_subscription(&s.customer, &id);
    let new_customer = Address::generate(&s.env);

    s.client
        .transfer_subscription(&s.customer, &id, &new_customer);

    let sub = s.client.get_subscription(&id);
    assert_eq!(sub.customer, new_customer);
    assert_eq!(sub.status, SubscriptionStatus::Paused);
}

#[test]
fn subscription_in_dunning_is_not_transferable() {
    let s = setup();
    // No allowance, so the first charge fails and the subscription enters dunning.
    let id = create_sub(&s);
    s.env.ledger().set_timestamp(START + INTERVAL);
    s.client.execute_recurring_payment(&id);
    assert_eq!(
        s.client.get_subscription(&id).status,
        SubscriptionStatus::InDunning
    );

    assert_eq!(
        s.client
            .try_transfer_subscription(&s.customer, &id, &Address::generate(&s.env)),
        Err(Ok(Error::Subscription(
            SubscriptionError::SubscriptionNotTransferable
        )))
    );
}

#[test]
fn cancelled_subscription_is_not_transferable() {
    let s = setup();
    let id = create_sub(&s);
    s.client.cancel_subscription(&s.customer, &id);
    assert_eq!(
        s.client
            .try_transfer_subscription(&s.customer, &id, &Address::generate(&s.env)),
        Err(Ok(Error::Payment(PaymentError::InvalidStatus)))
    );
}

#[test]
fn transfer_to_current_customer_is_rejected() {
    let s = setup();
    let id = create_sub(&s);
    assert_eq!(
        s.client
            .try_transfer_subscription(&s.customer, &id, &s.customer),
        Err(Ok(Error::Subscription(
            SubscriptionError::InvalidTransferRecipient
        )))
    );
}

#[test]
fn only_customer_or_merchant_can_transfer() {
    let s = setup();
    let id = create_sub(&s);
    let outsider = Address::generate(&s.env);
    assert_eq!(
        s.client
            .try_transfer_subscription(&outsider, &id, &outsider),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    assert_eq!(
        s.client
            .try_transfer_subscription(&s.customer, &99, &outsider),
        Err(Ok(Error::Subscription(SubscriptionError::NotFound)))
    );
}

// ── execute_recurring_payments_batch ─────────────────────────────────────────

fn result(subscription_id: u64, error_code: u32) -> BatchRecurringPaymentResult {
    BatchRecurringPaymentResult {
        subscription_id,
        success: error_code == 0,
        error_code,
    }
}

#[test]
fn batch_reports_one_result_per_id_with_mapped_codes() {
    let s = setup();
    fund(&s, &s.customer);
    let due = create_sub(&s);
    s.env.ledger().set_timestamp(START + INTERVAL);
    let not_due = create_sub(&s);

    let results = s
        .client
        .execute_recurring_payments_batch(&vec![&s.env, due, not_due, 999]);
    assert_eq!(
        results,
        vec![&s.env, result(due, 0), result(not_due, 12), result(999, 10)]
    );
    assert_eq!(s.client.get_subscription(&due).payment_count, 1);
}

#[test]
fn failed_charge_entering_dunning_still_reports_success() {
    let s = setup();
    // No allowance: the transfer fails and the subscription enters dunning.
    let id = create_sub(&s);
    s.env.ledger().set_timestamp(START + INTERVAL);

    let results = s.client.execute_recurring_payments_batch(&vec![&s.env, id]);
    assert_eq!(results, vec![&s.env, result(id, 0)]);
    assert_eq!(
        s.client.get_subscription(&id).status,
        SubscriptionStatus::InDunning
    );
}

#[test]
fn batch_size_is_bounded_by_the_limit() {
    let s = setup();
    assert_eq!(s.client.get_recurring_batch_limit(), 50);
    assert_eq!(
        s.client
            .try_execute_recurring_payments_batch(&Vec::new(&s.env)),
        Err(Ok(Error::Basic(BasicError::InvalidInput)))
    );

    s.client.set_recurring_batch_limit(&s.admin, &2);
    assert_eq!(s.client.get_recurring_batch_limit(), 2);
    assert_eq!(
        s.client
            .try_execute_recurring_payments_batch(&vec![&s.env, 1, 2, 3]),
        Err(Ok(Error::Basic(BasicError::InvalidInput)))
    );
}

#[test]
fn batch_limit_must_be_between_1_and_100_and_set_by_an_admin() {
    let s = setup();
    for bad in [0u32, 101] {
        assert_eq!(
            s.client.try_set_recurring_batch_limit(&s.admin, &bad),
            Err(Ok(Error::Basic(BasicError::InvalidInput)))
        );
    }
    assert_eq!(
        s.client
            .try_set_recurring_batch_limit(&Address::generate(&s.env), &10),
        Err(Ok(Error::Basic(BasicError::Unauthorized)))
    );
    s.client.set_recurring_batch_limit(&s.admin, &100);
    assert_eq!(s.client.get_recurring_batch_limit(), 100);
}
