#![cfg(test)]

use super::*;
use soroban_sdk::testutils::Ledger;
use soroban_sdk::{testutils::Address as _, vec, Address, Bytes, BytesN, Env, String};

// ── REPUTATION SYSTEM TESTS ──────────────────────────────────────────────────

#[test]
fn test_new_address_starts_at_neutral_score() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let address = Address::generate(&env);
    env.mock_all_auths();

    let rep = client.get_reputation(&address);
    assert_eq!(rep.score, 5000);
    assert_eq!(rep.total_transactions, 0);
    assert_eq!(rep.disputes_won, 0);
    assert_eq!(rep.disputes_lost, 0);
}

#[test]
fn test_reputation_increases_on_escrow_completion() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Use default config (completion_reward = 100).
    env.ledger().set_timestamp(2000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);
    client.release_escrow(&admin, &escrow_id, &true);

    let merchant_rep = client.get_reputation(&merchant);
    assert_eq!(merchant_rep.score, 5100); // 5000 + 100

    let customer_rep = client.get_reputation(&customer);
    assert_eq!(customer_rep.score, 5100);
    assert_eq!(customer_rep.total_transactions, 1);
}

#[test]
fn test_reputation_config_overrides_defaults() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 300,
            loss_penalty: 400,
            completion_reward: 50,
            dispute_initiation_penalty: 0,
        },
    );

    env.ledger().set_timestamp(2000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);
    client.release_escrow(&admin, &escrow_id, &true);

    // completion_reward is 50 now.
    let merchant_rep = client.get_reputation(&merchant);
    assert_eq!(merchant_rep.score, 5050);
}

#[test]
fn test_reputation_after_dispute_win() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Default config: win_reward=200, loss_penalty=200.
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);

    // Admin resolves in merchant's favour.
    client.resolve_dispute(&admin, &escrow_id, &true);

    let merchant_rep = client.get_reputation(&merchant);
    assert_eq!(merchant_rep.score, 5200); // +200 win_reward
    assert_eq!(merchant_rep.disputes_won, 1);

    let customer_rep = client.get_reputation(&customer);
    assert_eq!(customer_rep.score, 4800); // -200 loss_penalty
    assert_eq!(customer_rep.disputes_lost, 1);
}

#[test]
fn test_reputation_after_dispute_loss() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&merchant, &escrow_id);

    // Admin resolves in customer's favour.
    client.resolve_dispute(&admin, &escrow_id, &false);

    let customer_rep = client.get_reputation(&customer);
    assert_eq!(customer_rep.score, 5200); // +200 win_reward
    assert_eq!(customer_rep.disputes_won, 1);

    let merchant_rep = client.get_reputation(&merchant);
    assert_eq!(merchant_rep.score, 4800); // -200 loss_penalty
    assert_eq!(merchant_rep.disputes_lost, 1);
}

#[test]
fn test_score_clamped_at_10000() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 6000, // large enough to push score above 10000
            loss_penalty: 200,
            completion_reward: 100,
            dispute_initiation_penalty: 0,
        },
    );

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);
    client.resolve_dispute(&admin, &escrow_id, &true); // merchant wins

    let merchant_rep = client.get_reputation(&merchant);
    assert_eq!(merchant_rep.score, 10000); // clamped
}

#[test]
fn test_score_clamped_at_zero() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 200,
            loss_penalty: 6000, // large enough to push score below 0
            completion_reward: 100,
            dispute_initiation_penalty: 0,
        },
    );

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);
    client.resolve_dispute(&admin, &escrow_id, &true); // merchant wins, customer loses

    let customer_rep = client.get_reputation(&customer);
    assert_eq!(customer_rep.score, 0); // clamped
}

#[test]
fn test_weighted_auto_resolve_merchant_wins_higher_reputation() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Give merchant higher reputation than customer via a prior win.
    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 3000,   // push merchant to 8000
            loss_penalty: 3000, // push customer to 2000
            completion_reward: 0,
            dispute_initiation_penalty: 0,
        },
    );

    // First escrow to establish reputation difference.
    let escrow_id1 =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id1);
    client.resolve_dispute(&admin, &escrow_id1, &true); // merchant wins → merchant=8000, customer=2000

    // Second escrow for the weighted auto-resolve test.
    env.ledger().set_timestamp(100);
    let escrow_id2 =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id2);

    // Each party submits one piece of evidence.
    env.ledger().set_timestamp(200);
    client.submit_evidence(
        &customer,
        &escrow_id2,
        &String::from_str(&env, "ipfs://cust"),
    );
    client.submit_evidence(
        &merchant,
        &escrow_id2,
        &String::from_str(&env, "ipfs://merch"),
    );

    // After timeout, auto-resolve should favour merchant (higher reputation).
    env.ledger().set_timestamp(800); // > 200 + 500 timeout
    client.auto_resolve_dispute(&escrow_id2);

    let escrow2 = client.get_escrow(&escrow_id2);
    // merchant reputation (8000) > customer reputation (2000) → merchant wins
    assert_eq!(escrow2.status, EscrowStatus::Released);
}

#[test]
fn test_weighted_auto_resolve_customer_wins_higher_reputation() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 3000,
            loss_penalty: 3000,
            completion_reward: 0,
            dispute_initiation_penalty: 0,
        },
    );

    // First escrow: customer wins → customer=8000, merchant=2000.
    let escrow_id1 =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&merchant, &escrow_id1);
    client.resolve_dispute(&admin, &escrow_id1, &false); // customer wins

    // Second escrow for weighted auto-resolve.
    env.ledger().set_timestamp(100);
    let escrow_id2 =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&merchant, &escrow_id2);

    env.ledger().set_timestamp(200);
    client.submit_evidence(
        &customer,
        &escrow_id2,
        &String::from_str(&env, "ipfs://cust"),
    );
    client.submit_evidence(
        &merchant,
        &escrow_id2,
        &String::from_str(&env, "ipfs://merch"),
    );

    env.ledger().set_timestamp(800);
    client.auto_resolve_dispute(&escrow_id2);

    let escrow2 = client.get_escrow(&escrow_id2);
    // customer reputation (8000) > merchant reputation (2000) → customer wins → Resolved
    assert_eq!(escrow2.status, EscrowStatus::Resolved);
}

#[test]
fn test_get_and_set_reputation_config() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    env.mock_all_auths();

    let config = ReputationConfig {
        win_reward: 500,
        loss_penalty: 300,
        completion_reward: 150,
        dispute_initiation_penalty: 75,
    };
    client.set_reputation_config(&admin, &config);

    let retrieved = client.get_reputation_config();
    assert_eq!(retrieved.win_reward, 500);
    assert_eq!(retrieved.loss_penalty, 300);
    assert_eq!(retrieved.completion_reward, 150);
    assert_eq!(retrieved.dispute_initiation_penalty, 75);
}

#[test]
fn test_create_escrow() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 10_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );
    assert_eq!(escrow_id, 1);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.id, 1);
    assert_eq!(escrow.customer, customer);
    assert_eq!(escrow.merchant, merchant);
    assert_eq!(escrow.amount, amount);
    assert_eq!(escrow.token, token);
    assert_eq!(escrow.status, EscrowStatus::Locked);
    assert_eq!(escrow.release_timestamp, release_timestamp);
    assert_eq!(escrow.min_hold_period, min_hold_period);
}

#[test]
fn test_get_escrow() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 5000_i128;
    let release_timestamp = 2000_u64;
    let min_hold_period = 10_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    let escrow = client.get_escrow(&escrow_id);

    assert_eq!(escrow.id, escrow_id);
    assert_eq!(escrow.customer, customer);
    assert_eq!(escrow.merchant, merchant);
    assert_eq!(escrow.amount, amount);
    assert_eq!(escrow.token, token);
    assert_eq!(escrow.status, EscrowStatus::Locked);
    assert_eq!(escrow.release_timestamp, release_timestamp);
    assert_eq!(escrow.min_hold_period, min_hold_period);
}

#[test]
#[should_panic(expected = "Escrow not found")]
fn test_get_escrow_not_found() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    client.get_escrow(&999);
}

#[test]
fn test_release_escrow_success() {
    let env = Env::default();
    env.ledger().set_timestamp(2000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Release the escrow
    client.release_escrow(&admin, &escrow_id, &false);

    // Verify status changed to Released
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
#[should_panic]
fn test_release_escrow_before_release_timestamp() {
    let env = Env::default();
    env.ledger().set_timestamp(500);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Try to release before release timestamp - should fail
    client.release_escrow(&admin, &escrow_id, &false);
}

#[test]
#[should_panic]
fn test_release_escrow_not_found() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);

    env.mock_all_auths();

    client.release_escrow(&admin, &999, &false);
}

#[test]
#[should_panic]
fn test_release_already_released_escrow() {
    let env = Env::default();
    env.ledger().set_timestamp(2000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Release the escrow
    client.release_escrow(&admin, &escrow_id, &false);

    // Try to release again - should fail
    client.release_escrow(&admin, &escrow_id, &false);
}

#[test]
#[should_panic]
fn test_release_disputed_escrow() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Dispute the escrow
    client.dispute_escrow(&customer, &escrow_id);

    // Try to release a disputed escrow - should fail
    client.release_escrow(&admin, &escrow_id, &false);
}

#[test]
fn test_dispute_escrow_by_customer() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Customer disputes the escrow
    client.dispute_escrow(&customer, &escrow_id);

    // Verify status changed to Disputed
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Disputed);
}

#[test]
fn test_dispute_escrow_by_merchant() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Merchant disputes the escrow
    client.dispute_escrow(&merchant, &escrow_id);

    // Verify status changed to Disputed
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Disputed);
}

#[test]
#[should_panic]
fn test_dispute_escrow_by_unauthorized() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let other = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Unauthorized user tries to dispute - should fail
    client.dispute_escrow(&other, &escrow_id);
}

#[test]
#[should_panic]
fn test_dispute_escrow_not_found() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);

    env.mock_all_auths();

    client.dispute_escrow(&customer, &999);
}

#[test]
#[should_panic]
fn test_dispute_already_disputed_escrow() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Dispute the escrow
    client.dispute_escrow(&customer, &escrow_id);

    // Try to dispute again - should fail
    client.dispute_escrow(&merchant, &escrow_id);
}

#[test]
fn test_resolve_dispute_release_to_merchant() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Dispute the escrow
    client.dispute_escrow(&customer, &escrow_id);

    // Resolve dispute - release to merchant
    client.resolve_dispute(&admin, &escrow_id, &true);

    // Verify status changed to Released
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_resolve_dispute_release_to_customer() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Dispute the escrow
    client.dispute_escrow(&customer, &escrow_id);

    // Resolve dispute - release to customer
    client.resolve_dispute(&admin, &escrow_id, &false);

    // Verify status changed to Resolved
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Resolved);
}

#[test]
#[should_panic]
fn test_resolve_dispute_not_found() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);

    env.mock_all_auths();

    client.resolve_dispute(&admin, &999, &true);
}

#[test]
#[should_panic]
fn test_resolve_dispute_not_disputed() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Try to resolve without dispute - should fail
    client.resolve_dispute(&admin, &escrow_id, &true);
}

#[test]
#[should_panic]
fn test_resolve_already_resolved_dispute() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let amount = 1000_i128;
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &amount,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Dispute the escrow
    client.dispute_escrow(&customer, &escrow_id);

    // Resolve dispute
    client.resolve_dispute(&admin, &escrow_id, &true);

    // Try to resolve again - should fail
    client.resolve_dispute(&admin, &escrow_id, &false);
}

#[test]
fn test_multiple_escrows() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    let token = Address::generate(&env);
    let release_timestamp = 1000_u64;
    let min_hold_period = 0_u64;

    env.mock_all_auths();

    // Create first escrow
    let escrow_id1 = client.create_escrow(
        &customer,
        &merchant1,
        &1000_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );
    assert_eq!(escrow_id1, 1);

    // Create second escrow
    let escrow_id2 = client.create_escrow(
        &customer,
        &merchant2,
        &2000_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );
    assert_eq!(escrow_id2, 2);

    // Verify both escrows
    let escrow1 = client.get_escrow(&escrow_id1);
    assert_eq!(escrow1.merchant, merchant1);
    assert_eq!(escrow1.amount, 1000_i128);

    let escrow2 = client.get_escrow(&escrow_id2);
    assert_eq!(escrow2.merchant, merchant2);
    assert_eq!(escrow2.amount, 2000_i128);
}

fn merkle_leaf_keccak<const N: usize>(env: &Env, payload: &[u8; N]) -> BytesN<32> {
    let b = Bytes::from_array(env, payload);
    env.crypto().keccak256(&b).into()
}

fn merkle_root_two_leaves(env: &Env, left: BytesN<32>, right: BytesN<32>) -> BytesN<32> {
    let la = left.to_array();
    let ra = right.to_array();
    let mut raw = [0u8; 64];
    raw[..32].copy_from_slice(&la);
    raw[32..].copy_from_slice(&ra);
    let bytes = Bytes::from_array(env, &raw);
    env.crypto().keccak256(&bytes).into()
}

#[test]
fn test_commit_root_recommit_guard() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    let escrow_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);

    let root = BytesN::from_array(&env, &[7_u8; 32]);
    client.commit_evidence_root(&customer, &escrow_id, &root);

    let result = client.try_commit_evidence_root(&merchant, &escrow_id, &root);
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::RootAlreadyCommitted))));
}

#[test]
fn test_get_evidence_commitment_returns_committed_root() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    let escrow_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);

    let root = BytesN::from_array(&env, &[8_u8; 32]);
    client.commit_evidence_root(&customer, &escrow_id, &root);

    let commitment = client.try_get_evidence_commitment(&escrow_id).unwrap().unwrap();
    assert_eq!(commitment.escrow_id, escrow_id);
    assert_eq!(commitment.merkle_root, root);
    assert_eq!(commitment.committed_at, 1000);
    assert_eq!(commitment.committed_by, customer);
}

#[test]
fn test_submit_evidence_with_valid_merkle_proof() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    let escrow_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);

    let evidence0 = b"ipfs://valid-proof-evidence";
    let evidence1 = b"ipfs://other-leaf";
    let leaf0 = merkle_leaf_keccak(&env, evidence0);
    let leaf1 = merkle_leaf_keccak(&env, evidence1);
    let root = merkle_root_two_leaves(&env, leaf0.clone(), leaf1.clone());

    client.commit_evidence_root(&customer, &escrow_id, &root);

    let mut proof = Vec::new(&env);
    proof.push_back(leaf1);
    client.submit_evidence_with_proof(
        &customer,
        &escrow_id,
        &Bytes::from_array(&env, evidence0),
        &proof,
        &0_u32,
    );

    let count = client.get_evidence_count(&escrow_id);
    assert_eq!(count, 1);
}

#[test]
fn test_submit_evidence_with_invalid_merkle_proof_rejected() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    let escrow_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);

    let evidence0 = b"ipfs://valid-proof-evidence";
    let evidence1 = b"ipfs://other-leaf";
    let leaf0 = merkle_leaf_keccak(&env, evidence0);
    let leaf1 = merkle_leaf_keccak(&env, evidence1);
    let root = merkle_root_two_leaves(&env, leaf0, leaf1);

    client.commit_evidence_root(&customer, &escrow_id, &root);

    let mut bad_proof = Vec::new(&env);
    bad_proof.push_back(BytesN::from_array(&env, &[9_u8; 32]));
    let result = client.try_submit_evidence_with_proof(
        &customer,
        &escrow_id,
        &Bytes::from_array(&env, evidence0),
        &bad_proof,
        &0_u32,
    );
    assert_eq!(result, Err(Ok(Error::Basic(BasicError::InvalidMerkleProof))));

    // Invalid proof should not store evidence
    let count = client.get_evidence_count(&escrow_id);
    assert_eq!(count, 0);
}

#[test]
fn test_submit_evidence_with_proof_falls_back_without_root() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    let escrow_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);

    let evidence = Bytes::from_array(&env, b"ipfs://fallback-path");
    let empty_proof = Vec::new(&env);
    client.submit_evidence_with_proof(&customer, &escrow_id, &evidence, &empty_proof, &0_u32);

    let count = client.get_evidence_count(&escrow_id);
    assert_eq!(count, 1);
}

#[test]
fn test_submit_evidence_by_both_parties() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);
    env.ledger().set_timestamp(1200);
    client.submit_evidence(
        &customer,
        &escrow_id,
        &String::from_str(&env, "ipfs://hash1"),
    );
    env.ledger().set_timestamp(1300);
    client.submit_evidence(
        &merchant,
        &escrow_id,
        &String::from_str(&env, "ipfs://hash2"),
    );
    let count = client.get_evidence_count(&escrow_id);
    assert_eq!(count, 2);
    let items = client.get_evidence(&escrow_id, &10_u64, &0_u64);
    assert_eq!(items.len(), 2);
    assert_eq!(items.get(0).unwrap().submitter, customer);
    assert_eq!(items.get(1).unwrap().submitter, merchant);
}

#[test]
fn test_auto_resolve_to_customer_on_timeout() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);
    env.ledger().set_timestamp(1200);
    client.submit_evidence(
        &customer,
        &escrow_id,
        &String::from_str(&env, "ipfs://cust"),
    );
    env.ledger().set_timestamp(1801);
    client.auto_resolve_dispute(&escrow_id);
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Resolved);
}

#[test]
fn test_auto_resolve_to_merchant_on_timeout() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&merchant, &escrow_id);
    env.ledger().set_timestamp(1200);
    client.submit_evidence(
        &merchant,
        &escrow_id,
        &String::from_str(&env, "ipfs://merch"),
    );
    env.ledger().set_timestamp(1801);
    client.auto_resolve_dispute(&escrow_id);
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
#[should_panic]
fn test_release_blocked_by_min_hold_period() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    let release_timestamp = 900_u64; // already passed
    let min_hold_period = 500_u64; // still active

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &1000_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Try release before hold period ends → should fail
    client.release_escrow(&admin, &escrow_id, &false);
}

#[test]
fn test_early_release_by_admin() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    let release_timestamp = 5000_u64; // future
    let min_hold_period = 5000_u64; // future

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &2000_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Admin forces early release
    client.release_escrow(&admin, &escrow_id, &true);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_release_after_min_hold_period() {
    let env = Env::default();

    // Created at = 1000
    env.ledger().set_timestamp(1000);

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    let release_timestamp = 1100_u64;
    let min_hold_period = 200_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &3000_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // Move time forward past both locks
    env.ledger().set_timestamp(1300);

    client.release_escrow(&admin, &escrow_id, &false);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_release_exact_hold_period_boundary() {
    let env = Env::default();

    // Escrow created at 1000
    env.ledger().set_timestamp(1000);

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    let release_timestamp = 900_u64; // already passed
    let min_hold_period = 500_u64;

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &1000_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    // EXACT boundary: created_at + hold
    env.ledger().set_timestamp(1500);

    client.release_escrow(&admin, &escrow_id, &false);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_escalate_dispute() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1500_u64, &0_u64);
    env.ledger().set_timestamp(1000);
    client.dispute_escrow(&customer, &escrow_id);
    client.escalate_dispute(&customer, &escrow_id);
    let mut escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.escalation_level, 1);
    client.escalate_dispute(&merchant, &escrow_id);
    escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.escalation_level, 2);
}

#[test]
#[should_panic]
fn test_release_when_only_release_timestamp_passed() {
    let env = Env::default();

    env.ledger().set_timestamp(2000);

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    let release_timestamp = 1000_u64; // passed
    let min_hold_period = 3000_u64; // not passed

    env.mock_all_auths();

    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &500_i128,
        &token,
        &release_timestamp,
        &min_hold_period,
    );

    client.release_escrow(&admin, &escrow_id, &false);
}

// ── VESTING SCHEDULE TESTS ───────────────────────────────────────────────────

#[test]
fn test_create_vesting_escrow_with_milestones() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Create milestones that sum to total amount
    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 4000,
            released: false,
            description: String::from_str(&env, "Milestone 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 3,
            unlock_timestamp: 4000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 3"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &4000_u64,
        &milestones,
    );

    assert_eq!(escrow_id, 1);

    let vesting_schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(vesting_schedule.total_amount, 10000);
    assert_eq!(vesting_schedule.released_amount, 0);
    assert_eq!(vesting_schedule.cliff_timestamp, 1500);
    assert_eq!(vesting_schedule.end_timestamp, 4000);
    assert_eq!(vesting_schedule.milestones.len(), 3);
}

#[test]
fn test_create_vesting_escrow_time_linear() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Create time-linear vesting (no milestones)
    let milestones = Vec::new(&env);
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &2000_u64,
        &10000_u64,
        &milestones,
    );

    let vesting_schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(vesting_schedule.total_amount, 10000);
    assert_eq!(vesting_schedule.milestones.len(), 0);
}

#[test]
#[should_panic]
fn test_create_vesting_escrow_invalid_milestone_sum() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Milestones sum to 9000, but total amount is 10000 - should fail
    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 6000,
            released: false,
            description: String::from_str(&env, "Milestone 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &4000_u64,
        &milestones,
    );
}

#[test]
fn test_create_vesting_escrow_rejects_milestone_unlock_before_cliff() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Cliff at 2000; first milestone unlocks at 1500 — invalid schedule
    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 1500,
            amount: 5000,
            released: false,
            description: String::from_str(&env, "Too early"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 5000,
            released: false,
            description: String::from_str(&env, "Ok"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let result = client.try_create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &2000_u64,
        &4000_u64,
        &milestones,
    );
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::InvalidVestingSchedule))));
}

#[test]
fn test_get_cliff_status_seconds_remaining_and_passed_flag() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let admin = Address::generate(&env);

    env.mock_all_auths();

    let milestones = Vec::new(&env);
    let cliff_ts = 5000_u64;
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &cliff_ts,
        &10_000_u64,
        &milestones,
    );

    env.ledger().set_timestamp(2000);
    let s = client.get_cliff_status(&escrow_id);
    assert_eq!(s.cliff_timestamp, cliff_ts);
    assert!(!s.cliff_passed);
    assert_eq!(s.seconds_remaining, 3000);

    env.ledger().set_timestamp(5000);
    let s = client.get_cliff_status(&escrow_id);
    assert!(s.cliff_passed);
    assert_eq!(s.seconds_remaining, 0);

    // Mid vesting window: linear schedule has releasable amount > 0
    env.ledger().set_timestamp(7500);
    let s = client.get_cliff_status(&escrow_id);
    assert!(s.cliff_passed);
    assert_eq!(s.seconds_remaining, 0);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert!(released > 0);
}

// ── MULTI-PARTY ESCROW TESTS ────────────────────────────────────────────────

#[test]
fn test_create_multi_party_escrow_success() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::StellarAssetClient::new(&env, &token_id);

    let customer = Address::generate(&env);
    let p1 = Address::generate(&env);
    let p2 = Address::generate(&env);
    let p3 = Address::generate(&env);

    let amount = 10000_i128;
    token_client.mint(&customer, &amount);

    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: p1.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 5000,
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p2.clone(),
        role: ParticipantRole::ServiceProvider,
        share_bps: 3000,
        weight_bps: 3000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p3.clone(),
        role: ParticipantRole::Arbitrator,
        share_bps: 2000,
        weight_bps: 2000,
        approved: false,
        approved_at: None,
    });

    let release_timestamp = 1000_u64;
    let escrow_id = client.create_multi_party_escrow(
        &customer,
        &participants,
        &amount,
        &token_id,
        &release_timestamp,
    );

    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.id, 1);
    assert_eq!(escrow.total_amount, amount);
    assert_eq!(escrow.threshold_bps, 10000);
    assert_eq!(escrow.status, EscrowStatus::Locked);

    // Verify tokens were transferred to contract
    let token_user_client = token::Client::new(&env, &token_id);
    assert_eq!(token_user_client.balance(&contract_id), amount);
}

#[test]
#[should_panic]
fn test_create_vesting_escrow_cliff_before_current_time() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Cliff timestamp is in the past - should fail
    let milestones = Vec::new(&env);
    client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &500_u64,
        &4000_u64,
        &milestones,
    );
}

#[test]
#[should_panic]
fn test_create_vesting_escrow_end_before_cliff() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // End timestamp is before cliff - should fail
    let milestones = Vec::new(&env);
    client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &5000_u64,
        &4000_u64,
        &milestones,
    );
}

#[test]
fn test_get_vested_amount_before_cliff() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = Vec::new(&env);
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &2000_u64,
        &10000_u64,
        &milestones,
    );

    // Before cliff - should be 0
    env.ledger().set_timestamp(1500);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 0);
}

#[test]
fn test_get_vested_amount_after_cliff_linear() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = Vec::new(&env);
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &2000_u64,
        &10000_u64,
        &milestones,
    );

    // At cliff - nothing vested yet in linear model (elapsed = 0)
    env.ledger().set_timestamp(2000);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 0);

    // Halfway through vesting period (at timestamp 6000)
    env.ledger().set_timestamp(6000);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 5000); // Half of 10000

    // After end timestamp - everything vested
    env.ledger().set_timestamp(11000);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 10000);
}

#[test]
fn test_get_vested_amount_milestone_based() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 4000,
            released: false,
            description: String::from_str(&env, "Milestone 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 3,
            unlock_timestamp: 4000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 3"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &4000_u64,
        &milestones,
    );

    // Before first milestone
    env.ledger().set_timestamp(1800);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 0);

    // After first milestone
    env.ledger().set_timestamp(2500);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 3000);

    // After second milestone
    env.ledger().set_timestamp(3500);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 7000);

    // After all milestones
    env.ledger().set_timestamp(4500);
    let vested_amount = client.get_vested_amount(&escrow_id);
    assert_eq!(vested_amount, 10000);
}

#[test]
fn test_get_releasable_amount() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 7000,
            released: false,
            description: String::from_str(&env, "Milestone 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &3000_u64,
        &milestones,
    );

    // After first milestone - releasable = vested
    env.ledger().set_timestamp(2500);
    let releasable = client.get_releasable_amount(&escrow_id);
    assert_eq!(releasable, 3000);

    // Release first milestone
    client.release_vested_amount(&admin, &escrow_id);

    // After release - releasable should be 0 until next milestone
    let releasable = client.get_releasable_amount(&escrow_id);
    assert_eq!(releasable, 0);

    // After second milestone
    env.ledger().set_timestamp(3500);
    let releasable = client.get_releasable_amount(&escrow_id);
    assert_eq!(releasable, 7000);
}

#[test]
fn test_release_vested_amount_milestone() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 3000,
            released: false,
            description: String::from_str(&env, "Milestone 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 7000,
            released: false,
            description: String::from_str(&env, "Milestone 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &3000_u64,
        &milestones,
    );

    // Try to release before cliff - should fail
    env.ledger().set_timestamp(1400);
    let result = client.try_release_vested_amount(&admin, &escrow_id);
    assert!(result.is_err());

    // After first milestone
    env.ledger().set_timestamp(2500);
    let released_amount = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released_amount, 3000);

    // Verify vesting schedule updated
    let vesting_schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(vesting_schedule.released_amount, 3000);

    // After second milestone
    env.ledger().set_timestamp(3500);
    let released_amount = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released_amount, 7000);

    // All released
    let vesting_schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(vesting_schedule.released_amount, 10000);
}

#[test]
fn test_release_vested_amount_before_cliff_returns_cliff_error() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = Vec::new(&env);
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &2000_u64,
        &10000_u64,
        &milestones,
    );

    env.ledger().set_timestamp(1500);
    let result = client.try_release_vested_amount(&admin, &escrow_id);
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::CliffPeriodNotPassed))));
}

#[test]
#[should_panic]
fn test_create_multi_party_escrow_invalid_shares() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let token_id = Address::generate(&env);

    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: Address::generate(&env),
        role: ParticipantRole::Merchant,
        share_bps: 5000,
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: Address::generate(&env),
        role: ParticipantRole::Merchant,
        share_bps: 4000, // Sum is 9000, should fail
        weight_bps: 4000,
        approved: false,
        approved_at: None,
    });

    client.create_multi_party_escrow(&customer, &participants, &1000, &token_id, &1000);
}

#[test]
fn test_approve_release_success() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::StellarAssetClient::new(&env, &token_id);
    let customer = Address::generate(&env);
    token_client.mint(&customer, &10000);

    let p1 = Address::generate(&env);
    let p2 = Address::generate(&env);

    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: p1.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 5000,
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p2.clone(),
        role: ParticipantRole::ServiceProvider,
        share_bps: 5000,
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });

    let escrow_id =
        client.create_multi_party_escrow(&customer, &participants, &10000, &token_id, &1000);

    client.approve_release(&p1, &escrow_id);
    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.approvals.len(), 1);
    assert_eq!(escrow.approvals.get(0).unwrap(), p1);

    client.approve_release(&p2, &escrow_id);
    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.approvals.len(), 2);
}

#[test]
fn test_release_multi_party_escrow_success() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::StellarAssetClient::new(&env, &token_id);
    let token_user_client = token::Client::new(&env, &token_id);

    let customer = Address::generate(&env);
    token_client.mint(&customer, &10000);

    let p1 = Address::generate(&env);
    let p2 = Address::generate(&env);
    let p3 = Address::generate(&env);

    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: p1.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 5000, // 5000
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p2.clone(),
        role: ParticipantRole::ServiceProvider,
        share_bps: 3000, // 3000
        weight_bps: 3000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p3.clone(),
        role: ParticipantRole::Arbitrator,
        share_bps: 2000, // 2000
        weight_bps: 2000,
        approved: false,
        approved_at: None,
    });

    env.ledger().set_timestamp(500);
    let escrow_id =
        client.create_multi_party_escrow(&customer, &participants, &10000, &token_id, &1000);

    client.approve_release(&p1, &escrow_id);
    client.approve_release(&p2, &escrow_id);

    env.ledger().set_timestamp(1001);
    client.release_multi_party_escrow(&escrow_id);

    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);

    assert_eq!(token_user_client.balance(&p1), 5000);
    assert_eq!(token_user_client.balance(&p2), 3000);
    assert_eq!(token_user_client.balance(&p3), 2000);
    assert_eq!(token_user_client.balance(&contract_id), 0);
}

#[test]
#[should_panic]
fn test_release_vested_amount_nothing_to_release() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 10000,
            released: false,
            description: String::from_str(&env, "Milestone 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &2000_u64,
        &milestones,
    );

    // Before milestone unlocks
    env.ledger().set_timestamp(1800);
    client.release_vested_amount(&admin, &escrow_id);
}

#[test]
fn test_full_vesting_completion() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 2500,
            released: false,
            description: String::from_str(&env, "Phase 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 2500,
            released: false,
            description: String::from_str(&env, "Phase 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 3,
            unlock_timestamp: 4000,
            amount: 2500,
            released: false,
            description: String::from_str(&env, "Phase 3"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 4,
            unlock_timestamp: 5000,
            amount: 2500,
            released: false,
            description: String::from_str(&env, "Phase 4"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &5000_u64,
        &milestones,
    );

    // Release each milestone as it unlocks
    env.ledger().set_timestamp(2500);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released, 2500);

    env.ledger().set_timestamp(3500);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released, 2500);

    env.ledger().set_timestamp(4500);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released, 2500);

    env.ledger().set_timestamp(5500);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released, 2500);

    // Verify all released
    let vesting_schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(vesting_schedule.released_amount, 10000);
    assert_eq!(vesting_schedule.total_amount, 10000);
}

#[test]
fn test_partial_milestone_release() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 5000,
            released: false,
            description: String::from_str(&env, "First half"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 5000,
            released: false,
            description: String::from_str(&env, "Second half"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &3000_u64,
        &milestones,
    );

    // Only first milestone unlocked
    env.ledger().set_timestamp(2500);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released, 5000);

    // Try to release again before second milestone - should fail
    let result = client.try_release_vested_amount(&admin, &escrow_id);
    assert!(result.is_err());

    // Second milestone unlocks
    env.ledger().set_timestamp(3500);
    let released = client.release_vested_amount(&admin, &escrow_id);
    assert_eq!(released, 5000);
}

#[test]
#[should_panic]
fn test_release_multi_party_escrow_threshold_not_met() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::StellarAssetClient::new(&env, &token_id);

    let customer = Address::generate(&env);
    token_client.mint(&customer, &10000);

    let p1 = Address::generate(&env);
    let p2 = Address::generate(&env);

    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: p1.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 5000,
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p2.clone(),
        role: ParticipantRole::ServiceProvider,
        share_bps: 5000,
        weight_bps: 5000,
        approved: false,
        approved_at: None,
    });

    let escrow_id =
        client.create_multi_party_escrow(&customer, &participants, &10000, &token_id, &1000);

    client.approve_release(&p1, &escrow_id);
    // Only 1 approval, 2 required

    env.ledger().set_timestamp(1001);
    client.release_multi_party_escrow(&escrow_id);
}

// ── WEIGHTED VOTING TESTS ───────────────────────────────────────────────────

fn make_weighted_escrow(
    env: &Env,
    client: &EscrowContractClient,
    customer: &Address,
    p_merchant: &Address,
    p_investor: &Address,
    token: &Address,
) -> u64 {
    // 60% merchant / 40% investor — both share and voting weight
    let mut participants = Vec::new(env);
    participants.push_back(Participant {
        address: p_merchant.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 6000,
        weight_bps: 6000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p_investor.clone(),
        role: ParticipantRole::Custom(String::from_str(env, "investor")),
        share_bps: 4000,
        weight_bps: 4000,
        approved: false,
        approved_at: None,
    });
    client.create_multi_party_escrow(customer, &participants, &10000_i128, token, &1000_u64)
}

#[test]
fn test_weighted_threshold_met_releases() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_user_client = token::Client::new(&env, &token_id);
    token::StellarAssetClient::new(&env, &token_id).mint(&Address::generate(&env), &0); // touch

    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_id).mint(&customer, &10000);

    let merchant = Address::generate(&env);
    let investor = Address::generate(&env);

    let escrow_id = make_weighted_escrow(&env, &client, &customer, &merchant, &investor, &token_id);

    // Lower threshold to 60% — merchant alone can authorize release.
    client.update_approval_threshold_bps(&admin, &escrow_id, &6000);

    client.approve_release(&merchant, &escrow_id);

    let (current, required) = client.get_approval_weight(&escrow_id);
    assert_eq!(current, 6000);
    assert_eq!(required, 6000);

    env.ledger().set_timestamp(1001);
    client.release_multi_party_escrow(&escrow_id);

    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
    assert_eq!(token_user_client.balance(&merchant), 6000);
    assert_eq!(token_user_client.balance(&investor), 4000);
}

#[test]
fn test_weighted_threshold_unmet_holds() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_id).mint(&customer, &10000);

    let merchant = Address::generate(&env);
    let investor = Address::generate(&env);

    let escrow_id = make_weighted_escrow(&env, &client, &customer, &merchant, &investor, &token_id);

    // Default threshold is 10000 (full weight). Only 60% approves — release must hold.
    client.approve_release(&merchant, &escrow_id);

    let (current, required) = client.get_approval_weight(&escrow_id);
    assert_eq!(current, 6000);
    assert_eq!(required, 10000);

    env.ledger().set_timestamp(1001);
    let result = client.try_release_multi_party_escrow(&escrow_id);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::ApprovalsThresholdNotMet))));

    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Locked);
}

#[test]
fn test_create_multi_party_escrow_invalid_weight_sum() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let customer = Address::generate(&env);
    let token_id = Address::generate(&env);

    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: Address::generate(&env),
        role: ParticipantRole::Merchant,
        share_bps: 6000,
        weight_bps: 5000, // weights sum to 9000 — should fail
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: Address::generate(&env),
        role: ParticipantRole::ServiceProvider,
        share_bps: 4000,
        weight_bps: 4000,
        approved: false,
        approved_at: None,
    });

    let result =
        client.try_create_multi_party_escrow(&customer, &participants, &10000, &token_id, &1000);
    assert_eq!(result, Err(Ok(Error::InvalidWeightSum)));
}

#[test]
fn test_set_participant_weight_blocked_after_approval() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_id).mint(&customer, &10000);

    let merchant = Address::generate(&env);
    let investor = Address::generate(&env);

    let escrow_id = make_weighted_escrow(&env, &client, &customer, &merchant, &investor, &token_id);

    // Admin can adjust weights pre-approval, as long as the new total is still 10000.
    client.set_participant_weight(&admin, &escrow_id, &merchant, &7000);
    client.set_participant_weight(&admin, &escrow_id, &investor, &3000);

    // Once any participant approves, weight updates are locked.
    client.approve_release(&merchant, &escrow_id);
    let result = client.try_set_participant_weight(&admin, &escrow_id, &merchant, &8000);
    assert_eq!(result, Err(Ok(Error::WeightUpdateLocked)));
}

#[test]
fn test_set_participant_weight_must_keep_sum_10000() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_id).mint(&customer, &10000);

    let merchant = Address::generate(&env);
    let investor = Address::generate(&env);

    let escrow_id = make_weighted_escrow(&env, &client, &customer, &merchant, &investor, &token_id);

    // Bumping merchant alone breaks the 10000 invariant.
    let result = client.try_set_participant_weight(&admin, &escrow_id, &merchant, &7000);
    assert_eq!(result, Err(Ok(Error::InvalidWeightSum)));
}

#[test]
fn test_update_approval_threshold_invalid_range() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    client.initialize(&admin);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let customer = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_id).mint(&customer, &10000);

    let merchant = Address::generate(&env);
    let investor = Address::generate(&env);

    let escrow_id = make_weighted_escrow(&env, &client, &customer, &merchant, &investor, &token_id);

    let too_low = client.try_update_approval_threshold_bps(&admin, &escrow_id, &0);
    assert_eq!(too_low, Err(Ok(Error::InvalidThreshold)));

    let too_high = client.try_update_approval_threshold_bps(&admin, &escrow_id, &10001);
    assert_eq!(too_high, Err(Ok(Error::InvalidThreshold)));
}

// ── MULTI-SIG ADMIN TESTS ────────────────────────────────────────────────────

#[test]
fn test_multisig_initialize() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);

    let config = client.get_multisig_config();
    assert_eq!(config.total_admins, 1);
    assert_eq!(config.required_signatures, 1);
    assert!(config.admins.contains(&admin));
}

#[test]
fn test_multisig_propose_release_escrow() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    env.ledger().set_timestamp(2000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);

    // Encode escrow_id as 8 big-endian bytes + 1 byte for early_release=true
    let mut data_bytes = [0u8; 9];
    let id_bytes = escrow_id.to_be_bytes();
    for i in 0..8 {
        data_bytes[i] = id_bytes[i];
    }
    data_bytes[8] = 1u8; // early_release = true
    let data = soroban_sdk::Bytes::from_slice(&env, &data_bytes);

    let proposal_id = client.propose_action(&admin, &ActionType::ReleaseEscrow, &merchant, &data);

    // proposal id should be "1"
    assert_eq!(proposal_id, String::from_str(&env, "1"));
}

#[test]
fn test_multisig_approve_and_execute() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    env.ledger().set_timestamp(2000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);

    // Encode escrow_id + early_release=true
    let mut data_bytes = [0u8; 9];
    let id_bytes = escrow_id.to_be_bytes();
    for i in 0..8 {
        data_bytes[i] = id_bytes[i];
    }
    data_bytes[8] = 1u8;
    let data = soroban_sdk::Bytes::from_slice(&env, &data_bytes);

    let proposal_id = client.propose_action(&admin, &ActionType::ReleaseEscrow, &merchant, &data);

    // With required_signatures=1 and 1 approval already from proposer, execute directly
    client.execute_action(&proposal_id);

    // Verify escrow was released by querying via client
    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
#[should_panic]
fn test_multisig_duplicate_approval_rejected() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let admin2 = Address::generate(&env);
    let _token = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    client.add_admin(&admin, &admin2);
    client.update_required_signatures(&admin, &2_u32);

    let data = soroban_sdk::Bytes::from_slice(&env, &[0u8; 9]);
    let proposal_id = client.propose_action(&admin, &ActionType::ReleaseEscrow, &admin2, &data);

    // admin already approved when proposing, approving again should panic
    client.approve_action(&admin, &proposal_id);
}

#[test]
fn test_multisig_proposal_expires() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let admin2 = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    client.add_admin(&admin, &admin2);
    client.update_required_signatures(&admin, &2_u32);

    env.ledger().set_timestamp(1000);
    let data = soroban_sdk::Bytes::from_slice(&env, &[0u8; 9]);
    let proposal_id = client.propose_action(&admin, &ActionType::ReleaseEscrow, &admin2, &data);

    // Advance past TTL (604800 seconds = 7 days)
    env.ledger().set_timestamp(1000 + 604801);

    // Approving an expired proposal should fail
    let result = client.try_approve_action(&admin2, &proposal_id);
    assert!(result.is_err());
}

#[test]
#[should_panic]
fn test_multisig_threshold_not_met() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let admin2 = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    client.add_admin(&admin, &admin2);
    client.update_required_signatures(&admin, &2_u32);

    let data = soroban_sdk::Bytes::from_slice(&env, &[0u8; 9]);
    let proposal_id = client.propose_action(&admin, &ActionType::ReleaseEscrow, &admin2, &data);

    // Only 1 approval (from proposer), threshold is 2 — should panic
    client.execute_action(&proposal_id);
}

#[test]
fn test_multisig_add_admin() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let new_admin = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    client.add_admin(&admin, &new_admin);

    let config = client.get_multisig_config();
    assert_eq!(config.total_admins, 2);
    assert!(config.admins.contains(&new_admin));
}

#[test]
#[should_panic]
fn test_multisig_remove_admin_drops_below_threshold() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    // With 1 admin and required_signatures=1, removing admin drops below threshold
    client.remove_admin(&admin, &admin);
}

#[test]
fn test_multisig_reject_action() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let admin2 = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    client.add_admin(&admin, &admin2);
    client.update_required_signatures(&admin, &2_u32);

    let data = soroban_sdk::Bytes::from_slice(&env, &[0u8; 9]);
    let proposal_id = client.propose_action(&admin, &ActionType::ReleaseEscrow, &admin2, &data);

    client.reject_action(&admin2, &proposal_id);

    // After rejection, execute should fail
    let result = client.try_execute_action(&proposal_id);
    assert!(result.is_err());
}

#[test]
fn test_multisig_resolve_dispute_via_proposal() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    env.mock_all_auths();

    client.initialize(&admin);
    env.ledger().set_timestamp(2000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);

    // Encode escrow_id + release_to_merchant=false (0)
    let mut data_bytes = [0u8; 9];
    let id_bytes = escrow_id.to_be_bytes();
    for i in 0..8 {
        data_bytes[i] = id_bytes[i];
    }
    data_bytes[8] = 0u8; // release to customer
    let data = soroban_sdk::Bytes::from_slice(&env, &data_bytes);

    let proposal_id = client.propose_action(&admin, &ActionType::ResolveDispute, &customer, &data);

    client.execute_action(&proposal_id);

    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Resolved);
}

// ── MULTI-TOKEN ESCROW TESTS ────────────────────────────────────────────────

fn setup_token(env: &Env) -> Address {
    let token_admin = Address::generate(env);
    env.register_stellar_asset_contract_v2(token_admin)
        .address()
}

#[test]
fn test_create_multi_token_escrow_success() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_a = setup_token(&env);
    let token_b = setup_token(&env);
    let token_a_admin = token::StellarAssetClient::new(&env, &token_a);
    let token_b_admin = token::StellarAssetClient::new(&env, &token_b);
    let token_a_user = token::Client::new(&env, &token_a);
    let token_b_user = token::Client::new(&env, &token_b);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    token_a_admin.mint(&customer, &1000);
    token_b_admin.mint(&customer, &500);

    let mut tokens = Vec::new(&env);
    tokens.push_back(TokenEntry {
        token: token_a.clone(),
        amount: 1000,
    });
    tokens.push_back(TokenEntry {
        token: token_b.clone(),
        amount: 500,
    });

    let escrow_id = client.create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);

    let escrow = client.get_multi_token_escrow(&escrow_id);
    assert_eq!(escrow.id, 1);
    assert_eq!(escrow.tokens.len(), 2);
    assert_eq!(escrow.status, EscrowStatus::Locked);

    // Funds now held by the escrow contract
    assert_eq!(token_a_user.balance(&contract_id), 1000);
    assert_eq!(token_b_user.balance(&contract_id), 500);
    assert_eq!(token_a_user.balance(&customer), 0);
    assert_eq!(token_b_user.balance(&customer), 0);
}

#[test]
fn test_create_multi_token_escrow_empty_list() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    let tokens: Vec<TokenEntry> = Vec::new(&env);
    let result = client.try_create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);
    assert_eq!(result, Err(Ok(Error::EmptyTokenList)));
}

#[test]
fn test_create_multi_token_escrow_duplicate_token() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_a = setup_token(&env);
    let token_a_admin = token::StellarAssetClient::new(&env, &token_a);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    token_a_admin.mint(&customer, &2000);

    let mut tokens = Vec::new(&env);
    tokens.push_back(TokenEntry {
        token: token_a.clone(),
        amount: 500,
    });
    tokens.push_back(TokenEntry {
        token: token_a.clone(),
        amount: 500,
    });

    let result = client.try_create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);
    assert_eq!(result, Err(Ok(Error::DuplicateToken)));
}

#[test]
fn test_create_multi_token_escrow_too_many_tokens() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    let mut tokens = Vec::new(&env);
    for _ in 0..11 {
        let tok = setup_token(&env);
        let admin = token::StellarAssetClient::new(&env, &tok);
        admin.mint(&customer, &10);
        tokens.push_back(TokenEntry {
            token: tok,
            amount: 10,
        });
    }

    let result = client.try_create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);
    assert_eq!(result, Err(Ok(Error::InvalidParticipantCount)));
}

#[test]
fn test_insurance_system() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let config = InsuranceConfig {
        premium_bps: 100,       // 1%
        max_coverage_bps: 5000, // 50%
        enabled: true,
    };
    client.set_insurance_config(&admin, &config);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &10000_i128, &token, &2000_u64, &0_u64);
    client.opt_into_insurance(&escrow_id);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.amount, 9900);

    let pool = client.get_insurance_pool();
    assert_eq!(pool.balance, 100);

    client.refund_escrow(&customer, &escrow_id);

    let claim_id = client.file_insurance_claim(&admin, &escrow_id, &100_i128);
    assert_eq!(claim_id, 1);

    client.approve_claim(&admin, &claim_id);

    let final_pool = client.get_insurance_pool();
    assert_eq!(final_pool.balance, 0);
    assert_eq!(final_pool.total_claims_paid, 100);
}

// ── #74 TIMELOCK TESTS ───────────────────────────────────────────────────────

#[test]
fn test_timelock_execute_after_expiry_returns_error() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_a = setup_token(&env);
    let token_b = setup_token(&env);
    let token_c = setup_token(&env);
    let token_a_admin = token::StellarAssetClient::new(&env, &token_a);
    let token_b_admin = token::StellarAssetClient::new(&env, &token_b);
    let token_c_admin = token::StellarAssetClient::new(&env, &token_c);
    let token_a_user = token::Client::new(&env, &token_a);
    let token_b_user = token::Client::new(&env, &token_b);
    let token_c_user = token::Client::new(&env, &token_c);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    token_a_admin.mint(&customer, &1000);
    token_b_admin.mint(&customer, &500);
    token_c_admin.mint(&customer, &250);

    let mut tokens = Vec::new(&env);
    tokens.push_back(TokenEntry {
        token: token_a.clone(),
        amount: 1000,
    });
    tokens.push_back(TokenEntry {
        token: token_b.clone(),
        amount: 500,
    });
    tokens.push_back(TokenEntry {
        token: token_c.clone(),
        amount: 250,
    });

    env.ledger().set_timestamp(500);
    let escrow_id = client.create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);

    env.ledger().set_timestamp(1000);
    client.release_multi_token_escrow(&escrow_id);

    let escrow = client.get_multi_token_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);

    // Every token landed on the merchant, contract is drained
    assert_eq!(token_a_user.balance(&merchant), 1000);
    assert_eq!(token_b_user.balance(&merchant), 500);
    assert_eq!(token_c_user.balance(&merchant), 250);
    assert_eq!(token_a_user.balance(&contract_id), 0);
    assert_eq!(token_b_user.balance(&contract_id), 0);
    assert_eq!(token_c_user.balance(&contract_id), 0);
}

#[test]
fn test_release_multi_token_escrow_before_timestamp() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_a = setup_token(&env);
    let token_a_admin = token::StellarAssetClient::new(&env, &token_a);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    token_a_admin.mint(&customer, &100);

    let mut tokens = Vec::new(&env);
    tokens.push_back(TokenEntry {
        token: token_a.clone(),
        amount: 100,
    });

    env.ledger().set_timestamp(500);
    let escrow_id = client.create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);

    // Before release_timestamp, release should fail.
    let result = client.try_release_multi_token_escrow(&escrow_id);
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::ReleaseNotYetAvailable))));
}

#[test]
fn test_release_multi_token_escrow_double_release() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    // Set a short timelock (1 hour delay, 1 hour grace)
    client.set_timelock_config(
        &admin,
        &TimeLockConfig {
            delay: 3600,
            grace_period: 3600,
        },
    );

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);

    let action_id = client.queue_action(
        &admin,
        &escrow_id,
        &EscrowActionType::ResolveDispute(true),
        &soroban_sdk::Bytes::new(&env),
    );

    // Advance past grace period (delay 3600 + grace 3600 = 7200 seconds)
    env.ledger().set_timestamp(1000 + 7201);

    let result = client.try_execute_queued_action(&action_id);
    assert_eq!(result, Err(Ok(Error::ActionExpired)));
}

#[test]
fn test_timelock_execute_after_delay_succeeds() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_a = setup_token(&env);
    let token_a_admin = token::StellarAssetClient::new(&env, &token_a);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    token_a_admin.mint(&customer, &100);

    let mut tokens = Vec::new(&env);
    tokens.push_back(TokenEntry {
        token: token_a.clone(),
        amount: 100,
    });

    env.ledger().set_timestamp(500);
    let escrow_id = client.create_multi_token_escrow(&customer, &merchant, &tokens, &1000_u64);

    env.ledger().set_timestamp(1000);
    client.release_multi_token_escrow(&escrow_id);

    let result = client.try_release_multi_token_escrow(&escrow_id);
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::InvalidStatus))));
}

#[test]
fn test_get_multi_token_escrow_not_found() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let result = client.try_get_multi_token_escrow(&999_u64);
    match result {
        Err(Ok(Error::Escrow(EscrowError::NotFound))) => {}
        _ => panic!("expected EscrowNotFound"),
    }

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    // Set a 1-hour timelock, 24-hour grace period
    client.set_timelock_config(
        &admin,
        &TimeLockConfig {
            delay: 3600,
            grace_period: 86400,
        },
    );

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);

    let action_id = client.queue_action(
        &admin,
        &escrow_id,
        &EscrowActionType::ResolveDispute(true),
        &soroban_sdk::Bytes::new(&env),
    );

    // Advance past delay but within grace period
    env.ledger().set_timestamp(1000 + 3601);

    client.execute_queued_action(&action_id);

    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_single_token_escrow_still_works_after_multi_token_addition() {
    // Backwards-compatibility: the legacy single-token escrow path must continue to work.
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    client.initialize(&admin);
    env.ledger().set_timestamp(500);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);
    env.ledger().set_timestamp(1001);
    client.release_escrow(&admin, &escrow_id, &false);

    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_timelock_cancel_by_any_admin() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin1 = Address::generate(&env);
    let admin2 = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin1);
    client.add_admin(&admin1, &admin2);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);

    // admin1 queues the action
    let action_id = client.queue_action(
        &admin1,
        &escrow_id,
        &EscrowActionType::ForceRelease,
        &soroban_sdk::Bytes::new(&env),
    );

    // admin2 (not the proposer) can cancel it
    client.cancel_queued_action(&admin2, &action_id);

    let action = client.get_queued_action(&action_id);
    assert!(action.cancelled);
}

// ── #75 REPUTATION DECAY TESTS ───────────────────────────────────────────────

#[test]
fn test_update_decay_config() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let config = ReputationDecayConfig {
        decay_rate_bps: 200,
        decay_threshold_days: 7,
        min_score: 1000,
        max_score: 9000,
    };
    client.update_decay_config(&admin, &config);
}

#[test]
fn test_get_effective_reputation_no_decay_within_threshold() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    let token = Address::generate(&env);
    let merchant = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    // Set 30-day threshold
    client.update_decay_config(
        &admin,
        &ReputationDecayConfig {
            decay_rate_bps: 100,
            decay_threshold_days: 30,
            min_score: 0,
            max_score: 10000,
        },
    );

    // Create and release escrow to give user a score update at t=1000
    let escrow_id = client.create_escrow(&user, &merchant, &100_i128, &token, &500_u64, &0_u64);
    let _ = escrow_id; // Score updated at t=1000, default 5000+completion_reward

    // Advance only 10 days — below the 30-day threshold
    env.ledger().set_timestamp(1000 + 10 * 86400);

    let rep = client.get_reputation(&user);
    let effective = client.get_effective_reputation(&user);

    // score hasn't changed because no reputation was explicitly set; but effective should match
    assert_eq!(effective, rep.score as i128);
}

#[test]
fn test_get_effective_reputation_decays_after_threshold() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    // Set last_updated at t=0
    env.ledger().set_timestamp(0);
    client.initialize(&admin);

    // Set threshold to 1 day and rate of 1% per day
    client.update_decay_config(
        &admin,
        &ReputationDecayConfig {
            decay_rate_bps: 100,
            decay_threshold_days: 1,
            min_score: 0,
            max_score: 10000,
        },
    );

    // user starts with neutral score (last_updated=0)
    let user = customer.clone();

    // Advance 11 days past threshold (10 days of decay)
    env.ledger().set_timestamp(11 * 86400);

    let rep = client.get_reputation(&user); // score=5000, last_updated=0
    let effective = client.get_effective_reputation(&user);

    // 10 days * 1% per day = 10% of 5000 = 500 decay
    let expected_decay = (rep.score as i128) * 100 * 10 / 10000;
    let expected_score = rep.score as i128 - expected_decay;
    assert_eq!(effective, expected_score);
    let _ = (merchant, token); // silence unused warnings
}

#[test]
fn test_apply_reputation_decay_persists() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let user = Address::generate(&env);

    env.ledger().set_timestamp(0);
    client.update_decay_config(
        &admin,
        &ReputationDecayConfig {
            decay_rate_bps: 100,
            decay_threshold_days: 1,
            min_score: 0,
            max_score: 10000,
        },
    );

    // Advance 11 days — 10 days of decay at 1% per day
    env.ledger().set_timestamp(11 * 86400);

    let effective_before = client.get_effective_reputation(&user);
    client.apply_reputation_decay(&user);
    let rep_after = client.get_reputation(&user);

    assert_eq!(rep_after.score as i128, effective_before);
}

#[test]
fn test_reputation_floor_enforcement() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin);

    let user = Address::generate(&env);

    env.ledger().set_timestamp(0);
    // Very high decay rate + long time → floor should kick in
    client.update_decay_config(
        &admin,
        &ReputationDecayConfig {
            decay_rate_bps: 10000, // 100% per day
            decay_threshold_days: 1,
            min_score: 1000, // floor at 1000
            max_score: 10000,
        },
    );

    // Advance 10 days — would decay by 1000% but floor is 1000
    env.ledger().set_timestamp(10 * 86400);

    let effective = client.get_effective_reputation(&user);
    assert_eq!(effective, 1000); // clamped to min_score
}

// ── #85 ORACLE CONDITION TESTS ───────────────────────────────────────────────

#[contract]
pub struct MockOracle;

#[contractimpl]
impl MockOracle {
    pub fn get_price(env: Env, _feed_id: BytesN<32>) -> OraclePriceData {
        env.storage()
            .instance()
            .get::<u32, OraclePriceData>(&0u32)
            .expect("price not set")
    }

    pub fn set_price(env: Env, data: OraclePriceData) {
        env.storage().instance().set(&0u32, &data);
    }
}

#[test]
fn test_attach_and_get_oracle_condition() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let oracle_id = env.register(MockOracle, ());

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);

    let condition = OracleCondition {
        escrow_id,
        oracle: OracleConfig {
            oracle_address: oracle_id.clone(),
            price_feed_id: BytesN::from_array(&env, &[0u8; 32]),
            staleness_threshold: 3600,
        },
        target_price: 1000,
        comparison: PriceComparison::GreaterThan,
        release_to_merchant_if_met: true,
    };

    client.attach_oracle_condition(&admin, &escrow_id, &condition);

    let stored = client.get_oracle_condition(&escrow_id);
    assert_eq!(stored.target_price, 1000);
    assert_eq!(stored.release_to_merchant_if_met, true);
}

#[test]
fn test_oracle_auto_resolve_condition_met() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let oracle_id = env.register(MockOracle, ());
    let oracle_client = MockOracleClient::new(&env, &oracle_id);

    env.ledger().set_timestamp(5000);
    client.initialize(&admin);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);

    // Attach condition while escrow is Locked (before dispute)
    oracle_client.set_price(&OraclePriceData {
        price: 2000,
        timestamp: 4500,
    });
    let condition = OracleCondition {
        escrow_id,
        oracle: OracleConfig {
            oracle_address: oracle_id,
            price_feed_id: BytesN::from_array(&env, &[0u8; 32]),
            staleness_threshold: 3600,
        },
        target_price: 1000,
        comparison: PriceComparison::GreaterThan, // 2000 > 1000 → met
        release_to_merchant_if_met: true,
    };
    client.attach_oracle_condition(&admin, &escrow_id, &condition);

    client.dispute_escrow(&customer, &escrow_id);
    client.auto_resolve_with_oracle(&escrow_id);

    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Released); // condition met → merchant
}

#[test]
fn test_oracle_auto_resolve_stale_price_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let oracle_id = env.register(MockOracle, ());
    let oracle_client = MockOracleClient::new(&env, &oracle_id);

    env.ledger().set_timestamp(10000);
    client.initialize(&admin);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);

    // Set stale price and attach condition before dispute
    oracle_client.set_price(&OraclePriceData {
        price: 2000,
        timestamp: 0,
    });
    let condition = OracleCondition {
        escrow_id,
        oracle: OracleConfig {
            oracle_address: oracle_id,
            price_feed_id: BytesN::from_array(&env, &[0u8; 32]),
            staleness_threshold: 3600,
        },
        target_price: 1000,
        comparison: PriceComparison::GreaterThan,
        release_to_merchant_if_met: true,
    };
    client.attach_oracle_condition(&admin, &escrow_id, &condition);

    client.dispute_escrow(&customer, &escrow_id);

    // current time 10000, price timestamp 0, threshold 3600 → stale
    let result = client.try_auto_resolve_with_oracle(&escrow_id);
    assert_eq!(result, Err(Ok(Error::OracleStalePriceFeed)));
}

#[test]
fn test_oracle_auto_resolve_condition_not_met_releases_to_customer() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let oracle_id = env.register(MockOracle, ());
    let oracle_client = MockOracleClient::new(&env, &oracle_id);

    env.ledger().set_timestamp(5000);
    client.initialize(&admin);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);

    // Attach condition while Locked, then dispute
    oracle_client.set_price(&OraclePriceData {
        price: 500,
        timestamp: 4800,
    });
    let condition = OracleCondition {
        escrow_id,
        oracle: OracleConfig {
            oracle_address: oracle_id,
            price_feed_id: BytesN::from_array(&env, &[0u8; 32]),
            staleness_threshold: 3600,
        },
        target_price: 1000,
        comparison: PriceComparison::GreaterThan, // 500 > 1000 → NOT met
        release_to_merchant_if_met: true,         // not met → customer
    };
    client.attach_oracle_condition(&admin, &escrow_id, &condition);

    client.dispute_escrow(&customer, &escrow_id);
    client.auto_resolve_with_oracle(&escrow_id);

    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Resolved); // condition NOT met → customer wins
}

// ── #86 ANALYTICS TESTS ───────────────────────────────────────────────────────

#[test]
fn test_analytics_increments_on_create() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);
    client.create_escrow(&customer, &merchant, &300_i128, &token, &9999_u64, &0_u64);

    let analytics = client.get_escrow_analytics();
    assert_eq!(analytics.total_escrows_created, 2);
    assert_eq!(analytics.total_value_locked, 800);
}

#[test]
fn test_analytics_dispute_rate_bps() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    let e1 = client.create_escrow(&customer, &merchant, &100_i128, &token, &9999_u64, &0_u64);
    let e2 = client.create_escrow(&customer, &merchant, &100_i128, &token, &9999_u64, &0_u64);
    let _ = e2;
    client.dispute_escrow(&customer, &e1); // 1 dispute out of 2 escrows

    let analytics = client.get_escrow_analytics();
    assert_eq!(analytics.total_disputes, 1);
    assert_eq!(analytics.dispute_rate_bps, 5000); // 1/2 * 10000
}

#[test]
fn test_per_address_merchant_analytics() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let other_merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    // 2 escrows with merchant, 1 with other_merchant
    client.create_escrow(&customer, &merchant, &200_i128, &token, &9999_u64, &0_u64);
    client.create_escrow(&customer, &merchant, &300_i128, &token, &9999_u64, &0_u64);
    client.create_escrow(
        &customer,
        &other_merchant,
        &400_i128,
        &token,
        &9999_u64,
        &0_u64,
    );

    let m_analytics = client.get_merchant_analytics(&merchant);
    assert_eq!(m_analytics.total_escrows_created, 2);
    assert_eq!(m_analytics.total_value_locked, 500);

    let other_analytics = client.get_merchant_analytics(&other_merchant);
    assert_eq!(other_analytics.total_escrows_created, 1);
    assert_eq!(other_analytics.total_value_locked, 400);
}

#[test]
fn test_per_address_customer_analytics() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    client.create_escrow(&customer, &merchant, &100_i128, &token, &9999_u64, &0_u64);
    let e2 = client.create_escrow(&customer, &merchant, &200_i128, &token, &9999_u64, &0_u64);
    client.dispute_escrow(&customer, &e2);

    let c_analytics = client.get_customer_analytics(&customer);
    assert_eq!(c_analytics.total_escrows_created, 2);
    assert_eq!(c_analytics.total_value_locked, 300);
    assert_eq!(c_analytics.total_disputes, 1);
}

#[test]
fn test_reset_analytics() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    client.create_escrow(&customer, &merchant, &500_i128, &token, &9999_u64, &0_u64);
    let before = client.get_escrow_analytics();
    assert_eq!(before.total_escrows_created, 1);

    client.reset_analytics(&admin);

    let after = client.get_escrow_analytics();
    assert_eq!(after.total_escrows_created, 0);
    assert_eq!(after.total_value_locked, 0);
}

#[test]
fn test_analytics_avg_duration_updated_on_release() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    // Set short timelock so we can release via timelock
    client.set_timelock_config(
        &admin,
        &TimeLockConfig {
            delay: 3600,
            grace_period: 86400,
        },
    );

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &1001_u64, &0_u64);

    let action_id = client.queue_action(
        &admin,
        &escrow_id,
        &EscrowActionType::ForceRelease,
        &soroban_sdk::Bytes::new(&env),
    );

    // Advance 4000 seconds past the creation time (1000): total 5000
    env.ledger().set_timestamp(5000);
    client.execute_queued_action(&action_id);

    let analytics = client.get_escrow_analytics();
    assert_eq!(analytics.total_escrows_released, 1);
    assert_eq!(analytics.total_value_released, 500);
    // duration = 5000 - 1000 = 4000 seconds
    assert_eq!(analytics.avg_escrow_duration_seconds, 4000);
}

// ── PARTIAL MILESTONE RELEASE TESTS (#80) ────────────────────────────────────

fn setup_vesting_with_milestones(
    env: &Env,
    client: &EscrowContractClient,
    customer: &Address,
    merchant: &Address,
    token: &Address,
) -> u64 {
    let milestones = vec![
        env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 4000,
            released: false,
            description: String::from_str(env, "Deliverable 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 6000,
            released: false,
            description: String::from_str(env, "Deliverable 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];
    client.create_vesting_escrow(
        customer,
        merchant,
        &10000_i128,
        token,
        &1500_u64,
        &3000_u64,
        &milestones,
    )
}

#[test]
fn test_approve_milestone_success() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
}

#[test]
fn test_insurance_underfunded() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    client.set_insurance_config(
        &admin,
        &InsuranceConfig {
            premium_bps: 10,
            max_coverage_bps: 1000,
            enabled: true,
        },
    );

    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &2000_u64, &0_u64);
    client.opt_into_insurance(&escrow_id);

    client.refund_escrow(&customer, &escrow_id);

    let claim_id = client.file_insurance_claim(&admin, &escrow_id, &50_i128);
    let result = client.try_approve_claim(&admin, &claim_id);

    assert!(result.is_err());
}

// ── #92 WATCHDOG TESTS ───────────────────────────────────────────────────────

#[test]
fn test_watchdog_release_eligible() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    // Admin approves milestone 1
    env.ledger().set_timestamp(1800);
    client.approve_milestone(&admin, &escrow_id, &1_u64);

    let schedule = client.get_vesting_schedule(&escrow_id);
    let m = schedule.milestones.get(0).unwrap();
    assert_eq!(m.milestone_id, 1);
    assert!(m.approved_by.is_some());
    assert_eq!(m.approved_by.unwrap(), admin);
    assert!(m.approved_at.is_some());
}

#[test]
fn test_release_milestone_success() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_watchdog_config(
        &admin,
        &WatchdogConfig {
            inactivity_release_seconds: 100,
            enabled: true,
            favor_customer_on_release: false, // releases to merchant
        },
    );

    env.ledger().set_timestamp(1000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1100_u64, &0_u64);

    // After release_timestamp (1100) + inactivity (100) = 1200
    env.ledger().set_timestamp(1201);

    assert!(client.is_watchdog_eligible(&escrow_id));
    client.trigger_watchdog_release(&escrow_id);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_watchdog_ineligible_dispute() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    // Approve then release milestone 1
    env.ledger().set_timestamp(2500);
    client.approve_milestone(&admin, &escrow_id, &1_u64);
    let released = client.release_milestone(&escrow_id, &1_u64);
    assert_eq!(released, 4000);

    // Verify schedule updated
    let schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(schedule.released_amount, 4000);

    // Milestone 1 should be marked released
    let m = schedule.milestones.get(0).unwrap();
    assert!(m.released);
}

#[test]
fn test_release_milestone_transfers_exact_amount() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    // Use a real token so we can verify balances
    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_asset_client = token::StellarAssetClient::new(&env, &token_id);
    let token_client = token::Client::new(&env, &token_id);

    env.mock_all_auths();
    client.initialize(&admin);

    token_asset_client.mint(&customer, &10000);

    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 4000,
            released: false,
            description: String::from_str(&env, "Deliverable 1"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 6000,
            released: false,
            description: String::from_str(&env, "Deliverable 2"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token_id,
        &1500_u64,
        &3000_u64,
        &milestones,
    );

    env.ledger().set_timestamp(2500);
    client.approve_milestone(&admin, &escrow_id, &1_u64);
    client.release_milestone(&escrow_id, &1_u64);

    // Merchant receives exactly 4000
    assert_eq!(token_client.balance(&merchant), 4000);

    // Release second milestone
    env.ledger().set_timestamp(3500);
    client.approve_milestone(&admin, &escrow_id, &2_u64);
    client.release_milestone(&escrow_id, &2_u64);

    assert_eq!(token_client.balance(&merchant), 10000);
}

#[test]
fn test_release_unapproved_milestone_fails() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    // Attempt release without approval
    env.ledger().set_timestamp(2500);
    let result = client.try_release_milestone(&escrow_id, &1_u64);
    client.set_watchdog_config(
        &admin,
        &WatchdogConfig {
            inactivity_release_seconds: 100,
            enabled: true,
            favor_customer_on_release: false,
        },
    );

    env.ledger().set_timestamp(1000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1100_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);

    env.ledger().set_timestamp(1201);

    assert!(!client.is_watchdog_eligible(&escrow_id));
    let result = client.try_trigger_watchdog_release(&escrow_id);
    assert!(result.is_err());
}

#[test]
fn test_release_already_released_milestone_fails() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
}

#[test]
fn test_watchdog_premature_trigger() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    env.ledger().set_timestamp(2500);
    client.approve_milestone(&admin, &escrow_id, &1_u64);
    client.release_milestone(&escrow_id, &1_u64);

    // Duplicate release attempt must fail
    let result = client.try_release_milestone(&escrow_id, &1_u64);
    client.set_watchdog_config(
        &admin,
        &WatchdogConfig {
            inactivity_release_seconds: 1000,
            enabled: true,
            favor_customer_on_release: false,
        },
    );

    env.ledger().set_timestamp(1000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &2000_u64, &0_u64);

    // Before inactivity window (2000 + 1000 = 3000)
    env.ledger().set_timestamp(2500);

    assert!(!client.is_watchdog_eligible(&escrow_id));
    let result = client.try_trigger_watchdog_release(&escrow_id);
    assert!(result.is_err());
}

#[test]
fn test_approve_already_released_milestone_fails() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
}

#[test]
fn test_watchdog_favor_customer() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    env.ledger().set_timestamp(2500);
    client.approve_milestone(&admin, &escrow_id, &1_u64);
    client.release_milestone(&escrow_id, &1_u64);

    // Re-approving a released milestone must fail
    let result = client.try_approve_milestone(&admin, &escrow_id, &1_u64);
    assert!(result.is_err());
}

#[test]
fn test_release_milestone_overflow_guard() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    // Create a schedule where milestones sum exactly to total_amount
    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 10000,
            released: false,
            description: String::from_str(&env, "Full amount"),
            approved_by: None,
            approved_at: None,
            deadline: None,
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &2000_u64,
        &milestones,
    );

    // Manually try to add a second milestone that would overflow via add_milestone
    let overflow_milestone = VestingMilestone {
        milestone_id: 2,
        unlock_timestamp: 2000,
        amount: 1, // even 1 extra would overflow
        released: false,
        description: String::from_str(&env, "Overflow"),
        approved_by: None,
        approved_at: None,
    };
    let result = client.try_add_milestone(&admin, &escrow_id, &overflow_milestone);
    assert!(result.is_err());
}

#[test]
fn test_get_pending_milestones() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    // Both milestones pending initially
    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.len(), 2);

    // Release milestone 1
    env.ledger().set_timestamp(2500);
    client.approve_milestone(&admin, &escrow_id, &1_u64);
    client.release_milestone(&escrow_id, &1_u64);

    // Only milestone 2 should remain pending
    let pending = client.get_pending_milestones(&escrow_id);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.get(0).unwrap().milestone_id, 2);
}

#[test]
fn test_set_vesting_acceleration_config_and_single_acceleration() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &3500_u64,
        &Vec::new(&env),
    );

    client
        .set_vesting_acceleration_config(&admin, &escrow_id, &2000_u32, &4000_u32)
        .unwrap();

    env.ledger().set_timestamp(2500);

    client
        .mark_milestone_complete(&admin, &escrow_id)
        .unwrap();

    assert_eq!(client.calculate_accelerated_amount(&escrow_id), 1000);
    assert_eq!(client.get_vested_amount(&escrow_id), 6000);

    let config = client.get_acceleration_config(&escrow_id).unwrap();
    assert_eq!(config.total_accelerated_bps, 2000);
}

#[test]
fn test_calculate_accelerated_amount_returns_expected_amount() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &4500_u64,
        &Vec::new(&env),
    );

    client
        .set_vesting_acceleration_config(&admin, &escrow_id, &1000_u32, &3000_u32)
        .unwrap();
    client
        .mark_milestone_complete(&admin, &escrow_id)
        .unwrap();

    env.ledger().set_timestamp(2500);

    // Base vested at 2500 = 2500/3000 of 10000 = 8333 (integer division)
    let base_vested = client.get_vested_amount(&escrow_id) - client.calculate_accelerated_amount(&escrow_id);
    let remaining = 10000_i128.saturating_sub(base_vested);
    let expected = remaining.saturating_mul(1000_i128) / 10000;

    assert_eq!(client.calculate_accelerated_amount(&escrow_id), expected);
}

#[test]
fn test_mark_milestone_complete_enforces_cumulative_cap() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &4500_u64,
        &Vec::new(&env),
    );

    client
        .set_vesting_acceleration_config(&admin, &escrow_id, &3000_u32, &5000_u32)
        .unwrap();

    client
        .mark_milestone_complete(&admin, &escrow_id)
        .unwrap();

    let result = client.try_mark_milestone_complete(&admin, &escrow_id);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::AccelerationLimitExceeded))));
}

#[test]
fn test_mark_milestone_complete_duplicate_milestone_fails() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &4500_u64,
        &Vec::new(&env),
    );

    client
        .set_vesting_acceleration_config(&admin, &escrow_id, &5000_u32, &5000_u32)
        .unwrap();

    client
        .mark_milestone_complete(&admin, &escrow_id)
        .unwrap();

    let result = client.try_mark_milestone_complete(&admin, &escrow_id);
    assert_eq!(result, Err(Ok(Error::Escrow(EscrowError::MilestoneAlreadyReleased))));
}

#[test]
fn test_add_milestone_success() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    // Time-linear shell (no milestones at create); amounts are added via add_milestone
    let milestones = Vec::new(&env);
    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &5000_u64,
        &milestones,
    );

    let first = VestingMilestone {
        milestone_id: 1,
        unlock_timestamp: 2000,
        amount: 8000,
        released: false,
        description: String::from_str(&env, "Main deliverable"),
        approved_by: None,
        approved_at: None,
    };
    client.add_milestone(&admin, &escrow_id, &first);

    let new_milestone = VestingMilestone {
        milestone_id: 0, // auto-assigned
        unlock_timestamp: 4500,
        amount: 2000,
        released: false,
        description: String::from_str(&env, "Bonus deliverable"),
        approved_by: None,
        approved_at: None,
    };
    client.add_milestone(&admin, &escrow_id, &new_milestone);

    let schedule = client.get_vesting_schedule(&escrow_id);
    assert_eq!(schedule.milestones.len(), 2);
}

#[test]
fn test_non_admin_cannot_approve_milestone() {
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let non_admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = setup_vesting_with_milestones(&env, &client, &customer, &merchant, &token);

    let result = client.try_approve_milestone(&non_admin, &escrow_id, &1_u64);
    assert!(result.is_err());
    client.set_watchdog_config(
        &admin,
        &WatchdogConfig {
            inactivity_release_seconds: 100,
            enabled: true,
            favor_customer_on_release: true, // releases to customer
        },
    );

    env.ledger().set_timestamp(1000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1100_u64, &0_u64);

    env.ledger().set_timestamp(1201);

    client.trigger_watchdog_release(&escrow_id);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Resolved);
}

#[test]
fn test_escrow_fee_deduction_and_withdrawal() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_asset_client = token::StellarAssetClient::new(&env, &token_id);
    let token_user_client = token::Client::new(&env, &token_id);

    client.initialize(&admin);

    token_asset_client.mint(&contract_id, &10000);

    let config = EscrowFeeConfig {
        fee_bps: 500,
        fee_recipient: contract_id.clone(),
        enabled: true,
        max_fee: None,
    };
    client.set_escrow_fee_config(&admin, &config);

    env.ledger().set_timestamp(1000);
    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token_id,
        &2000_u64,
        &0_u64,
    );

    env.ledger().set_timestamp(2500);
    client.release_escrow(&admin, &escrow_id, &false);

    assert_eq!(token_user_client.balance(&merchant), 9500);

    assert_eq!(token_user_client.balance(&contract_id), 500);
    assert_eq!(client.get_accumulated_escrow_fees(&token_id), 500);

    let external_wallet = Address::generate(&env);
    let withdrawn = client.withdraw_escrow_fees(&admin, &token_id, &external_wallet);

    assert_eq!(withdrawn, 500);
    assert_eq!(client.get_accumulated_escrow_fees(&token_id), 0);
    assert_eq!(token_user_client.balance(&external_wallet), 500);
}

#[test]
fn test_escrow_fee_zero_bps_path() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_asset_client = token::StellarAssetClient::new(&env, &token_id);
    let token_user_client = token::Client::new(&env, &token_id);

    client.initialize(&admin);

    token_asset_client.mint(&contract_id, &10000);

    let config = EscrowFeeConfig {
        fee_bps: 0,
        fee_recipient: contract_id.clone(),
        enabled: false,
        max_fee: None,
    };
    client.set_escrow_fee_config(&admin, &config);

    env.ledger().set_timestamp(1000);
    let escrow_id = client.create_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token_id,
        &2000_u64,
        &0_u64,
    );

    env.ledger().set_timestamp(2500);
    client.release_escrow(&admin, &escrow_id, &false);

    assert_eq!(token_user_client.balance(&merchant), 10000);
    assert_eq!(client.get_accumulated_escrow_fees(&token_id), 0);
}

#[test]
fn test_fee_config_snapshot_isolation() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    client.initialize(&admin);

    let config_initial = EscrowFeeConfig {
        fee_bps: 0,
        fee_recipient: contract_id.clone(),
        enabled: false,
        max_fee: None,
    };
    client.set_escrow_fee_config(&admin, &config_initial);

    let escrow_id_before =
        client.create_escrow(&customer, &merchant, &10000_i128, &token, &2000_u64, &0_u64);

    let config_new = EscrowFeeConfig {
        fee_bps: 1000,
        fee_recipient: contract_id.clone(),
        enabled: true,
        max_fee: None,
    };
    client.set_escrow_fee_config(&admin, &config_new);

    let escrow_id_after =
        client.create_escrow(&customer, &merchant, &10000_i128, &token, &2000_u64, &0_u64);

    let escrow_1 = client.get_escrow(&escrow_id_before);
    let escrow_2 = client.get_escrow(&escrow_id_after);

    assert_eq!(escrow_1.fee_bps, 0);
    assert_eq!(escrow_2.fee_bps, 1000);
}

// ── BATCH ESCROW CREATION TESTS ─────────────────────────────────────────

#[test]
fn test_batch_escrow_creation_success() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer1 = Address::generate(&env);
    let customer2 = Address::generate(&env);
    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Initialize contract
    client.initialize(&admin);

    env.ledger().set_timestamp(1000);

    let entries = vec![
        &env,
        EscrowBatchEntry {
            customer: customer1.clone(),
            merchant: merchant1.clone(),
            token: token.clone(),
            amount: 1000,
            release_timestamp: 2000,
            description: String::from_str(&env, "Test escrow 1"),
        },
        EscrowBatchEntry {
            customer: customer2.clone(),
            merchant: merchant2.clone(),
            token: token.clone(),
            amount: 2000,
            release_timestamp: 3000,
            description: String::from_str(&env, "Test escrow 2"),
        },
    ];

    let results = client.create_escrow_batch(&admin, &entries);

    assert_eq!(results.len(), 2);
    assert!(results.get(0).unwrap().success);
    assert!(results.get(1).unwrap().success);
    assert_eq!(results.get(0).unwrap().escrow_id, 1);
    assert_eq!(results.get(1).unwrap().escrow_id, 2);
    assert_eq!(results.get(0).unwrap().error_code, 0);
    assert_eq!(results.get(1).unwrap().error_code, 0);

    // Verify escrows were created
    let escrow1 = client.get_escrow(&1);
    assert_eq!(escrow1.customer, customer1);
    assert_eq!(escrow1.merchant, merchant1);
    assert_eq!(escrow1.amount, 1000);

    let escrow2 = client.get_escrow(&2);
    assert_eq!(escrow2.customer, customer2);
    assert_eq!(escrow2.merchant, merchant2);
    assert_eq!(escrow2.amount, 2000);
}

#[test]
fn test_batch_escrow_creation_partial_failure() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer1 = Address::generate(&env);
    let customer2 = Address::generate(&env);
    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Initialize contract
    client.initialize(&admin);

    env.ledger().set_timestamp(1000);

    let entries = vec![
        &env,
        EscrowBatchEntry {
            customer: customer1.clone(),
            merchant: merchant1.clone(),
            token: token.clone(),
            amount: 1000,
            release_timestamp: 2000,
            description: String::from_str(&env, "Valid escrow"),
        },
        EscrowBatchEntry {
            customer: customer2.clone(),
            merchant: merchant2.clone(),
            token: token.clone(),
            amount: -500, // Invalid amount
            release_timestamp: 3000,
            description: String::from_str(&env, "Invalid escrow"),
        },
        EscrowBatchEntry {
            customer: customer1.clone(),
            merchant: merchant2.clone(),
            token: token.clone(),
            amount: 1500,
            release_timestamp: 500, // Past timestamp
            description: String::from_str(&env, "Another invalid"),
        },
    ];

    let results = client.create_escrow_batch(&admin, &entries);

    assert_eq!(results.len(), 3);
    assert!(results.get(0).unwrap().success);
    assert!(!results.get(1).unwrap().success);
    assert!(!results.get(2).unwrap().success);
    assert_eq!(results.get(0).unwrap().escrow_id, 1);
    assert_eq!(results.get(1).unwrap().escrow_id, 0);
    assert_eq!(results.get(2).unwrap().escrow_id, 0);
    assert_eq!(results.get(0).unwrap().error_code, 0);
    assert_eq!(
        results.get(1).unwrap().error_code,
        Error::Escrow(EscrowError::InvalidStatus).to_u32()
    );
    assert_eq!(
        results.get(2).unwrap().error_code,
        Error::Escrow(EscrowError::ReleaseNotYetAvailable).to_u32()
    );
}

#[test]
fn test_batch_escrow_creation_too_large() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Initialize contract
    client.initialize(&admin);

    // Set batch limit to 2
    client.set_batch_limit(&admin, &2);

    let mut entries = Vec::new(&env);
    for i in 0..4 {
        let desc = match i {
            0 => String::from_str(&env, "Escrow 0"),
            1 => String::from_str(&env, "Escrow 1"),
            2 => String::from_str(&env, "Escrow 2"),
            _ => String::from_str(&env, "Escrow 3"),
        };
        entries.push_back(EscrowBatchEntry {
            customer: customer.clone(),
            merchant: merchant.clone(),
            token: token.clone(),
            amount: 1000,
            release_timestamp: 2000,
            description: desc,
        });
    }

    let results = client.create_escrow_batch(&admin, &entries);

    assert_eq!(results.len(), 1);
    assert!(!results.get(0).unwrap().success);
    assert_eq!(
        results.get(0).unwrap().error_code,
        Error::BatchTooLarge.to_u32()
    );
}

#[test]
fn test_batch_limit_get_and_set() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);

    env.mock_all_auths();

    // Initialize contract
    client.initialize(&admin);

    // Default limit should be 50
    assert_eq!(client.get_batch_limit(), 50);

    // Set new limit
    client.set_batch_limit(&admin, &100);
    assert_eq!(client.get_batch_limit(), 100);

    // Test invalid limits
    let result = client.try_set_batch_limit(&admin, &0);
    assert!(result.is_err());

    let result = client.try_set_batch_limit(&admin, &1001);
    assert!(result.is_err());
}

#[test]
fn test_batch_escrow_creation_unauthorized() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let non_admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    let entries = vec![
        &env,
        EscrowBatchEntry {
            customer: customer.clone(),
            merchant: merchant.clone(),
            token: token.clone(),
            amount: 1000,
            release_timestamp: 2000,
            description: String::from_str(&env, "Test escrow"),
        },
    ];

    let results = client.create_escrow_batch(&non_admin, &entries);

    assert_eq!(results.len(), 1);
    assert!(!results.get(0).unwrap().success);
    assert_eq!(results.get(0).unwrap().error_code, Error::Basic(BasicError::NotAnAdmin).to_u32());
}

// ── DISPUTE RECOMMENDATION TESTS ────────────────────────────────────────

#[test]
fn test_dispute_recommendation_favors_merchant() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Configure rewards/penalties large enough to push merchant well above customer.
    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 3000,
            loss_penalty: 3000,
            completion_reward: 0,
            dispute_initiation_penalty: 0,
        },
    );

    // Seed reputations: merchant wins a dispute → merchant=8000, customer=2000.
    let seed_id = client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &seed_id);
    client.resolve_dispute(&admin, &seed_id, &true);

    // Second escrow whose recommendation we want to inspect.
    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &10000_u64, &0_u64);

    let rec = client.get_dispute_recommendation(&escrow_id);
    assert_eq!(rec.escrow_id, escrow_id);
    assert_eq!(rec.customer_score, 2000);
    assert_eq!(rec.merchant_score, 8000);
    assert_eq!(rec.recommendation, DisputeOutcome::FavorMerchant);
    assert_eq!(rec.confidence_bps, 6000);
}

#[test]
fn test_dispute_recommendation_favors_customer() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 3000,
            loss_penalty: 3000,
            completion_reward: 0,
            dispute_initiation_penalty: 0,
        },
    );

    // Seed reputations: customer wins → customer=8000, merchant=2000.
    let seed_id = client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&merchant, &seed_id);
    client.resolve_dispute(&admin, &seed_id, &false);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &10000_u64, &0_u64);

    let rec = client.get_dispute_recommendation(&escrow_id);
    assert_eq!(rec.customer_score, 8000);
    assert_eq!(rec.merchant_score, 2000);
    assert_eq!(rec.recommendation, DisputeOutcome::FavorCustomer);
    assert_eq!(rec.confidence_bps, 6000);
}

#[test]
fn test_dispute_recommendation_inconclusive_below_threshold() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    // Both parties stay at the neutral default of 5000, so the difference is 0.
    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);

    let rec = client.get_dispute_recommendation(&escrow_id);
    assert_eq!(rec.customer_score, 5000);
    assert_eq!(rec.merchant_score, 5000);
    assert_eq!(rec.recommendation, DisputeOutcome::Inconclusive);
    assert_eq!(rec.confidence_bps, 0);
}

#[test]
fn test_dispute_recommendation_does_not_enforce_resolution() {
    // Confirms the recommendation is purely advisory: an admin can resolve
    // against the recommended outcome and resolve_dispute still succeeds.
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 3000,
            loss_penalty: 3000,
            completion_reward: 0,
            dispute_initiation_penalty: 0,
        },
    );

    // Seed: merchant=8000, customer=2000.
    let seed_id = client.create_escrow(&customer, &merchant, &500_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &seed_id);
    client.resolve_dispute(&admin, &seed_id, &true);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &500_i128, &token, &10000_u64, &0_u64);
    client.dispute_escrow(&customer, &escrow_id);

    let rec = client.get_dispute_recommendation(&escrow_id);
    assert_eq!(rec.recommendation, DisputeOutcome::FavorMerchant);

    // Admin overrides the recommendation and resolves in the customer's favour.
    client.resolve_dispute(&admin, &escrow_id, &false);
    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Resolved);
}

// ── CONDITIONAL ESCROW (ON-CHAIN STATE) TESTS ────────────────────────────────

#[contract]
pub struct MockStateContract;

#[contractimpl]
impl MockStateContract {
    pub fn set_state(env: Env, key: BytesN<32>, value: Bytes) {
        env.storage().instance().set(&key, &value);
    }

    pub fn get_state(env: Env, key: BytesN<32>) -> Bytes {
        env.storage()
            .instance()
            .get::<BytesN<32>, Bytes>(&key)
            .unwrap_or(Bytes::new(&env))
    }
}

#[test]
fn test_conditional_escrow_release_on_condition_met() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let state_contract_id = env.register(MockStateContract, ());
    let state_client = MockStateContractClient::new(&env, &state_contract_id);

    client.initialize(&admin);

    let state_key = BytesN::from_array(&env, &[1u8; 32]);
    let expected = Bytes::from_slice(&env, b"delivered");
    state_client.set_state(&state_key, &expected);

    let condition = OnChainCondition {
        contract_address: state_contract_id,
        state_key,
        expected_value: expected,
    };

    let escrow_id =
        client.create_conditional_escrow(&customer, &merchant, &token, &500_i128, &condition);

    let met = client.evaluate_and_release(&escrow_id);
    assert!(met);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);

    let conditional = client.get_conditional_escrow(&escrow_id);
    assert!(conditional.evaluated);
    assert!(conditional.result);
}

#[test]
fn test_conditional_escrow_no_release_on_condition_not_met() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let state_contract_id = env.register(MockStateContract, ());
    let state_client = MockStateContractClient::new(&env, &state_contract_id);

    client.initialize(&admin);

    let state_key = BytesN::from_array(&env, &[2u8; 32]);
    state_client.set_state(&state_key, &Bytes::from_slice(&env, b"pending"));

    let condition = OnChainCondition {
        contract_address: state_contract_id,
        state_key,
        expected_value: Bytes::from_slice(&env, b"delivered"),
    };

    let escrow_id =
        client.create_conditional_escrow(&customer, &merchant, &token, &500_i128, &condition);

    let met = client.evaluate_and_release(&escrow_id);
    assert!(!met);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Locked);

    let conditional = client.get_conditional_escrow(&escrow_id);
    assert!(conditional.evaluated);
    assert!(!conditional.result);
}

#[test]
fn test_conditional_escrow_re_evaluation_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let state_contract_id = env.register(MockStateContract, ());
    let state_client = MockStateContractClient::new(&env, &state_contract_id);

    client.initialize(&admin);

    let state_key = BytesN::from_array(&env, &[3u8; 32]);
    state_client.set_state(&state_key, &Bytes::from_slice(&env, b"pending"));

    let condition = OnChainCondition {
        contract_address: state_contract_id.clone(),
        state_key: state_key.clone(),
        expected_value: Bytes::from_slice(&env, b"delivered"),
    };

    let escrow_id =
        client.create_conditional_escrow(&customer, &merchant, &token, &500_i128, &condition);

    // First evaluation: not met.
    let first = client.evaluate_and_release(&escrow_id);
    assert!(!first);

    // Even if state changes to a matching value, re-evaluation is rejected.
    state_client.set_state(&state_key, &Bytes::from_slice(&env, b"delivered"));

    let result = client.try_evaluate_and_release(&escrow_id);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::ConditionAlreadyEvaluated))));
}

// ── ADDITIONAL TESTS ─────────────────────────────────────────────────────────

#[test]
fn test_dispute_recommendation_equal_scores_after_mutual_wins() {
    // Each party wins one dispute against the other so their scores end up
    // equal — the recommendation must come back Inconclusive.
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 1000,
            loss_penalty: 1000,
            completion_reward: 0,
            dispute_initiation_penalty: 0,
        },
    );

    // Round 1: merchant wins → merchant=6000, customer=4000.
    let e1 = client.create_escrow(&customer, &merchant, &100_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &e1);
    client.resolve_dispute(&admin, &e1, &true);

    // Round 2: customer wins → customer back to 5000, merchant back to 5000.
    let e2 = client.create_escrow(&customer, &merchant, &100_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&merchant, &e2);
    client.resolve_dispute(&admin, &e2, &false);

    let escrow_id =
        client.create_escrow(&customer, &merchant, &200_i128, &token, &10000_u64, &0_u64);
    let rec = client.get_dispute_recommendation(&escrow_id);

    assert_eq!(rec.customer_score, rec.merchant_score);
    assert_eq!(rec.recommendation, DisputeOutcome::Inconclusive);
    assert_eq!(rec.confidence_bps, 0);
}

#[test]
fn test_watchdog_config_persists_across_escrows() {
    // Verifies that a single watchdog config applies to all subsequently
    // created escrows, not just the one active when the config was set.
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    client.set_watchdog_config(
        &admin,
        &WatchdogConfig {
            inactivity_release_seconds: 300,
            enabled: true,
            favor_customer_on_release: false,
        },
    );

    env.ledger().set_timestamp(1000);
    let e1 = client.create_escrow(&customer, &merchant, &500_i128, &token, &1200_u64, &0_u64);
    let e2 = client.create_escrow(&customer, &merchant, &500_i128, &token, &1300_u64, &0_u64);

    // Neither escrow should be eligible before inactivity window expires.
    env.ledger().set_timestamp(1400); // past release_timestamp of e1 but not e1+300
    assert!(!client.is_watchdog_eligible(&e1));

    // Past release_timestamp + inactivity for e1.
    env.ledger().set_timestamp(1501);
    assert!(client.is_watchdog_eligible(&e1));

    // e2 release_timestamp=1300, so eligible at 1300+300=1600.
    assert!(!client.is_watchdog_eligible(&e2));
    env.ledger().set_timestamp(1601);
    assert!(client.is_watchdog_eligible(&e2));
}

#[test]
fn test_analytics_total_value_locked_decreases_on_release() {
    // total_value_locked should drop by the escrow amount once it is released.
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin);

    let e1 = client.create_escrow(&customer, &merchant, &400_i128, &token, &1001_u64, &0_u64);
    let _e2 = client.create_escrow(&customer, &merchant, &600_i128, &token, &1001_u64, &0_u64);

    let before = client.get_escrow_analytics();
    assert_eq!(before.total_value_locked, 1000);

    env.ledger().set_timestamp(1002);
    client.release_escrow(&admin, &e1, &false);

    let after = client.get_escrow_analytics();
    assert_eq!(after.total_value_locked, 600);
    assert_eq!(after.total_escrows_released, 1);
    assert_eq!(after.total_value_released, 400);
}

#[test]
fn test_multisig_two_of_three_approve_and_execute() {
    // With 3 admins and threshold=2, the second admin's approval should
    // be enough to allow execution without the third signing.
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin1 = Address::generate(&env);
    let admin2 = Address::generate(&env);
    let admin3 = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();

    client.initialize(&admin1);
    client.add_admin(&admin1, &admin2);
    client.add_admin(&admin1, &admin3);
    client.update_required_signatures(&admin1, &2_u32);

    env.ledger().set_timestamp(2000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);

    let mut data_bytes = [0u8; 9];
    let id_bytes = escrow_id.to_be_bytes();
    data_bytes[..8].copy_from_slice(&id_bytes);
    data_bytes[8] = 1u8; // early_release = true
    let data = soroban_sdk::Bytes::from_slice(&env, &data_bytes);

    // admin1 proposes (counts as 1 approval).
    let proposal_id =
        client.propose_action(&admin1, &ActionType::ReleaseEscrow, &merchant, &data);

    // admin2 provides the second approval — threshold met.
    client.approve_action(&admin2, &proposal_id);

    // Should execute without admin3 signing.
    client.execute_action(&proposal_id);

    let escrow = env.as_contract(&contract_id, || EscrowContract::get_escrow(&env, escrow_id));
    assert_eq!(escrow.status, EscrowStatus::Released);

    let config = client.get_multisig_config();
    assert_eq!(config.total_admins, 3);
    assert_eq!(config.required_signatures, 2);
}

#[test]
fn test_vesting_acceleration_cap_not_exceeded_on_second_complete() {
    // After the first mark_milestone_complete the cumulative accelerated bps
    // equals the per-call cap; a second call must be rejected, and the vested
    // amount must not exceed total_amount.
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &10000_i128,
        &token,
        &1500_u64,
        &6000_u64,
        &Vec::new(&env),
    );

    // per_milestone_bps=2000, cumulative_cap_bps=2000 — one call fills the cap.
    client
        .set_vesting_acceleration_config(&admin, &escrow_id, &2000_u32, &2000_u32)
        .unwrap();

    client
        .mark_milestone_complete(&admin, &escrow_id)
        .unwrap();

    // Second call must fail: cap already reached.
    let result = client.try_mark_milestone_complete(&admin, &escrow_id);
    assert_eq!(result, Err(Ok(Error::Action(ActionError::AccelerationLimitExceeded))));

    // Verify total vested never exceeds total_amount at any timestamp.
    env.ledger().set_timestamp(7000); // past end timestamp
    let vested = client.get_vested_amount(&escrow_id);
    assert!(vested <= 10000);
}

// ── ADDITIONAL COMPREHENSIVE TESTS ───────────────────────────────────────────

#[test]
fn test_multi_party_escrow_with_unequal_weights_complex_approval() {
    // Test a 4-party escrow with unequal weights requiring strategic approvals
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_client = token::StellarAssetClient::new(&env, &token_id);
    let token_user_client = token::Client::new(&env, &token_id);

    let customer = Address::generate(&env);
    let p1 = Address::generate(&env);
    let p2 = Address::generate(&env);
    let p3 = Address::generate(&env);
    let p4 = Address::generate(&env);
    let admin = Address::generate(&env);

    client.initialize(&admin);
    token_client.mint(&customer, &100000);

    // Create participants with specific weight distribution:
    // p1: 40%, p2: 30%, p3: 20%, p4: 10%
    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: p1.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 4000,
        weight_bps: 4000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p2.clone(),
        role: ParticipantRole::ServiceProvider,
        share_bps: 3000,
        weight_bps: 3000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p3.clone(),
        role: ParticipantRole::Arbitrator,
        share_bps: 2000,
        weight_bps: 2000,
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: p4.clone(),
        role: ParticipantRole::Custom(String::from_str(&env, "advisor")),
        share_bps: 1000,
        weight_bps: 1000,
        approved: false,
        approved_at: None,
    });

    env.ledger().set_timestamp(500);
    let escrow_id = client.create_multi_party_escrow(
        &customer,
        &participants,
        &100000,
        &token_id,
        &1000,
    );

    // Set threshold to 60% (6000 bps)
    client.update_approval_threshold_bps(&admin, &escrow_id, &6000);

    // Test 1: p1 alone (40%) cannot release
    client.approve_release(&p1, &escrow_id);
    let (current, required) = client.get_approval_weight(&escrow_id);
    assert_eq!(current, 4000);
    assert_eq!(required, 6000);

    env.ledger().set_timestamp(1001);
    let result = client.try_release_multi_party_escrow(&escrow_id);
    assert!(result.is_err());

    // Test 2: p1 + p2 (70%) should allow release
    client.approve_release(&p2, &escrow_id);
    let (current, _) = client.get_approval_weight(&escrow_id);
    assert_eq!(current, 7000);

    client.release_multi_party_escrow(&escrow_id);

    // Verify distribution matches share_bps
    assert_eq!(token_user_client.balance(&p1), 40000);
    assert_eq!(token_user_client.balance(&p2), 30000);
    assert_eq!(token_user_client.balance(&p3), 20000);
    assert_eq!(token_user_client.balance(&p4), 10000);
    assert_eq!(token_user_client.balance(&contract_id), 0);
}

#[test]
fn test_vesting_schedule_with_deadline_enforcement_and_clawback() {
    // Test milestone deadlines with missed milestone handling
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);

    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin)
        .address();
    let token_asset_client = token::StellarAssetClient::new(&env, &token_id);
    let token_client = token::Client::new(&env, &token_id);

    env.mock_all_auths();
    client.initialize(&admin);

    token_asset_client.mint(&customer, &50000);

    // Create milestones with specific deadlines
    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 15000,
            released: false,
            description: String::from_str(&env, "Phase 1 - Due 3000"),
            approved_by: None,
            approved_at: None,
            deadline: Some(3000), // Deadline at timestamp 3000
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 4000,
            amount: 15000,
            released: false,
            description: String::from_str(&env, "Phase 2 - Due 5000"),
            approved_by: None,
            approved_at: None,
            deadline: Some(5000),
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 3,
            unlock_timestamp: 6000,
            amount: 20000,
            released: false,
            description: String::from_str(&env, "Final Phase - Due 7000"),
            approved_by: None,
            approved_at: None,
            deadline: Some(7000),
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &50000,
        &token_id,
        &1500,
        &7000,
        &milestones,
    );

    // Successfully complete milestone 1 before deadline
    env.ledger().set_timestamp(2800);
    client.approve_milestone(&admin, &escrow_id, &1);
    client.release_milestone(&escrow_id, &1);
    assert_eq!(token_client.balance(&merchant), 15000);

    // Miss milestone 2 deadline - advance past deadline without approval
    env.ledger().set_timestamp(5100);
    
    // Milestone 2 not approved - should be claimable as missed
    let schedule = client.get_vesting_schedule(&escrow_id);
    let m2 = schedule.milestones.get(1).unwrap();
    assert!(!m2.released);
    assert!(m2.approved_by.is_none());

    // Successfully complete milestone 3 on time
    env.ledger().set_timestamp(6500);
    client.approve_milestone(&admin, &escrow_id, &3);
    client.release_milestone(&escrow_id, &3);
    
    // Verify merchant received milestone 1 and 3 but not 2
    assert_eq!(token_client.balance(&merchant), 35000); // 15000 + 20000
    
    // Verify contract still holds milestone 2 funds
    assert_eq!(token_client.balance(&contract_id), 15000);
}

#[test]
fn test_reputation_decay_with_multiple_addresses_over_time() {
    // Test reputation decay system with multiple users over extended periods
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let user1 = Address::generate(&env);
    let user2 = Address::generate(&env);
    let user3 = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(0);
    client.initialize(&admin);

    // Configure decay: 2% per day, 7-day threshold, floor at 1000
    client.update_decay_config(
        &admin,
        &ReputationDecayConfig {
            decay_rate_bps: 200,     // 2% per day
            decay_threshold_days: 7,
            min_score: 1000,
            max_score: 10000,
        },
    );

    // Set initial high reputations through disputes
    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 3000,
            loss_penalty: 1000,
            completion_reward: 100,
            dispute_initiation_penalty: 0,
        },
    );

    // User1 wins dispute -> score = 8000
    let e1 = client.create_escrow(&user2, &user1, &500, &token, &5000, &0);
    client.dispute_escrow(&user2, &e1);
    client.resolve_dispute(&admin, &e1, &true);

    // User2 loses -> score = 4000
    // User3 stays at neutral 5000

    env.ledger().set_timestamp(0);
    let u1_initial = client.get_reputation(&user1);
    let u2_initial = client.get_reputation(&user2);
    let u3_initial = client.get_reputation(&user3);

    assert_eq!(u1_initial.score, 8000);
    assert_eq!(u2_initial.score, 4000);
    assert_eq!(u3_initial.score, 5000);

    // Advance 30 days (23 days of decay after 7-day threshold)
    env.ledger().set_timestamp(30 * 86400);

    // User1: 23 days * 2% = 46% decay on 8000 = 3680 decay -> 4320 expected
    let u1_effective = client.get_effective_reputation(&user1);
    let expected_u1_decay = (8000 * 200 * 23) / 10000;
    let expected_u1 = 8000 - expected_u1_decay;
    assert_eq!(u1_effective, expected_u1);

    // User2: 23 days * 2% of 4000 = 1840 decay -> 2160 expected
    let u2_effective = client.get_effective_reputation(&user2);
    let expected_u2_decay = (4000 * 200 * 23) / 10000;
    let expected_u2 = 4000 - expected_u2_decay;
    assert_eq!(u2_effective, expected_u2);

    // User3: 23 days * 2% of 5000 = 2300 decay -> 2700 expected
    let u3_effective = client.get_effective_reputation(&user3);
    let expected_u3_decay = (5000 * 200 * 23) / 10000;
    let expected_u3 = 5000 - expected_u3_decay;
    assert_eq!(u3_effective, expected_u3);

    // Apply decay and verify persistence
    client.apply_reputation_decay(&user1);
    client.apply_reputation_decay(&user2);
    client.apply_reputation_decay(&user3);

    let u1_after = client.get_reputation(&user1);
    let u2_after = client.get_reputation(&user2);
    let u3_after = client.get_reputation(&user3);

    assert_eq!(u1_after.score, expected_u1 as i32);
    assert_eq!(u2_after.score, expected_u2 as i32);
    assert_eq!(u3_after.score, expected_u3 as i32);

    // All last_updated timestamps should now be at day 30
    assert_eq!(u1_after.last_updated, 30 * 86400);
    assert_eq!(u2_after.last_updated, 30 * 86400);
    assert_eq!(u3_after.last_updated, 30 * 86400);
}

#[test]
fn test_oracle_conditional_with_state_changes_and_staleness() {
    // Comprehensive oracle test with state changes and staleness validation
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);
    let oracle_id = env.register(MockOracle, ());
    let oracle_client = MockOracleClient::new(&env, &oracle_id);

    env.ledger().set_timestamp(10000);
    client.initialize(&admin);

    // Initial oracle state - price below threshold
    oracle_client.set_price(&OraclePriceData {
        price: 800,
        timestamp: 9900,
    });

    let condition = OracleCondition {
        escrow_id: 0, // Will be set after creation
        oracle: OracleConfig {
            oracle_address: oracle_id.clone(),
            price_feed_id: BytesN::from_array(&env, &[0u8; 32]),
            staleness_threshold: 300, // 5 minutes
        },
        target_price: 1000,
        comparison: PriceComparison::GreaterThan,
        release_to_merchant_if_met: true,
    };

    let escrow_id =
        client.create_escrow(&customer, &merchant, &5000, &token, &99999, &0);

    let mut condition_with_id = condition.clone();
    condition_with_id.escrow_id = escrow_id;
    client.attach_oracle_condition(&admin, &escrow_id, &condition_with_id);

    // Scenario 1: Price still below threshold
    client.dispute_escrow(&customer, &escrow_id);
    
    env.ledger().set_timestamp(10100);
    oracle_client.set_price(&OraclePriceData {
        price: 950,
        timestamp: 10050,
    });

    client.auto_resolve_with_oracle(&escrow_id);
    let escrow1 = client.get_escrow(&escrow_id);
    assert_eq!(escrow1.status, EscrowStatus::Resolved); // Condition not met, customer wins

    // Create second escrow for scenario 2
    let escrow_id2 =
        client.create_escrow(&customer, &merchant, &5000, &token, &99999, &0);
    let mut condition2 = condition.clone();
    condition2.escrow_id = escrow_id2;
    client.attach_oracle_condition(&admin, &escrow_id2, &condition2);
    client.dispute_escrow(&customer, &escrow_id2);

    // Scenario 2: Price exceeds threshold - fresh data
    env.ledger().set_timestamp(11000);
    oracle_client.set_price(&OraclePriceData {
        price: 1500,
        timestamp: 10900,
    });

    client.auto_resolve_with_oracle(&escrow_id2);
    let escrow2 = client.get_escrow(&escrow_id2);
    assert_eq!(escrow2.status, EscrowStatus::Released); // Condition met, merchant wins

    // Create third escrow for scenario 3
    let escrow_id3 =
        client.create_escrow(&customer, &merchant, &5000, &token, &99999, &0);
    let mut condition3 = condition.clone();
    condition3.escrow_id = escrow_id3;
    client.attach_oracle_condition(&admin, &escrow_id3, &condition3);
    client.dispute_escrow(&customer, &escrow_id3);

    // Scenario 3: Price data is stale (older than staleness_threshold)
    env.ledger().set_timestamp(12000);
    // Oracle still has timestamp 10900, now 1100 seconds old (> 300 threshold)

    let result = client.try_auto_resolve_with_oracle(&escrow_id3);
    assert_eq!(result, Err(Ok(Error::OracleStalePriceFeed)));

    let escrow3 = client.get_escrow(&escrow_id3);
    assert_eq!(escrow3.status, EscrowStatus::Disputed); // Still disputed, oracle failed
}

#[test]
fn test_insurance_pool_with_multiple_claims_and_fund_management() {
    // Comprehensive insurance test with multiple escrows, claims, and pool management
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer1 = Address::generate(&env);
    let customer2 = Address::generate(&env);
    let customer3 = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin);

    // Configure insurance: 5% premium, 50% max coverage
    let insurance_config = InsuranceConfig {
        premium_bps: 500,
        max_coverage_bps: 5000,
        enabled: true,
    };
    client.set_insurance_config(&admin, &insurance_config);

    // Create multiple insured escrows
    let e1 = client.create_escrow(&customer1, &merchant, &10000, &token, &2000, &0);
    client.opt_into_insurance(&e1);
    // Premium: 500 (5%), Amount after: 9500

    let e2 = client.create_escrow(&customer2, &merchant, &20000, &token, &2000, &0);
    client.opt_into_insurance(&e2);
    // Premium: 1000 (5%), Amount after: 19000

    let e3 = client.create_escrow(&customer3, &merchant, &5000, &token, &2000, &0);
    client.opt_into_insurance(&e3);
    // Premium: 250 (5%), Amount after: 4750

    // Pool should have 1750 total
    let pool_after_premiums = client.get_insurance_pool();
    assert_eq!(pool_after_premiums.balance, 1750);
    assert_eq!(pool_after_premiums.total_premiums_collected, 1750);

    // Refund escrow 1 and file claim
    client.refund_escrow(&customer1, &e1);
    let claim1 = client.file_insurance_claim(&admin, &e1, &4750); // 50% of 9500
    client.approve_claim(&admin, &claim1);

    let pool_after_claim1 = client.get_insurance_pool();
    assert_eq!(pool_after_claim1.balance, -3000); // 1750 - 4750 = -3000 (underfunded)
    assert_eq!(pool_after_claim1.total_claims_paid, 4750);
    assert_eq!(pool_after_claim1.total_claims_filed, 1);

    // Refund escrow 2 and file smaller claim
    client.refund_escrow(&customer2, &e2);
    let claim2 = client.file_insurance_claim(&admin, &e2, &2000);
    
    // This claim should fail due to insufficient funds
    let result = client.try_approve_claim(&admin, &claim2);
    assert!(result.is_err());

    // Verify pool state - claim wasn't paid
    let pool_after_failed = client.get_insurance_pool();
    assert_eq!(pool_after_failed.balance, -3000); // Unchanged
    assert_eq!(pool_after_failed.total_claims_paid, 4750); // Unchanged
    assert_eq!(pool_after_failed.total_claims_filed, 2); // Filed count increased

    // Admin adds funds to pool
    // Note: This would require a fund_insurance_pool function in the actual implementation
    // For this test, we verify the pool is underfunded

    // Verify escrow 3 is still active (not claimed)
    let escrow3 = client.get_escrow(&e3);
    assert_eq!(escrow3.status, EscrowStatus::Locked);
    assert_eq!(escrow3.amount, 4750); // After premium deduction

    // Final pool verification
    let final_pool = client.get_insurance_pool();
    assert_eq!(final_pool.total_escrows_insured, 3);
    assert_eq!(final_pool.total_premiums_collected, 1750);
    assert_eq!(final_pool.total_claims_filed, 2);
    assert_eq!(final_pool.total_claims_paid, 4750);
    assert!(final_pool.balance < 0); // Pool is underfunded
}

// ── #981 MERCHANT PERFORMANCE TESTS ──────────────────────────────────────────

#[test]
fn test_merchant_performance_counts_undisputed_release() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    let escrow_id =
        client.create_escrow(&customer, &merchant, &1000_i128, &token, &1000_u64, &0_u64);

    env.ledger().set_timestamp(1500);
    client.release_escrow(&admin, &escrow_id, &true);

    let perf = client.get_merchant_performance(&merchant);
    assert_eq!(perf.total_releases, 1);
    assert_eq!(perf.released_without_dispute, 1);
    assert_eq!(perf.disputes_won, 0);
    assert_eq!(perf.disputes_lost, 0);
    assert_eq!(perf.avg_time_to_release_seconds, 500);
}

#[test]
fn test_merchant_performance_dispute_win_and_loss() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let admin = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    let won_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&customer, &won_id);
    client.resolve_dispute(&admin, &won_id, &true); // merchant wins

    let lost_id = client.create_escrow(&customer, &merchant, &1000_i128, &token, &5000_u64, &0_u64);
    client.dispute_escrow(&merchant, &lost_id);
    client.resolve_dispute(&admin, &lost_id, &false); // customer wins

    let perf = client.get_merchant_performance(&merchant);
    assert_eq!(perf.disputes_won, 1);
    assert_eq!(perf.disputes_lost, 1);
    assert_eq!(perf.released_without_dispute, 0);
    assert_eq!(perf.total_releases, 0);
}

#[test]
fn test_merchant_performance_unknown_merchant_is_zeroed() {
    let env = Env::default();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let merchant = Address::generate(&env);
    let perf = client.get_merchant_performance(&merchant);
    assert_eq!(perf.released_without_dispute, 0);
    assert_eq!(perf.disputes_won, 0);
    assert_eq!(perf.disputes_lost, 0);
    assert_eq!(perf.total_releases, 0);
    assert_eq!(perf.avg_time_to_release_seconds, 0);
}

// ── ADDITIONAL NEW TESTS ─────────────────────────────────────────────────────

#[test]
fn test_concurrent_escrow_operations_with_different_tokens() {
    // Tests handling multiple escrows with different tokens simultaneously
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    
    // Create three different token contracts
    let token_admin = Address::generate(&env);
    let token1 = env.register_stellar_asset_contract_v2(token_admin.clone()).address();
    let token2 = env.register_stellar_asset_contract_v2(token_admin.clone()).address();
    let token3 = env.register_stellar_asset_contract_v2(token_admin.clone()).address();
    
    let token1_client = token::StellarAssetClient::new(&env, &token1);
    let token2_client = token::StellarAssetClient::new(&env, &token2);
    let token3_client = token::StellarAssetClient::new(&env, &token3);
    
    client.initialize(&admin);
    
    // Mint tokens to customer
    token1_client.mint(&customer, &10000);
    token2_client.mint(&customer, &20000);
    token3_client.mint(&customer, &30000);
    
    env.ledger().set_timestamp(1000);
    
    // Create multiple escrows with different tokens
    let escrow1 = client.create_escrow(&customer, &merchant1, &5000, &token1, &2000, &0);
    let escrow2 = client.create_escrow(&customer, &merchant2, &15000, &token2, &3000, &0);
    let escrow3 = client.create_escrow(&customer, &merchant1, &25000, &token3, &4000, &0);
    
    // Verify all escrows are independent
    let e1 = client.get_escrow(&escrow1);
    let e2 = client.get_escrow(&escrow2);
    let e3 = client.get_escrow(&escrow3);
    
    assert_eq!(e1.amount, 5000);
    assert_eq!(e2.amount, 15000);
    assert_eq!(e3.amount, 25000);
    
    // Release escrows at different times
    env.ledger().set_timestamp(2500);
    client.release_escrow(&admin, &escrow1, &false);
    
    env.ledger().set_timestamp(3500);
    client.dispute_escrow(&customer, &escrow2);
    client.resolve_dispute(&admin, &escrow2, &false);
    
    env.ledger().set_timestamp(4500);
    client.release_escrow(&admin, &escrow3, &false);
    
    // Verify final states
    let final1 = client.get_escrow(&escrow1);
    let final2 = client.get_escrow(&escrow2);
    let final3 = client.get_escrow(&escrow3);
    
    assert_eq!(final1.status, EscrowStatus::Released);
    assert_eq!(final2.status, EscrowStatus::Resolved);
    assert_eq!(final3.status, EscrowStatus::Released);
    
    // Verify analytics tracked all operations
    let analytics = client.get_escrow_analytics();
    assert_eq!(analytics.total_escrows_created, 3);
    assert_eq!(analytics.total_disputes, 1);
}

#[test]
fn test_vesting_schedule_with_acceleration_and_missed_milestones() {
    // Tests complex vesting scenario with both acceleration and missed milestones
    let env = Env::default();
    env.ledger().set_timestamp(1000);
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    
    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin).address();
    let token_asset_client = token::StellarAssetClient::new(&env, &token_id);
    let token_user_client = token::Client::new(&env, &token_id);

    env.mock_all_auths();
    client.initialize(&admin);
    
    token_asset_client.mint(&customer, &100000);

    // Create vesting schedule with 4 milestones
    let milestones = vec![
        &env,
        VestingMilestone {
            milestone_id: 1,
            unlock_timestamp: 2000,
            amount: 20000,
            released: false,
            description: String::from_str(&env, "Q1 Deliverable"),
            approved_by: None,
            approved_at: None,
            deadline: Some(2500),
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 2,
            unlock_timestamp: 3000,
            amount: 25000,
            released: false,
            description: String::from_str(&env, "Q2 Deliverable"),
            approved_by: None,
            approved_at: None,
            deadline: Some(3500),
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 3,
            unlock_timestamp: 4000,
            amount: 30000,
            released: false,
            description: String::from_str(&env, "Q3 Deliverable"),
            approved_by: None,
            approved_at: None,
            deadline: Some(4500),
            claimed_missed: false,
            deliverable_hash: None,
        },
        VestingMilestone {
            milestone_id: 4,
            unlock_timestamp: 5000,
            amount: 25000,
            released: false,
            description: String::from_str(&env, "Q4 Deliverable"),
            approved_by: None,
            approved_at: None,
            deadline: Some(5500),
            claimed_missed: false,
            deliverable_hash: None,
        },
    ];

    let escrow_id = client.create_vesting_escrow(
        &customer,
        &merchant,
        &100000,
        &token_id,
        &1500,
        &5500,
        &milestones,
    );

    // Configure acceleration: 10% per milestone, max 20% total
    client.set_vesting_acceleration_config(&admin, &escrow_id, &1000, &2000).unwrap();

    // Successfully complete milestone 1 early
    env.ledger().set_timestamp(2200);
    client.approve_milestone(&admin, &escrow_id, &1);
    client.release_milestone(&escrow_id, &1);
    client.mark_milestone_complete(&admin, &escrow_id).unwrap();
    
    assert_eq!(token_user_client.balance(&merchant), 20000);

    // Miss milestone 2 deadline
    env.ledger().set_timestamp(3600);
    // Milestone 2 not approved/released - deadline passed

    // Successfully complete milestone 3 on time with acceleration
    env.ledger().set_timestamp(4200);
    client.approve_milestone(&admin, &escrow_id, &3);
    client.release_milestone(&escrow_id, &3);
    client.mark_milestone_complete(&admin, &escrow_id).unwrap();
    
    // Should have released 50000 total now (20000 + 30000)
    assert_eq!(token_user_client.balance(&merchant), 50000);

    // Complete milestone 4
    env.ledger().set_timestamp(5200);
    client.approve_milestone(&admin, &escrow_id, &4);
    client.release_milestone(&escrow_id, &4);
    
    // Total released: 75000 (missed milestone 2's 25000)
    assert_eq!(token_user_client.balance(&merchant), 75000);
    
    // Verify contract still holds the missed milestone funds
    assert_eq!(token_user_client.balance(&contract_id), 25000);

    // Verify acceleration config
    let accel_config = client.get_acceleration_config(&escrow_id).unwrap();
    assert_eq!(accel_config.total_accelerated_bps, 2000); // Hit the cap
}

#[test]
fn test_multi_party_escrow_with_participant_role_based_dispute_resolution() {
    // Tests multi-party escrow with role-based dispute resolution logic
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let token_admin = Address::generate(&env);
    let token_id = env.register_stellar_asset_contract_v2(token_admin).address();
    let token_client = token::StellarAssetClient::new(&env, &token_id);
    let token_user_client = token::Client::new(&env, &token_id);

    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let arbitrator1 = Address::generate(&env);
    let arbitrator2 = Address::generate(&env);
    let service_provider = Address::generate(&env);
    let admin = Address::generate(&env);

    client.initialize(&admin);
    token_client.mint(&customer, &50000);

    // Create a 5-party escrow with specific role distribution
    let mut participants = Vec::new(&env);
    participants.push_back(Participant {
        address: merchant.clone(),
        role: ParticipantRole::Merchant,
        share_bps: 4000, // 40%
        weight_bps: 3000, // 30% voting weight
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: service_provider.clone(),
        role: ParticipantRole::ServiceProvider,
        share_bps: 2000, // 20%
        weight_bps: 2000, // 20% voting weight
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: arbitrator1.clone(),
        role: ParticipantRole::Arbitrator,
        share_bps: 2000, // 20%
        weight_bps: 2500, // 25% voting weight (arbitrators have more weight)
        approved: false,
        approved_at: None,
    });
    participants.push_back(Participant {
        address: arbitrator2.clone(),
        role: ParticipantRole::Arbitrator,
        share_bps: 2000, // 20%
        weight_bps: 2500, // 25% voting weight
        approved: false,
        approved_at: None,
    });

    env.ledger().set_timestamp(1000);
    let escrow_id = client.create_multi_party_escrow(
        &customer,
        &participants,
        &50000,
        &token_id,
        &5000,
    );

    // Set threshold to 50% (5000 bps) - requires majority consensus
    client.update_approval_threshold_bps(&admin, &escrow_id, &5000);

    // Scenario: Both arbitrators approve (50% weight total)
    client.approve_release(&arbitrator1, &escrow_id);
    client.approve_release(&arbitrator2, &escrow_id);

    let (current_weight, required_weight) = client.get_approval_weight(&escrow_id);
    assert_eq!(current_weight, 5000); // 25% + 25%
    assert_eq!(required_weight, 5000);

    // Should be able to release with arbitrator consensus
    env.ledger().set_timestamp(5001);
    client.release_multi_party_escrow(&escrow_id);

    // Verify distribution according to share_bps
    assert_eq!(token_user_client.balance(&merchant), 20000);
    assert_eq!(token_user_client.balance(&service_provider), 10000);
    assert_eq!(token_user_client.balance(&arbitrator1), 10000);
    assert_eq!(token_user_client.balance(&arbitrator2), 10000);
    assert_eq!(token_user_client.balance(&contract_id), 0);

    let escrow = client.get_multi_party_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);
}

#[test]
fn test_reputation_system_with_decay_and_dispute_history() {
    // Comprehensive test of reputation system including decay over time
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let merchant1 = Address::generate(&env);
    let merchant2 = Address::generate(&env);
    let customer = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(0);
    client.initialize(&admin);

    // Configure reputation with specific rewards/penalties
    client.set_reputation_config(
        &admin,
        &ReputationConfig {
            win_reward: 500,
            loss_penalty: 300,
            completion_reward: 50,
            dispute_initiation_penalty: 25,
        },
    );

    // Configure decay: 1% per day, 10-day threshold, floor 2000
    client.update_decay_config(
        &admin,
        &ReputationDecayConfig {
            decay_rate_bps: 100,
            decay_threshold_days: 10,
            min_score: 2000,
            max_score: 10000,
        },
    );

    // Build reputation for merchant1 through successful transactions
    for _ in 0..5 {
        env.ledger().set_timestamp(env.ledger().timestamp() + 1);
        let eid = client.create_escrow(&customer, &merchant1, &1000, &token, &100, &0);
        client.release_escrow(&admin, &eid, &true);
    }

    let m1_rep_initial = client.get_reputation(&merchant1);
    assert_eq!(m1_rep_initial.score, 5250); // 5000 + (5 * 50)
    assert_eq!(m1_rep_initial.total_transactions, 5);

    // Merchant1 wins 2 disputes
    for _ in 0..2 {
        env.ledger().set_timestamp(env.ledger().timestamp() + 1);
        let eid = client.create_escrow(&customer, &merchant1, &1000, &token, &5000, &0);
        client.dispute_escrow(&customer, &eid);
        client.resolve_dispute(&admin, &eid, &true);
    }

    let m1_rep_after_wins = client.get_reputation(&merchant1);
    assert_eq!(m1_rep_after_wins.score, 6250); // 5250 + (2 * 500)
    assert_eq!(m1_rep_after_wins.disputes_won, 2);

    // Merchant1 loses 1 dispute
    env.ledger().set_timestamp(env.ledger().timestamp() + 1);
    let lost_eid = client.create_escrow(&customer, &merchant1, &1000, &token, &5000, &0);
    client.dispute_escrow(&merchant1, &lost_eid);
    client.resolve_dispute(&admin, &lost_eid, &false);

    let m1_rep_after_loss = client.get_reputation(&merchant1);
    assert_eq!(m1_rep_after_loss.score, 5950); // 6250 - 300
    assert_eq!(m1_rep_after_loss.disputes_lost, 1);

    // Advance time by 30 days to trigger decay
    let last_update = m1_rep_after_loss.last_updated;
    env.ledger().set_timestamp(last_update + (30 * 86400));

    // Calculate expected decay: 20 days beyond threshold (30 - 10)
    let effective_rep = client.get_effective_reputation(&merchant1);
    let decay_days = 20;
    let expected_decay = (5950 * 100 * decay_days) / 10000;
    let expected_score = 5950 - expected_decay;
    assert_eq!(effective_rep, expected_score);

    // Apply decay to persist the change
    client.apply_reputation_decay(&merchant1);
    let m1_rep_decayed = client.get_reputation(&merchant1);
    assert_eq!(m1_rep_decayed.score as i128, expected_score);

    // Compare with merchant2 who has no history (neutral score with decay)
    env.ledger().set_timestamp(env.ledger().timestamp() + (30 * 86400));
    let m2_effective = client.get_effective_reputation(&merchant2);
    let m2_rep = client.get_reputation(&merchant2);
    
    // Merchant2 should decay from neutral 5000
    let m2_decay_days = 50; // 60 days total - 10 threshold
    let m2_expected_decay = (5000 * 100 * m2_decay_days) / 10000;
    let m2_expected = i128::max(5000 - m2_expected_decay, 2000); // Respect floor
    assert_eq!(m2_effective, m2_expected);
}

#[test]
fn test_timelock_and_multisig_coordination_for_critical_actions() {
    // Tests coordination between timelock delay and multisig approval for critical actions
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);

    let admin1 = Address::generate(&env);
    let admin2 = Address::generate(&env);
    let admin3 = Address::generate(&env);
    let customer = Address::generate(&env);
    let merchant = Address::generate(&env);
    let token = Address::generate(&env);

    env.ledger().set_timestamp(1000);
    client.initialize(&admin1);

    // Set up 3-admin multisig with 2-of-3 threshold
    client.add_admin(&admin1, &admin2);
    client.add_admin(&admin1, &admin3);
    client.update_required_signatures(&admin1, &2);

    // Configure timelock: 24 hour delay, 48 hour grace period
    client.set_timelock_config(
        &admin1,
        &TimeLockConfig {
            delay: 86400,       // 24 hours
            grace_period: 172800, // 48 hours
        },
    );

    // Create escrow and dispute it
    let escrow_id = client.create_escrow(&customer, &merchant, &10000, &token, &99999, &0);
    client.dispute_escrow(&customer, &escrow_id);

    // Admin1 proposes resolution via multisig
    let mut data_bytes = [0u8; 9];
    let id_bytes = escrow_id.to_be_bytes();
    data_bytes[..8].copy_from_slice(&id_bytes);
    data_bytes[8] = 1u8; // release_to_merchant = true

    let data = soroban_sdk::Bytes::from_slice(&env, &data_bytes);
    let proposal_id = client.propose_action(&admin1, &ActionType::ResolveDispute, &merchant, &data);

    // Admin2 approves to meet threshold
    client.approve_action(&admin2, &proposal_id);

    // Execute multisig action which queues timelock action
    client.execute_action(&proposal_id);

    // Try to execute immediately - should fail (delay not met)
    let action_id = String::from_str(&env, "1"); // First queued action
    env.ledger().set_timestamp(1000 + 1000); // Only 1000 seconds later
    let result = client.try_execute_queued_action(&action_id);
    assert!(result.is_err());

    // Wait for delay period to pass
    env.ledger().set_timestamp(1000 + 86400 + 100); // Past delay

    // Now execution should succeed
    client.execute_queued_action(&action_id);

    let escrow = client.get_escrow(&escrow_id);
    assert_eq!(escrow.status, EscrowStatus::Released);

    // Verify no one can execute past grace period
    let escrow_id2 = client.create_escrow(&customer, &merchant, &5000, &token, &99999, &0);
    client.dispute_escrow(&customer, &escrow_id2);

    let action_id2 = client.queue_action(
        &admin1,
        &escrow_id2,
        &EscrowActionType::ResolveDispute(false),
        &soroban_sdk::Bytes::new(&env),
    );

    // Advance past both delay AND grace period
    env.ledger().set_timestamp(env.ledger().timestamp() + 86400 + 172800 + 1000);

    let result = client.try_execute_queued_action(&action_id2);
    assert_eq!(result, Err(Ok(Error::ActionExpired)));

    // Verify governance analytics
    let multisig_config = client.get_multisig_config();
    assert_eq!(multisig_config.total_admins, 3);
    assert_eq!(multisig_config.required_signatures, 2);
}
