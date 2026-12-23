#![cfg(test)]
mod tests {
    use crate::{
        BasicError, Currency, Error, FeatureExtError, PaymentContract, PaymentContractClient,
        PaymentStatus,
    };
    use soroban_sdk::{
        testutils::{Address as AddressTestUtils, Ledger},
        token, Address, Env, String,
    };

    const AMOUNT: i128 = 10_000;

    fn setup_env() -> (
        Env,
        PaymentContractClient<'static>,
        Address,
        Address,
        Address,
    ) {
        let env = Env::default();
        env.mock_all_auths_allowing_non_root_auth();

        let contract_id = env.register(PaymentContract, ());
        let client = PaymentContractClient::new(&env, &contract_id);

        let admin = Address::generate(&env);
        let merchant = Address::generate(&env);
        client.initialize(&admin);

        let token_admin = Address::generate(&env);
        let token = env
            .register_stellar_asset_contract_v2(token_admin)
            .address();

        env.ledger().set_timestamp(1_000);

        (env, client, admin, merchant, token)
    }

    fn pay_with_referrer(
        env: &Env,
        client: &PaymentContractClient,
        admin: &Address,
        customer: &Address,
        merchant: &Address,
        token: &Address,
        referrer: &Address,
    ) -> u64 {
        token::StellarAssetClient::new(env, token).mint(customer, &AMOUNT);
        token::Client::new(env, token).approve(customer, &client.address, &AMOUNT, &10_000);
        let payment_id = client.create_payment_with_referrer(
            customer,
            merchant,
            &AMOUNT,
            token,
            &Currency::USDC,
            &3600,
            &String::from_str(env, "referral test"),
            referrer,
        );
        client.complete_payment(admin, &payment_id);
        payment_id
    }

    #[test]
    fn test_commission_paid_from_merchant_share_on_completion() {
        let (env, client, admin, merchant, token) = setup_env();
        let referrer = Address::generate(&env);
        let customer = Address::generate(&env);
        client.set_referral_program(&merchant, &1_000, &3_600);

        let payment_id = pay_with_referrer(
            &env, &client, &admin, &customer, &merchant, &token, &referrer,
        );

        assert_eq!(
            client.get_payment(&payment_id).status,
            PaymentStatus::Completed
        );
        let token_client = token::Client::new(&env, &token);
        assert_eq!(token_client.balance(&referrer), 1_000);
        assert_eq!(token_client.balance(&merchant), 9_000);
    }

    #[test]
    fn test_referrer_cannot_be_customer_or_merchant() {
        let (env, client, _admin, merchant, token) = setup_env();
        let customer = Address::generate(&env);
        client.set_referral_program(&merchant, &1_000, &3_600);
        let metadata = String::from_str(&env, "referral test");

        let self_referred = client.try_create_payment_with_referrer(
            &customer,
            &merchant,
            &AMOUNT,
            &token,
            &Currency::USDC,
            &3_600,
            &metadata,
            &customer,
        );
        assert_eq!(
            self_referred,
            Err(Ok(Error::FeatureExt(FeatureExtError::InvalidReferrer)))
        );

        let as_merchant = client.try_create_payment_with_referrer(
            &customer,
            &merchant,
            &AMOUNT,
            &token,
            &Currency::USDC,
            &3_600,
            &metadata,
            &merchant,
        );
        assert_eq!(
            as_merchant,
            Err(Ok(Error::FeatureExt(FeatureExtError::InvalidReferrer)))
        );
    }

    #[test]
    fn test_referral_requires_programme() {
        let (env, client, _admin, merchant, token) = setup_env();
        let customer = Address::generate(&env);
        let referrer = Address::generate(&env);

        let result = client.try_create_payment_with_referrer(
            &customer,
            &merchant,
            &AMOUNT,
            &token,
            &Currency::USDC,
            &3_600,
            &String::from_str(&env, "referral test"),
            &referrer,
        );
        assert_eq!(
            result,
            Err(Ok(Error::FeatureExt(
                FeatureExtError::ReferralProgramNotFound
            )))
        );
    }

    #[test]
    fn test_first_referral_fixes_referrer_and_window() {
        let (env, client, admin, merchant, token) = setup_env();
        let first = Address::generate(&env);
        let second = Address::generate(&env);
        let customer = Address::generate(&env);
        // Window: 100 seconds after the first referral at t = 1_000.
        client.set_referral_program(&merchant, &1_000, &100);

        // Payment 1 at t = 1_000 starts the window and credits `first`.
        pay_with_referrer(&env, &client, &admin, &customer, &merchant, &token, &first);

        // Payment 2 at t = 1_050 is inside the window; `second` is ignored.
        env.ledger().set_timestamp(1_050);
        pay_with_referrer(&env, &client, &admin, &customer, &merchant, &token, &second);

        // Payment 3 at t = 1_101 is past the window: no commission.
        env.ledger().set_timestamp(1_101);
        pay_with_referrer(&env, &client, &admin, &customer, &merchant, &token, &first);

        let token_client = token::Client::new(&env, &token);
        assert_eq!(token_client.balance(&first), 2_000);
        assert_eq!(token_client.balance(&second), 0);
        assert_eq!(token_client.balance(&merchant), 28_000);
    }

    #[test]
    fn test_set_referral_program_validates_inputs() {
        let (_env, client, _admin, merchant, _token) = setup_env();

        assert_eq!(
            client.try_set_referral_program(&merchant, &0, &3_600),
            Err(Ok(Error::Basic(BasicError::InvalidBps)))
        );
        assert_eq!(
            client.try_set_referral_program(&merchant, &10_001, &3_600),
            Err(Ok(Error::Basic(BasicError::InvalidBps)))
        );
        assert_eq!(
            client.try_set_referral_program(&merchant, &1_000, &0),
            Err(Ok(Error::Basic(BasicError::InvalidInterval)))
        );
    }
}
