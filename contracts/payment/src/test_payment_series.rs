#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Env,
};

fn setup(
    env: &Env,
) -> (
    PaymentContractClient<'_>,
    Address,
    Address,
    Address,
    Address,
    Address,
) {
    let id = env.register(PaymentContract, ());
    let client = PaymentContractClient::new(env, &id);
    let admin = Address::generate(env);
    env.mock_all_auths();
    client.initialize(&admin);

    let token_admin = Address::generate(env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_address = token_contract.address();
    let asset_client = token::StellarAssetClient::new(env, &token_address);

    let customer = Address::generate(env);
    let merchant = Address::generate(env);
    asset_client.mint(&customer, &1_000_000i128);
    token::Client::new(env, &token_address).approve(&customer, &id, &1_000_000i128, &100_000);

    (client, id, admin, merchant, customer, token_address)
}

/// A series of 3 payments records one series id on every payment and spaces them by `interval`.
#[test]
fn test_schedule_series_creates_linked_payments() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, merchant, customer, token) = setup(&env);

    let series_id = client.schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &1_000u64,
        &3u32,
    );
    assert_eq!(series_id, 1);

    let series = client.get_payment_series(&series_id);
    assert_eq!(series.first_payment_id, 1);
    assert_eq!(series.count, 3);
    assert!(!series.cancelled);

    for offset in 0..3u64 {
        let payment = client.get_scheduled_payment(&(1 + offset));
        assert_eq!(payment.series_id, Some(series_id));
        assert_eq!(payment.scheduled_at, 5_000 + offset * 1_000);
        assert_eq!(payment.amount, 100);
        assert!(!payment.executed);
        assert!(!payment.cancelled);
    }

    // All payments are escrowed up front.
    assert_eq!(
        token::Client::new(&env, &token).balance(&customer),
        1_000_000 - 300
    );
}

/// A standalone scheduled payment records no series.
#[test]
fn test_standalone_payment_has_no_series() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, merchant, customer, token) = setup(&env);

    let payment_id = client.schedule_payment(&customer, &merchant, &token, &100i128, &5_000u64);
    assert_eq!(client.get_scheduled_payment(&payment_id).series_id, None);
}

/// `count` must be between 1 and MAX_SERIES_COUNT.
#[test]
fn test_schedule_series_count_bounds() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, merchant, customer, token) = setup(&env);

    let zero = client.try_schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &1_000u64,
        &0u32,
    );
    assert_eq!(
        zero,
        Err(Ok(Error::FeatureExt(FeatureExtError::InvalidSeriesCount)))
    );

    let too_many = client.try_schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &1_000u64,
        &(MAX_SERIES_COUNT + 1),
    );
    assert_eq!(
        too_many,
        Err(Ok(Error::FeatureExt(FeatureExtError::InvalidSeriesCount)))
    );

    let at_max = client.schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &1i128,
        &5_000u64,
        &1_000u64,
        &MAX_SERIES_COUNT,
    );
    assert_eq!(client.get_payment_series(&at_max).count, MAX_SERIES_COUNT);
}

/// Zero interval, non-positive amount and a first time in the past are all rejected.
#[test]
fn test_schedule_series_invalid_inputs_rejected() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, merchant, customer, token) = setup(&env);

    let zero_interval = client.try_schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &0u64,
        &2u32,
    );
    assert_eq!(
        zero_interval,
        Err(Ok(Error::Basic(BasicError::InvalidInterval)))
    );

    let zero_amount = client.try_schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &0i128,
        &5_000u64,
        &1_000u64,
        &2u32,
    );
    assert_eq!(
        zero_amount,
        Err(Ok(Error::Basic(BasicError::InvalidAmount)))
    );

    let past = client.try_schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &1_000u64,
        &1_000u64,
        &2u32,
    );
    assert_eq!(
        past,
        Err(Ok(Error::Payment(PaymentError::InvalidScheduleTime)))
    );
}

/// Cancelling a series refunds only the payments that have not executed or been cancelled.
#[test]
fn test_cancel_series_refunds_unexecuted_payments() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, merchant, customer, token) = setup(&env);
    let token_client = token::Client::new(&env, &token);

    let series_id = client.schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &1_000u64,
        &3u32,
    );
    // Payment 2 is cancelled on its own, so the series must not refund it twice.
    client.cancel_scheduled_payment(&customer, &2u64);
    assert_eq!(token_client.balance(&customer), 1_000_000 - 300 + 100);

    // Payment 1 executes once due.
    env.ledger().set_timestamp(5_000);
    client.execute_scheduled_payment(&1u64);

    let balance_before = token_client.balance(&customer);
    client.cancel_payment_series(&customer, &series_id);
    // Only payment 3 is left to refund.
    assert_eq!(token_client.balance(&customer), balance_before + 100);

    let series = client.get_payment_series(&series_id);
    assert!(series.cancelled);
    assert!(client.get_scheduled_payment(&1u64).executed);
    assert!(!client.get_scheduled_payment(&1u64).cancelled);
    assert!(client.get_scheduled_payment(&2u64).cancelled);
    assert!(client.get_scheduled_payment(&3u64).cancelled);

    // Cancelled payments can no longer execute.
    let result = client.try_execute_scheduled_payment(&3u64);
    assert_eq!(
        result,
        Err(Ok(Error::Payment(PaymentError::ScheduledPaymentCancelled)))
    );
}

/// The admin may cancel a series; an unrelated caller may not.
#[test]
fn test_cancel_series_authorization() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, admin, merchant, customer, token) = setup(&env);

    let series_id = client.schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &1_000u64,
        &2u32,
    );

    let stranger = Address::generate(&env);
    let result = client.try_cancel_payment_series(&stranger, &series_id);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::Unauthorized))));

    client.cancel_payment_series(&admin, &series_id);
    assert!(client.get_payment_series(&series_id).cancelled);
}

/// A series can be cancelled only once.
#[test]
fn test_cancel_series_twice_rejected() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, merchant, customer, token) = setup(&env);

    let series_id = client.schedule_payment_series(
        &customer,
        &merchant,
        &token,
        &100i128,
        &5_000u64,
        &1_000u64,
        &2u32,
    );
    client.cancel_payment_series(&customer, &series_id);

    let result = client.try_cancel_payment_series(&customer, &series_id);
    assert_eq!(
        result,
        Err(Ok(Error::FeatureExt(FeatureExtError::SeriesAlreadyCancelled)))
    );
}

/// An unknown series id is reported as not found.
#[test]
fn test_unknown_series_not_found() {
    let env = Env::default();
    env.ledger().set_timestamp(1_000);
    let (client, _id, _admin, _merchant, customer, _token) = setup(&env);

    let result = client.try_get_payment_series(&99u64);
    assert_eq!(
        result,
        Err(Ok(Error::FeatureExt(FeatureExtError::SeriesNotFound)))
    );
    let result = client.try_cancel_payment_series(&customer, &99u64);
    assert_eq!(
        result,
        Err(Ok(Error::FeatureExt(FeatureExtError::SeriesNotFound)))
    );
}
