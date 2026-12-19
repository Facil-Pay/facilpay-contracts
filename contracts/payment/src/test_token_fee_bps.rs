#![cfg(test)]
mod tests {
    use crate::{
        BasicError, Currency, Error, FeatureExtError, FeeConfig, PaymentContract,
        PaymentContractClient,
    };
    use soroban_sdk::{
        testutils::{Address as AddressTestUtils, Events},
        Address, Env, Symbol, TryFromVal,
    };

    fn setup_env() -> (Env, PaymentContractClient<'static>, Address) {
        let env = Env::default();
        env.mock_all_auths();

        let contract_id = env.register(PaymentContract, ());
        let client = PaymentContractClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        client.initialize(&admin);

        // 2% global rate, no minimum so the rate is observable directly
        client.set_fee_config(
            &admin,
            &FeeConfig {
                fee_bps: 200,
                min_fee: 0,
                max_fee: 10_000,
                treasury: Address::generate(&env),
                fee_token: Address::generate(&env),
                active: true,
            },
        );

        (env, client, admin)
    }

    #[test]
    fn test_unset_token_falls_back_to_global_rate() {
        let (env, client, _admin) = setup_env();
        let token = Address::generate(&env);

        assert_eq!(client.get_token_fee_bps(&token), 200);
    }

    #[test]
    fn test_set_and_remove_token_rate() {
        let (env, client, admin) = setup_env();
        let token = Address::generate(&env);

        client.set_token_fee_bps(&admin, &token, &50);
        assert_eq!(client.get_token_fee_bps(&token), 50);

        client.remove_token_fee_bps(&admin, &token);
        assert_eq!(client.get_token_fee_bps(&token), 200);
    }

    #[test]
    fn test_token_rate_is_scoped_to_its_token() {
        let (env, client, admin) = setup_env();
        let stable = Address::generate(&env);
        let volatile = Address::generate(&env);

        client.set_token_fee_bps(&admin, &stable, &50);
        assert_eq!(client.get_token_fee_bps(&stable), 50);
        assert_eq!(client.get_token_fee_bps(&volatile), 200);
    }

    #[test]
    fn test_fee_bps_out_of_range_rejected() {
        let (env, client, admin) = setup_env();
        let token = Address::generate(&env);

        assert_eq!(
            client.try_set_token_fee_bps(&admin, &token, &10_001),
            Err(Ok(Error::Basic(BasicError::InvalidBps)))
        );
        assert_eq!(
            client.try_set_token_fee_bps(&admin, &token, &0),
            Err(Ok(Error::Basic(BasicError::InvalidBps)))
        );
        assert_eq!(client.get_token_fee_bps(&token), 200);
    }

    #[test]
    fn test_non_admin_cannot_set_or_remove() {
        let (env, client, admin) = setup_env();
        let outsider = Address::generate(&env);
        let token = Address::generate(&env);
        client.set_token_fee_bps(&admin, &token, &50);

        assert_eq!(
            client.try_set_token_fee_bps(&outsider, &token, &100),
            Err(Ok(Error::Basic(BasicError::Unauthorized)))
        );
        assert_eq!(
            client.try_remove_token_fee_bps(&outsider, &token),
            Err(Ok(Error::Basic(BasicError::Unauthorized)))
        );
        assert_eq!(client.get_token_fee_bps(&token), 50);
    }

    #[test]
    fn test_remove_unset_token_rate_errors() {
        let (env, client, admin) = setup_env();
        let token = Address::generate(&env);

        assert_eq!(
            client.try_remove_token_fee_bps(&admin, &token),
            Err(Ok(Error::FeatureExt(FeatureExtError::TokenFeeBpsNotSet)))
        );
    }

    #[test]
    fn test_calculate_fee_uses_token_rate() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);
        let customer = Address::generate(&env);
        let stable = Address::generate(&env);
        let volatile = Address::generate(&env);
        client.set_token_fee_bps(&admin, &stable, &50);

        // 0.5% on the stable token, global 2% on the volatile one
        assert_eq!(
            client.calculate_fee(&10_000, &merchant, &customer, &Currency::USDC, &stable),
            50
        );
        assert_eq!(
            client.calculate_fee(&10_000, &merchant, &customer, &Currency::USDC, &volatile),
            200
        );
    }

    #[test]
    fn test_set_and_remove_emit_events() {
        let (env, client, admin) = setup_env();
        let token = Address::generate(&env);

        client.set_token_fee_bps(&admin, &token, &75);
        let events = env.events().all();
        assert!(events.iter().any(|e| {
            Symbol::try_from_val(&env, &e.1.get(0).unwrap_or_default()).ok()
                == Some(Symbol::new(&env, "token_fee_bps_set"))
        }));

        client.remove_token_fee_bps(&admin, &token);
        let events = env.events().all();
        assert!(events.iter().any(|e| {
            Symbol::try_from_val(&env, &e.1.get(0).unwrap_or_default()).ok()
                == Some(Symbol::new(&env, "token_fee_bps_removed"))
        }));
    }
}
