#![cfg(test)]
mod tests {
    use crate::{
        BasicError, Error, FeatureExtError, FeeConfig, FeeTier, PaymentContract,
        PaymentContractClient,
    };
    use soroban_sdk::{
        testutils::{Address as AddressTestUtils, Events, Ledger},
        Address, Env, String, Symbol, TryFromVal,
    };

    fn setup_env() -> (Env, PaymentContractClient<'static>, Address) {
        let env = Env::default();
        env.mock_all_auths();
        env.ledger().set_timestamp(1_000);

        let contract_id = env.register(PaymentContract, ());
        let client = PaymentContractClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        client.initialize(&admin);

        // 2% platform rate, no minimum so the rate is observable directly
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
    fn test_override_replaces_tier_rate() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);

        assert_eq!(client.get_effective_fee_bps(&merchant), 200);

        client.set_merchant_fee_override(&admin, &merchant, &50, &5_000);

        assert_eq!(client.get_effective_fee_bps(&merchant), 50);
        let record = client.get_merchant_fee_override(&merchant).unwrap();
        assert_eq!(record.fee_bps, 50);
        assert_eq!(record.expires_at, 5_000);
        assert_eq!(record.set_by, admin);
    }

    #[test]
    fn test_override_bypasses_tier_discount() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);
        client.manually_set_merchant_tier(&admin, &merchant, &FeeTier::Enterprise);

        client.set_merchant_fee_override(&admin, &merchant, &300, &5_000);

        assert_eq!(client.get_effective_fee_bps(&merchant), 300);
    }

    #[test]
    fn test_waiver_applies_on_top_of_override() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);
        let reason = String::from_str(&env, "negotiated");

        client.set_merchant_fee_override(&admin, &merchant, &100, &5_000);
        client.grant_fee_waiver(&admin, &merchant, &5_000, &5_000, &reason);

        // 100 bps with a 50% waiver
        assert_eq!(client.get_effective_fee_bps(&merchant), 50);
    }

    #[test]
    fn test_expired_override_falls_back_to_tier_rate() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);
        client.manually_set_merchant_tier(&admin, &merchant, &FeeTier::Premium);

        client.set_merchant_fee_override(&admin, &merchant, &50, &5_000);
        assert_eq!(client.get_effective_fee_bps(&merchant), 50);

        // Past expiry: tier-derived rate (Premium: 200 - 7.5% = 185 bps)
        env.ledger().set_timestamp(5_001);
        assert_eq!(client.get_effective_fee_bps(&merchant), 185);
        assert!(client.get_merchant_fee_override(&merchant).is_none());
    }

    #[test]
    fn test_override_active_at_expiry_timestamp() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);

        client.set_merchant_fee_override(&admin, &merchant, &50, &5_000);

        env.ledger().set_timestamp(5_000);
        assert_eq!(client.get_effective_fee_bps(&merchant), 50);
    }

    #[test]
    fn test_set_override_emits_event() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);

        client.set_merchant_fee_override(&admin, &merchant, &50, &5_000);

        let events = env.events().all();
        assert!(events.iter().any(|e| {
            Symbol::try_from_val(&env, &e.1.get(0).unwrap_or_default()).ok()
                == Some(Symbol::new(&env, "merchant_fee_override_set"))
        }));
    }

    #[test]
    fn test_non_admin_cannot_set_override() {
        let (env, client, _admin) = setup_env();
        let merchant = Address::generate(&env);
        let outsider = Address::generate(&env);

        assert_eq!(
            client.try_set_merchant_fee_override(&outsider, &merchant, &50, &5_000),
            Err(Ok(Error::Basic(BasicError::Unauthorized)))
        );
    }

    #[test]
    fn test_override_rejects_invalid_bps() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);

        assert_eq!(
            client.try_set_merchant_fee_override(&admin, &merchant, &0, &5_000),
            Err(Ok(Error::Basic(BasicError::InvalidBps)))
        );
        assert_eq!(
            client.try_set_merchant_fee_override(&admin, &merchant, &10_001, &5_000),
            Err(Ok(Error::Basic(BasicError::InvalidBps)))
        );
    }

    #[test]
    fn test_override_rejects_expiry_not_in_future() {
        let (env, client, admin) = setup_env();
        let merchant = Address::generate(&env);

        assert_eq!(
            client.try_set_merchant_fee_override(&admin, &merchant, &50, &1_000),
            Err(Ok(Error::FeatureExt(
                FeatureExtError::InvalidFeeOverrideExpiry
            )))
        );
        assert!(client.get_merchant_fee_override(&merchant).is_none());
    }
}
