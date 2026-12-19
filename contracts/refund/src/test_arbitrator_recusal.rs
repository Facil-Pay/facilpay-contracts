#![cfg(test)]

//! Issue #907: arbitrator recusal.

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events, Ledger},
    token, Address, BytesN, Env, String, Symbol, TryFromVal,
};

const START: u64 = 10_000;

struct Setup<'a> {
    env: Env,
    client: RefundContractClient<'a>,
    admin: Address,
    merchant: Address,
    customer: Address,
    token: Address,
    arbs: std::vec::Vec<Address>,
}

/// Registers `arb_count` arbitrators, in order, on a fresh contract.
fn setup<'a>(arb_count: usize) -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let admin = Address::generate(&env);
    let merchant = Address::generate(&env);
    let customer = Address::generate(&env);

    let token = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    token::StellarAssetClient::new(&env, &token).mint(&merchant, &1_000_000);

    let contract_id = env.register(RefundContract, ());
    let client = RefundContractClient::new(&env, &contract_id);
    client.initialize(&admin);

    let mut arbs = std::vec::Vec::new();
    for _ in 0..arb_count {
        let arb = Address::generate(&env);
        client.register_arbitrator(&admin, &arb);
        arbs.push(arb);
    }

    Setup {
        env,
        client,
        admin,
        merchant,
        customer,
        token,
        arbs,
    }
}

/// Opens an arbitration case for a freshly rejected refund. Escalation puts
/// every available arbitrator on the panel.
fn open_case(s: &Setup) -> u64 {
    let refund_id = s.client.request_refund(
        &s.merchant,
        &1,
        &s.customer,
        &1_000i128,
        &10_000i128,
        &s.token,
        &String::from_str(&s.env, "reason"),
        &RefundReasonCode::Other,
        &START,
    );
    s.client
        .reject_refund(&s.admin, &refund_id, &String::from_str(&s.env, "rejected"));
    s.client
        .escalate_to_arbitration(&s.merchant, &refund_id, &s.token, &300i128)
}

/// Opens a case and narrows its panel to arbitrators 0, 1 and 2 with
/// round-robin auto-assignment, leaving the rotation index at 3.
fn open_auto_assigned_case(s: &Setup) -> u64 {
    let case_id = open_case(s);
    s.client.configure_auto_assignment(&s.admin, &3);
    s.client.auto_assign_arbitrators(&case_id);
    case_id
}

fn hash(env: &Env, byte: u8) -> BytesN<32> {
    BytesN::from_array(env, &[byte; 32])
}

fn panel(s: &Setup, case_id: u64) -> Vec<Address> {
    s.client.get_arbitration_case(&case_id).arbitrators
}

#[test]
fn recusal_replaces_arbitrator_with_next_in_rotation() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);

    let replacement = s
        .client
        .recuse_from_case(&s.arbs[1], &case_id, &hash(&s.env, 1));
    assert_eq!(replacement, Some(s.arbs[3].clone()));

    let arbitrators = panel(&s, case_id);
    assert_eq!(arbitrators.len(), 3);
    assert!(!arbitrators.contains(&s.arbs[1]));
    assert!(arbitrators.contains(&s.arbs[0]));
    assert!(arbitrators.contains(&s.arbs[2]));
    assert!(arbitrators.contains(&s.arbs[3]));

    // The rotation moved past the replacement.
    assert_eq!(
        s.client.get_next_arbitrators(&1).get(0),
        Some(s.arbs[4].clone())
    );
}

#[test]
fn recusal_is_recorded() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    assert_eq!(s.client.get_case_recusals(&case_id).len(), 0);

    s.env.ledger().set_timestamp(START + 60);
    s.client
        .recuse_from_case(&s.arbs[0], &case_id, &hash(&s.env, 9));

    let recusals = s.client.get_case_recusals(&case_id);
    assert_eq!(recusals.len(), 1);
    assert_eq!(
        recusals.get(0).unwrap(),
        ArbitratorRecusal {
            case_id,
            arbitrator: s.arbs[0].clone(),
            reason_hash: hash(&s.env, 9),
            recused_at: START + 60,
            replacement: Some(s.arbs[3].clone()),
        }
    );
}

#[test]
fn recusal_emits_event() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    s.client
        .recuse_from_case(&s.arbs[2], &case_id, &hash(&s.env, 2));

    let expected = Symbol::new(&s.env, "arbitrator_recused");
    let found = s.env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(&s.env, &t).ok())
            .is_some_and(|sym| sym == expected)
    });
    assert!(found);
}

#[test]
fn recusal_after_voting_fails() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    s.client
        .cast_arbitration_vote(&s.arbs[0], &case_id, &true, &hash(&s.env, 3));

    assert_eq!(
        s.client
            .try_recuse_from_case(&s.arbs[0], &case_id, &hash(&s.env, 1)),
        Err(Ok(Error::Aux(AuxError::RecusalAfterVote)))
    );
    // The voter stays on the panel and nothing was recorded.
    assert!(panel(&s, case_id).contains(&s.arbs[0]));
    assert_eq!(s.client.get_case_recusals(&case_id).len(), 0);
}

#[test]
fn unassigned_arbitrator_cannot_recuse() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    assert_eq!(
        s.client
            .try_recuse_from_case(&s.arbs[4], &case_id, &hash(&s.env, 1)),
        Err(Ok(Error::Core(CoreError::NotArbitrator)))
    );
}

#[test]
fn recused_arbitrator_cannot_vote_or_recuse_again() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    s.client
        .recuse_from_case(&s.arbs[1], &case_id, &hash(&s.env, 1));

    assert_eq!(
        s.client
            .try_cast_arbitration_vote(&s.arbs[1], &case_id, &true, &hash(&s.env, 3)),
        Err(Ok(Error::Core(CoreError::NotArbitrator)))
    );
    assert_eq!(
        s.client
            .try_recuse_from_case(&s.arbs[1], &case_id, &hash(&s.env, 1)),
        Err(Ok(Error::Core(CoreError::NotArbitrator)))
    );
}

#[test]
fn recused_arbitrator_is_not_reassigned_to_the_case() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    s.client
        .recuse_from_case(&s.arbs[1], &case_id, &hash(&s.env, 1));

    assert_eq!(
        s.client
            .try_assign_arbitrator(&s.admin, &case_id, &s.arbs[1]),
        Err(Ok(Error::Core(CoreError::Unauthorized)))
    );

    // Re-running auto-assignment draws a fresh panel without them.
    s.client.configure_auto_assignment(&s.admin, &4);
    let new_panel = s.client.auto_assign_arbitrators(&case_id);
    assert_eq!(new_panel.len(), 4);
    assert!(!new_panel.contains(&s.arbs[1]));
}

#[test]
fn recusal_without_eligible_replacement_shrinks_panel() {
    // Escalation already put every available arbitrator on the panel.
    let s = setup(4);
    let case_id = open_case(&s);
    assert_eq!(panel(&s, case_id).len(), 4);

    let replacement = s
        .client
        .recuse_from_case(&s.arbs[0], &case_id, &hash(&s.env, 1));
    assert_eq!(replacement, None);
    assert_eq!(panel(&s, case_id).len(), 3);
    assert_eq!(
        s.client
            .get_case_recusals(&case_id)
            .get(0)
            .unwrap()
            .replacement,
        None
    );
}

#[test]
fn replacement_skips_unavailable_and_previously_recused_arbitrators() {
    let s = setup(6);
    let case_id = open_auto_assigned_case(&s);

    // arbs[3] is next in rotation but has opted out of new cases.
    s.client.set_arbitrator_availability(&s.arbs[3], &false);
    let first = s
        .client
        .recuse_from_case(&s.arbs[0], &case_id, &hash(&s.env, 1));
    assert_eq!(first, Some(s.arbs[4].clone()));

    // arbs[0] recused already, so the next pick wraps around past them.
    s.client.set_arbitrator_availability(&s.arbs[5], &false);
    let second = s
        .client
        .recuse_from_case(&s.arbs[1], &case_id, &hash(&s.env, 2));
    assert_eq!(second, None);
    assert_eq!(s.client.get_case_recusals(&case_id).len(), 2);
}

#[test]
fn recusal_does_not_affect_reputation() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    let before = s.client.get_arbitrator_reputation(&s.arbs[1]).unwrap();

    s.client
        .recuse_from_case(&s.arbs[1], &case_id, &hash(&s.env, 1));
    let after_recusal = s.client.get_arbitrator_reputation(&s.arbs[1]).unwrap();
    assert_eq!(after_recusal.score, before.score);
    assert_eq!(after_recusal.total_cases, before.total_cases);
    assert_eq!(after_recusal.majority_votes, before.majority_votes);
    assert_eq!(after_recusal.minority_votes, before.minority_votes);

    // The remaining panel (arbs 0, 2 and the replacement 3) decides the case.
    for arb in [&s.arbs[0], &s.arbs[2], &s.arbs[3]] {
        s.client
            .cast_arbitration_vote(arb, &case_id, &true, &hash(&s.env, 3));
    }
    s.client.close_arbitration_case(&case_id);

    let after_close = s.client.get_arbitrator_reputation(&s.arbs[1]).unwrap();
    assert_eq!(after_close.score, before.score);
    assert_eq!(after_close.total_cases, before.total_cases);
    // The replacement's vote counted like any other.
    assert_eq!(
        s.client
            .get_arbitrator_reputation(&s.arbs[3])
            .unwrap()
            .total_cases,
        1
    );
}

#[test]
fn recusal_rejected_on_closed_or_expired_case() {
    let s = setup(5);
    let case_id = open_auto_assigned_case(&s);
    let deadline = s.client.get_arbitration_case(&case_id).deadline;

    // Past the voting deadline the case can only time out.
    s.env.ledger().set_timestamp(deadline + 1);
    assert_eq!(
        s.client
            .try_recuse_from_case(&s.arbs[0], &case_id, &hash(&s.env, 1)),
        Err(Ok(Error::Core(CoreError::InvalidStatus)))
    );

    s.client.trigger_arbitration_timeout(&case_id);
    assert_eq!(
        s.client
            .try_recuse_from_case(&s.arbs[0], &case_id, &hash(&s.env, 1)),
        Err(Ok(Error::Core(CoreError::InvalidStatus)))
    );
}

#[test]
fn recusal_on_unknown_case_fails() {
    let s = setup(3);
    assert_eq!(
        s.client
            .try_recuse_from_case(&s.arbs[0], &99, &hash(&s.env, 1)),
        Err(Ok(Error::Core(CoreError::RefundNotFound)))
    );
}
