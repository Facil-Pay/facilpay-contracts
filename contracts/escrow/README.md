# Escrow Contract

This contract manages secure, conditional fund holding for the Facil-Pay ecosystem, ensuring assets are only released when agreed-upon conditions are met by all parties.

## Reputation: base score, tenure bonus, and decay

The escrow contract maintains a `ReputationScore` per address. New addresses begin at **5,000 points**. Reputation changes on successful completion and dispute outcomes; tenure rewards and inactivity decay are configurable. All signatures below are from `contracts/escrow/src/lib.rs`.

### Public API, authorization, errors, and events

| Function (actual signature) | Authorization | Errors and emitted events |
| --- | --- | --- |
| `get_reputation(env: Env, address: Address) -> ReputationScore` | None | Read-only: returns a score adjusted for inactivity without persisting it. No event. |
| `set_reputation_config(env: Env, admin: Address, config: ReputationConfig) -> Result<(), Error>` | `admin.require_auth()` and multisig admin membership | `BasicError::ContractPaused`, `BasicError::NotAnAdmin`; emits `ReputationConfigUpdated` with all four configuration fields. |
| `set_tenure_reputation_config(env: Env, admin: Address, config: TenureReputationConfig) -> Result<(), Error>` | `admin.require_auth()` and multisig admin membership | `ContractPaused`, `NotAnAdmin`; emits `TenureConfigUpdated` (`base_score`, `weight_per_day`, `max_bonus_days`). |
| `calculate_tenure_bonus(env: Env, escrow_id: u64) -> u32` | None | Returns zero without tenure configuration or for disputed escrows; invalid escrow IDs may panic through `get_escrow`. No event. |
| `apply_tenure_bonus(env: Env, escrow_id: u64, participant: Address) -> Result<(), Error>` | No explicit `require_auth()` | `ContractPaused`; `EscrowError::NotFound` if tenure config missing; `EscrowError::AlreadyProcessed` for duplicate escrow/participant; invalid escrow ID may panic. Emits `TenureBonusGranted` and, when points increase, `ReputationUpdated`. |
| `update_decay_config(env: Env, admin: Address, config: ReputationDecayConfig) -> Result<(), Error>` | `admin.require_auth()` and multisig admin membership | `ContractPaused`, `NotAnAdmin`. Does **not** emit an event in the current implementation. |
| `apply_reputation_decay(env: Env, address: Address) -> Result<i128, Error>` | None | `ContractPaused`; returns the resulting score. Emits `ReputationDecayed` only if the score changes. |
| `get_effective_reputation(env: Env, address: Address) -> i128` | None | Read-only calculated score; no explicit contract error or event. |

`env` is the Soroban environment, `admin` the signing administrator, `address`/`participant` the reputation holder, `escrow_id` the target escrow, and `config` the corresponding policy structure.

### Base score and transaction outcomes

`ReputationConfig` fields and defaults:

| Field | Type | Default | Effect |
| --- | --- | --- | --- |
| `win_reward` | `i64` | 200 | Added to dispute winner |
| `loss_penalty` | `i64` | 200 | Subtracted from dispute loser |
| `completion_reward` | `i64` | 100 | Added on successful escrow completion |
| `dispute_initiation_penalty` | `i64` | 50 | Configurable initiation penalty |

Completion increments `total_transactions`; resolved disputes update `disputes_won` or `disputes_lost`. These update paths cap gains at 10,000 and floor dispute losses at zero, publishing `ReputationUpdated` (`address`, `old_score`, `new_score`). The current implementation's defaults are returned by `get_reputation_config(env: Env) -> ReputationConfig`.

Example using the real configuration method:

```rust
let config = ReputationConfig {
    win_reward: 200,
    loss_penalty: 200,
    completion_reward: 100,
    dispute_initiation_penalty: 50,
};
client.set_reputation_config(&admin, &config);
```

### Tenure bonus

`TenureReputationConfig` contains `base_score: u32`, `weight_per_day: u32`, and `max_bonus_days: u32`. For an undisputed escrow:

```text
days_active = floor((ledger_timestamp - escrow.created_at) / 86400)
bonus = min(days_active * weight_per_day, max_bonus_days * weight_per_day)
score_increase = base_score + bonus
```

The calculation uses saturating arithmetic, caps `bonus` at `u32::MAX`, and caps the stored reputation at 10,000. A disputed escrow (including one disputed in the past) is ineligible. `apply_tenure_bonus` records a one-time marker for each `(escrow_id, participant)`, even when the escrow is ineligible; a second application returns `AlreadyProcessed`. It is called during dispute-free `release_escrow`. `TenureBonusGranted` contains `escrow_id`, `participant`, and the duration-based `bonus` (not the flat base score). A score increase additionally emits `ReputationUpdated`.

Example: `base_score = 20`, `weight_per_day = 5`, `max_bonus_days = 10`: a dispute-free escrow active for 7 full days earns 35 bonus points plus 20 base points, for 55 total (subject to the score cap). At 15 days the duration bonus remains capped at 50.

### Inactivity decay

`ReputationDecayConfig` fields and defaults:

| Field | Type | Default |
| --- | --- | --- |
| `decay_rate_bps` | `i128` | 100 |
| `decay_threshold_days` | `u64` | 30 |
| `min_score` | `i128` | 0 |
| `max_score` | `i128` | 10000 |

After the threshold, the contract counts **full additional days** of inactivity and applies a linear (not compounded) reduction:

```text
days_inactive = floor((now - (last_updated + decay_threshold_days * 86400)) / 86400)
decay = floor(stored_score * decay_rate_bps * days_inactive / 10000)
effective_score = max(stored_score - decay, min_score)
```

Within the threshold, or before an additional full day passes, the score remains unchanged. `get_reputation` and `get_effective_reputation` calculate decay without persisting it; `apply_reputation_decay` writes the changed score, updates `last_updated`, and emits `ReputationDecayed` (`address`, `old_score`, `new_score`, `days_inactive`). If the result is unchanged, it returns without an event. The current `compute_decayed_score` implementation enforces `min_score` but does not use `max_score` as an upper clamp.

Example: a stored score of 5,000, a 30-day threshold, and 100 bps/day with three additional full days of inactivity gives `5000 - (5000 * 100 * 3 / 10000) = 4850`.

### Reputation-weighted dispute resolution

The private `weighted_auto_resolve` function sums evidence weights separately for customer and merchant. Each evidence item contributes its submitter's **stored** `ReputationScore.score` to that side, rather than one vote per item. The merchant side wins only when its sum is strictly greater; ties return `false` (customer side). This routine reads stored reputation through `get_or_default_reputation`, **not** the lazily computed `get_effective_reputation`: unpersisted decay therefore does not change dispute evidence weighting. Applying decay first updates the stored score used by this calculation.

---

## Public Functions

- create_escrow: Initializes a new escrow agreement with locked funds, terms, and designated participants.
- create_escrow_with_reference: Same as create_escrow, but links the escrow to an off-chain order reference that is unique per merchant. See [Order References](#order-references).
- create_hashlock_escrow: Creates an escrow released by revealing a SHA-256 preimage; see [Hashlock Escrows](#hashlock-escrows-issue-877).
- claim_hashlock_escrow: Any relayer reveals the preimage to release a hashlock escrow to the merchant, optionally earning a tip.
- refund_hashlock_escrow: Customer reclaims funds from an unclaimed hashlock escrow after its timeout.
- set_merchant_cooling_off: Admin-only. Sets a per-merchant customer cooling-off window; see [Merchant Cooling-Off](#merchant-cooling-off-issue-878).
- cancel_within_cooling_off: Customer cancels an unaccepted escrow during the cooling-off window for a full refund.
- set_escrow_payout_address: Merchant sets the address that releases of its future escrows are paid to; see [Merchant escrow payout address](#merchant-escrow-payout-address-issue-988).
- get_escrow_by_reference: Looks up an escrow by merchant and order reference.
- get_escrow_reference: Returns the order reference an escrow was created with, if any.
- release_escrow: Releases the held funds to the recipient once the agreed-upon conditions are successfully met.
- release_escrow_with_tip: Customer-authorized release that also tips the merchant in the escrow token; see [Release with Tip](#release-with-tip-issue-996).
- dispute_escrow: Flags the escrow transaction for administrative arbitration if participants cannot reach a consensus.
- withdraw_dispute: Lets the party that opened a dispute withdraw it before resolution, returning the escrow to `Locked` and refunding any dispute collateral.
- set_token_escrow_fee_config: Admin-only. Sets a fee config for one token that overrides the global escrow fee config.
- clawback: Admin-only emergency fund recovery. Initiates, executes, or cancels a time-delayed transfer of escrow funds to the admin address.
- approve_multisig: Records an approval signature from a required participant for multi-signature escrow setups.
- add_observer: Assigns a read-only role to a specific address for auditing and compliance tracking.
- is_escrow_released: Verifies whether an escrow exists and has been released.
- is_escrow_disputed: Verifies whether an escrow exists and is currently in dispute.
- get_escrow_status: Queries the current lifecycle status of an escrow.
- get_escrow_parties: Queries the customer and merchant addresses for an escrow.
- get_escrow_amount: Queries the locked token amount held in an escrow.
- verify_escrow_participant: Verifies if a given address is a valid participant (customer or merchant) of an escrow.
- verify_observer_access: Verifies whether an observer has active, non-expired read-only access.
- Negotiation (milestone amendments, settlement offers, terms amendments, release delegates, merchant acceptance): see [Negotiation](#negotiation).

The escrow dispute flow has two separate timeout paths, and they apply in different dispute rounds.

- Escalation timeout applies while the escrow is in the Disputed state after a party escalates the dispute. `escalate_dispute` increments `escalation_level`, captures `escalated_at`, and adds a deadline at `now + escalation_timeout`. When that deadline is processed, `trigger_timeout_resolution` resolves the dispute under the configured `auto_resolve_in_favor_of` policy. This timeout is tied to the escalation event, not to a filed appeal.
- Appeal expiry applies only after the dispute has entered the Appeal round. An appeal can be filed only while the dispute round is not Final and the time since `dispute_started_at` is still within the 72-hour appeal window. The appeal stores `appeal_deadline = filed_at + 259200`, and if that deadline passes without a resolution, `expire_appeal` rejects the pending appeal, advances the dispute round to Final, and leaves the prior outcome as the effective final disposition.

These are distinct timers rather than one combined timeout. Escalation timeout is measured from the escalation timestamp on a disputed escrow, while appeal expiry is measured from the appeal filing deadline in the Appeal round. In practice, they are not both expected to fire for the same dispute state: the escalation path resolves the Disputed state before a valid appeal round is entered, and the appeal-expiry path only exists once an appeal has already been filed.

---

## Dispute Rounds (Issue #982)

The number of dispute rounds is configurable. A round is the Initial dispute or an appeal filed with `file_dispute_appeal`. `max_dispute_rounds` is the total number of rounds allowed, counting the Initial round as round 1:

| Value | Meaning |
| --- | --- |
| `1` | Single round: appeals are disabled. |
| `2` | Initial round plus one appeal. This is the default and matches the behaviour before this setting existed. |

| Function | Signature | Auth | Requirements | Errors |
| :-------- | :-------- | :--- | :----------- | :----- |
| `set_max_dispute_rounds` | `set_max_dispute_rounds(env: Env, admin: Address, n: u32) -> Result<(), Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; contract must not be paused; `n` must be in `1..=2` | `Error::Basic(BasicError::NotAnAdmin)` when the signer is not an admin; `Error::Basic(BasicError::ContractPaused)` when paused; `Error::Basic(BasicError::InvalidMaxDisputeRounds)` (code `117`) when `n` is `0` or above the hard limit |
| `get_max_dispute_rounds` | `get_max_dispute_rounds(env: Env) -> u32` | None | Returns `2` if never set | None |

`file_dispute_appeal` rejects a new appeal with `Error::Escrow(EscrowError::DisputeRoundLimitReached)` (code `240`) when the Initial round plus the escrow's existing appeals, plus the new one, would exceed the configured maximum. Lowering the maximum does not affect disputes that are already in progress: `resolve_appeal` and `expire_appeal` do not check the limit, so a pending appeal can still finish its current round.

The hard upper bound is `2`. Appeal resolution pays out the escrow and moves the round to `Final`, so a third round cannot be supported safely until intermediate rounds are defined without settling funds. Raising the bound requires changing that flow.

`set_max_dispute_rounds` publishes `MaxDisputeRoundsUpdated { max_rounds: u32 }` on each successful update.

---

## Merchant Delivery Performance (Issue #981)

Each merchant has a set of outcome counters so customers can judge a track record beyond the single reputation score. The counters are updated as escrows settle; reading them is a single storage lookup.

### `MerchantPerformance`

| Field | Meaning |
| :---- | :------ |
| `released_without_dispute` | Escrows released to the merchant that were never disputed. |
| `disputes_won` | Disputes resolved in the merchant's favour. |
| `disputes_lost` | Disputes resolved against the merchant. |
| `total_releases` | Escrows released to the merchant through the release paths. |
| `avg_time_to_release_seconds` | Average seconds from escrow creation to release, over `total_releases`. |

| Function | Signature | Auth | Requirements | Errors |
| :-------- | :-------- | :--- | :----------- | :----- |
| `get_merchant_performance` | `get_merchant_performance(env: Env, merchant: Address) -> MerchantPerformance` | None | Unknown merchants return all-zero counters | None |

### What updates the counters

- **Release**: every path that releases an escrow to the merchant through the shared release logic increments `released_without_dispute` (only if the escrow was never disputed), `total_releases` and `avg_time_to_release_seconds`. This includes `release_escrow`, delegate approval, batch release, and queued or multi-sig `ReleaseEscrow` actions. It is the same set of paths that updates `total_escrows_released` in the per-merchant analytics.
- **Dispute resolution**: `resolve_dispute`, `auto_resolve_dispute`, `auto_resolve_with_oracle`, a queued or multi-sig `ResolveDispute` action, and `resolve_appeal` increment `disputes_won` or `disputes_lost` for the merchant, based on the winner.
- **Refund**: a plain refund of an undisputed escrow does not change these counters. A refund that results from a dispute is counted as a dispute outcome above.

Counters are never reset by `reset_analytics`, which only clears the global analytics.

### Events

None. This function and the counters emit no events.

---

## Escrow Fees

The contract can charge a fee on released escrow funds, configured either platform-wide (the "global" config) or per token (an "override" that replaces the global config entirely for that token).

### `EscrowFeeConfig`

```rust
pub struct EscrowFeeConfig {
    pub fee_bps: i128,
    pub fee_recipient: Address,
    pub enabled: bool,
}
```

### Function reference

| Function | Parameters | Returns | Auth | Errors |
|---|---|---|---|---|
| `set_escrow_fee_config` | `env: Env`, `admin: Address`, `config: EscrowFeeConfig` | `Result<(), Error>` | `admin` must authorize and be a multisig admin | `Error::Basic(BasicError::NotAnAdmin)` if `admin` is not in the multisig admin set. Unlike `set_token_escrow_fee_config` below, this function does **not** validate `config.fee_bps` against `0..=10000` — any `i128` value is accepted and stored as-is. |
| `get_escrow_fee_config` | `env: Env` | `EscrowFeeConfig` | None | None. Defaults to `{ fee_bps: 0, fee_recipient: <contract address>, enabled: false }` if never set. |
| `set_token_escrow_fee_config` | `env: Env`, `admin: Address`, `token: Address`, `config: EscrowFeeConfig` | `Result<(), Error>` | `admin` must authorize and be a multisig admin | `Error::Basic(BasicError::NotAnAdmin)`; `Error::Basic(BasicError::InvalidBps)` if `config.fee_bps` is outside `0..=10000`. |
| `get_token_escrow_fee_config` | `env: Env`, `token: Address` | `Option<EscrowFeeConfig>` | None | None. `None` if no override is set for `token`. |
| `remove_token_escrow_fee_config` | `env: Env`, `admin: Address`, `token: Address` | `Result<(), Error>` | `admin` must authorize and be a multisig admin | `Error::Basic(BasicError::NotAnAdmin)`. |
| `get_effective_escrow_fee_config` | `env: Env`, `token: Address`, `merchant: Option<Address>` | `EscrowFeeConfig` | None | None. If `merchant` is `Some`, `fee_bps` is reduced by that merchant's reputation discount tier; pass `None` for the undiscounted config. |
| `set_reputation_fee_discounts` | `env: Env`, `admin: Address`, `tiers: Vec<(u32, u32)>` | `Result<(), Error>` | `admin` must authorize and be a multisig admin | `Error::Basic(BasicError::NotAnAdmin)`; `Error::Basic(BasicError::InvalidBps)` if any `discount_bps` is above `10000`; `Error::Basic(BasicError::DuplicateReputationTier)` if two tiers share a `min_score`. Tiers are `(min_score, discount_bps)`, stored sorted by `min_score`. An empty list removes all discounts. Emits `ReputationFeeDiscountsUpdated` (`tiers`). |
| `get_reputation_fee_discounts` | `env: Env` | `Vec<(u32, u32)>` | None | None. Empty if never set. |
| `get_accumulated_escrow_fees` | `env: Env`, `token: Address` | `i128` | None | None. Defaults to `0`. |
| `withdraw_escrow_fees` | `env: Env`, `admin: Address`, `token: Address`, `to: Address` | `Result<i128, Error>` | `admin` must authorize and be a multisig admin | `Error::Basic(BasicError::NotAnAdmin)`. Returns `Ok(0)` with no transfer and no event if the accumulated balance for `token` is already `0`. |

All of the above also require the contract not be paused for that specific function name (`require_not_paused`), which can return the usual pause-related errors independent of the ones listed above.

### How the effective fee is chosen (global vs. per-token)

`get_effective_escrow_fee_config(token)` is the single source of truth for "what fee applies to this token right now":

1. If a token-specific override exists for `token` (set via `set_token_escrow_fee_config`), that override is returned in full — including its own `fee_bps`, `fee_recipient`, and `enabled` flag. The override is a complete replacement, not a partial patch over the global config.
2. Otherwise, the global config from `get_escrow_fee_config()` is returned.

`remove_token_escrow_fee_config(token)` deletes the override, so a subsequent `get_effective_escrow_fee_config(token)` call falls back to the global config again.

### Reputation fee discounts

`set_reputation_fee_discounts` configures tiers of `(min_score, discount_bps)`. When an escrow's fee is computed at release, the merchant's effective reputation (`get_effective_reputation`) is matched against the tiers. The highest tier whose `min_score` the merchant meets applies, and `discount_bps` is subtracted from the escrow's snapshotted `fee_bps`. Passing the merchant to `get_effective_escrow_fee_config(token, Some(merchant))` shows the discounted rate. Discounts are capped at `10000` bps.

### When fees are charged

Fees are **not** charged when `get_effective_escrow_fee_config` is called — that function only reports the config. The actual fee lifecycle has two distinct moments:

1. **Rate snapshot, at escrow creation.** `create_escrow` calls `get_effective_escrow_fee_config` for the escrow's token once, at creation time, and snapshots the resulting rate onto the escrow record itself: `fee_bps = if fee_config.enabled { fee_config.fee_bps } else { 0 }`. A later call to `set_escrow_fee_config` or `set_token_escrow_fee_config` never retroactively changes the rate on an escrow that already exists — only escrows created after the change see the new rate.
2. **Fee computation and transfer, at release.** When an escrow is released, the fee amount is computed from the escrow's own snapshotted rate — `fee_amount = (escrow.amount * escrow.fee_bps) / 10000` — not from a freshly re-read config. If `fee_amount > 0`, the effective fee config for the escrow's token is looked up again at this point, but only to resolve where the fee goes:
   - If the resolved `fee_recipient` is the contract's own address, the fee amount is added to that token's running balance in `get_accumulated_escrow_fees(token)` (no external transfer yet), less any insurance share set by `set_insurance_fee_share_bps` (see [Insurance fee share](#insurance-fee-share-issue-991)), which goes to the token's insurance pool instead.
   - Otherwise, the fee amount is transferred directly to `fee_recipient` and is never reflected in `get_accumulated_escrow_fees`.
   Either way, `EscrowFeeCollected { escrow_id, fee_amount, recipient }` is emitted, and the remaining `escrow.amount - fee_amount` goes to the recipient of the release (normally the merchant).

### Events

| Event | Fields | Emitted by |
|---|---|---|
| `EscrowFeeConfigUpdated` | `fee_bps: i128` | `set_escrow_fee_config` |
| `TokenEscrowFeeConfigUpdated` | `token: Address`, `fee_bps: i128`, `enabled: bool` | `set_token_escrow_fee_config` |
| `TokenEscrowFeeConfigRemoved` | `token: Address` | `remove_token_escrow_fee_config` |
| `EscrowFeeCollected` | `escrow_id: u64`, `fee_amount: i128`, `recipient: Address` | Any escrow release path that charges a non-zero fee |
| `EscrowFeesWithdrawn` | `amount: i128`, `withdrawn_by: Address` | `withdraw_escrow_fees` (only when the accumulated balance was non-zero) |

### Worked example

1. An admin calls `set_escrow_fee_config(env, admin, EscrowFeeConfig { fee_bps: 250, fee_recipient: <contract address>, enabled: true })` — a global 2.5% fee, collected by the contract itself. No token-specific override exists for USDC.
2. A customer calls `create_escrow(..., token: <USDC address>, amount: 1_000_0000000, ...)` (1,000 USDC, 7 decimals omitted for readability). Since there's no override for USDC, `get_effective_escrow_fee_config` returns the global config, and the new escrow snapshots `fee_bps = 250`.
3. Three months later, the admin calls `set_escrow_fee_config` again with `fee_bps: 500`. This escrow is unaffected — its snapshotted `fee_bps` is still `250`. Only escrows created after this point would see `500`.
4. The escrow is released via `release_escrow`. The fee is computed from the escrow's own snapshot: `fee_amount = 1_000 * 250 / 10_000 = 25` USDC. The merchant receives `1_000 - 25 = 975` USDC. `EscrowFeeCollected { escrow_id, fee_amount: 25_0000000, recipient: <contract address> }` is emitted.
5. Because `fee_recipient` resolved to the contract's own address, the 25 USDC is not transferred anywhere yet — it is added to the running total returned by `get_accumulated_escrow_fees(env, <USDC address>)`.
6. Later, an admin calls `withdraw_escrow_fees(env, admin, <USDC address>, <treasury address>)`, which transfers the full accumulated balance (25 USDC, plus whatever else has accumulated from other released escrows since the last withdrawal) to the treasury address, zeroes the accumulated balance, and emits `EscrowFeesWithdrawn { amount: 25_0000000, withdrawn_by: admin }`.

### Volume-based fee rebates (Issue #990)

Merchants with high settled volume can earn back part of the escrow fees they generate. The programme is configured per contract and tracked per merchant and per token.

#### Configuration

- `EscrowFeeRebateConfig { volume_threshold: i128, rebate_bps: u32, period_seconds: u64 }` is stored by `configure_escrow_fee_rebate`. Once configured, it stays active; to turn rebates off, set `rebate_bps` to `0`.
- A merchant's settled volume is counted per token in a rolling window of `period_seconds`. The window resets once `period_seconds` has elapsed since `period_start`.
- When a fee is retained by the contract (see *When fees are charged* above) and the merchant's `period_volume` in that window is **strictly greater** than `volume_threshold`, the merchant accrues `fee_amount * rebate_bps / 10000`. Volume at or below the threshold earns nothing.

#### Functions

| Function | Parameters | Returns | Auth | Errors |
| --- | --- | --- | --- | --- |
| `configure_escrow_fee_rebate` | `env: Env`, `admin: Address`, `volume_threshold: i128`, `rebate_bps: u32`, `period_seconds: u64` | `Result<(), Error>` | `admin` must authorize and be a multisig admin | `Error::Basic(BasicError::NotAnAdmin)`; `Error::Basic(BasicError::InvalidBps)` if `rebate_bps > 10000`; `Error::Action(ActionError::InvalidFeeRebateConfig)` if `volume_threshold < 0` or `period_seconds == 0`; `ContractPaused`. |
| `get_escrow_rebate_accrual` | `env: Env`, `merchant: Address`, `token: Address` | `Option<EscrowFeeRebateAccrual>` (`period_start: u64`, `period_volume: i128`, `accrued_rebate: i128`) | None | None. `None` if the merchant has never settled an escrow in `token` while the programme was configured. |
| `claim_escrow_fee_rebate` | `env: Env`, `merchant: Address`, `token: Address` | `Result<i128, Error>`: the amount paid | `merchant` must authorize | `Error::Action(ActionError::EscrowFeeRebateNotConfigured)` if the programme was never configured; `Error::Action(ActionError::NoEscrowFeeRebateAvailable)` if nothing is claimable in `token`; `ContractPaused`. |

#### Claim semantics

- Rebates are paid out of `AccumulatedFees(token)`, the same pool `withdraw_escrow_fees` drains. A claim transfers `min(accrued_rebate, accumulated fees)`, so a payout never exceeds the fees the contract holds. Any remainder stays accrued for a later claim.
- A claim reduces both the accumulated fee balance and the merchant's `accrued_rebate` by the paid amount. It does not reset the volume window.
- Unclaimed rebates survive period rollovers. Only `period_start` and `period_volume` reset.
- Because `rebate_bps` is capped at `10000`, a single accrual never exceeds the fee it came from.

### Fee rebate events

| Event | Fields | Emitted by |
| --- | --- | --- |
| `EscrowFeeRebateClaimed` | `merchant: Address`, `token: Address`, `amount: i128` | `claim_escrow_fee_rebate`, only when the payout is non-zero |

### Fee rebate errors

| Error | Code | When |
| --- | --- | --- |
| `ActionError::InvalidFeeRebateConfig` | `349` | `configure_escrow_fee_rebate`: negative `volume_threshold` or zero `period_seconds` |
| `ActionError::EscrowFeeRebateNotConfigured` | `350` | `claim_escrow_fee_rebate` before `configure_escrow_fee_rebate` has run |
| `ActionError::NoEscrowFeeRebateAvailable` | `351` | `claim_escrow_fee_rebate`: no accrual, zero accrual, or no fees left in `token` to pay it from |

---

## Order References

An escrow can be linked to an off-chain order in a verifiable way by creating it with a 32-byte reference, typically a hash of the merchant's order ID. Each reference is unique per merchant and stays bound to its escrow for the escrow's whole lifetime, including after it is released, refunded or cancelled. Two different merchants may use the same reference.

### Functions

| Function | Parameters | Returns |
| --- | --- | --- |
| `create_escrow_with_reference` | `customer`, `merchant`, `amount`, `token`, `release_timestamp`, `min_hold_period`, `expiry_timestamp`, `auto_refund_on_expiry` (all as in `create_escrow`), `reference: BytesN<32>` | `Result<u64, Error>`: the new escrow ID |
| `get_escrow_by_reference` | `merchant: Address`, `reference: BytesN<32>` | `Result<Escrow, Error>`: the matching escrow |
| `get_escrow_reference` | `escrow_id: u64` | `Option<BytesN<32>>`: `None` for escrows created without a reference |

`create_escrow_with_reference` requires the customer's authorization and is blocked while `create_escrow` is paused. The duplicate check runs before any funds move, so a rejected call transfers nothing. `create_escrow` is unchanged and creates escrows without a reference.

### Errors

| Error | Code | When |
| --- | --- | --- |
| `EscrowError::DuplicateReference` | `230` | `create_escrow_with_reference`: the merchant already has an escrow with this reference |
| `EscrowError::NotFound` | `200` | `get_escrow_by_reference`: the merchant has no escrow with this reference |

`create_escrow_with_reference` can also return every error `create_escrow` returns.

### Events

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `EscrowReferenceSet` | `escrow_reference_set` | `escrow_id`, `merchant`, `reference` | `create_escrow_with_reference` succeeds, alongside `EscrowCreated` |

---

## Insurance

Insurance is an opt-in protection layer for `Locked` escrows. It introduces a per-token pool, a configurable premium rate, and a claim flow that can reimburse the customer after a resolved or cancelled escrow.

### `InsuranceConfig`

`InsuranceConfig` is stored under `ConfigKey::InsuranceConfig` and controls the pool-wide premium and coverage policy.

| Field | Type | Unit | Meaning |
| :----- | :--- | :--- | :------- |
| `premium_bps` | `i128` | basis points (`bps`) | Portion of the escrow amount deducted when an escrow opts into insurance. `10000` equals `100%`. |
| `max_coverage_bps` | `i128` | basis points (`bps`) | Maximum claim amount allowed as a percentage of the escrow amount. `10000` equals `100%`. |
| `enabled` | `bool` | n/a | Enables or disables the insurance feature globally. |

`InsurancePool` stores the token bucket backing the feature.

| Field | Type | Unit | Meaning |
| :----- | :--- | :--- | :------- |
| `token` | `Address` | token address | Token address associated with the pool. |
| `balance` | `i128` | token units | Current pool balance available to pay claims. |
| `total_premiums_collected` | `i128` | token units | Cumulative premium value collected from opt-in escrows. |
| `total_claims_paid` | `i128` | token units | Cumulative amount paid out to claimants. |

### Risk-based premium tiers (Issue #984)

By default every escrow pays `InsuranceConfig::premium_bps`. An admin can instead price the premium by the merchant's reputation with `set_insurance_premium_tiers`. Each tier is a `(min_reputation, premium_bps)` pair; the merchant's effective reputation (from `get_effective_reputation`, after decay) is compared against the tiers when `opt_into_insurance` runs.

- The highest tier whose `min_reputation` is less than or equal to the merchant's effective reputation applies.
- If no tier qualifies, or no tiers are set, `premium_bps` from `InsuranceConfig` applies.
- Passing an empty list clears the tiers.
- Each `premium_bps` must be in `0..=10000`; `min_reputation` values must be unique.

Tiers are stored under `ConfigKey::InsurancePremiumTiers` as `Vec<(u32, i128)>`.

### Premium and claim calculation

When `opt_into_insurance` is called, the premium rate is the tier rate (or `config.premium_bps` as a fallback) and the premium is calculated as:

```rust
let premium = (escrow.amount * premium_bps) / 10000;
```

An `InsurancePremiumCharged { escrow_id, token, premium_bps, premium }` event is published whenever a non-zero premium is charged.

If the premium is non-zero, the escrow amount is reduced by that premium before the balance is added to the token-specific pool:

```rust
escrow.amount -= premium;
pool.balance += premium;
pool.total_premiums_collected += premium;
```

`file_insurance_claim` computes the maximum coverage for the escrow as:

```rust
let max_coverage = (escrow.amount * config.max_coverage_bps) / 10000;
```

The submitted `amount` must be less than or equal to `max_coverage`; otherwise the function reverts with `Error::Basic(BasicError::Unauthorized)`.

### Claim window

The claim window is a separate per-contract setting, stored under `ConfigKey::InsuranceClaimWindow`, rather than a field on `InsuranceConfig`. Keeping it separate means existing `InsuranceConfig` values remain readable and, when no window has been set, claims have no deadline.

| Parameter | Type | Unit | Meaning |
| :----- | :--- | :--- | :------- |
| `claim_window_seconds` | `u64` | seconds | How long after an escrow is closed (resolved or cancelled) claims may still be filed. `0` removes the deadline. |

The close time is recorded for each escrow when it moves to `Resolved` or `Cancelled`. Escrows closed before this was recorded fall back to `last_activity_at`. A claim filed after `closed_at + claim_window_seconds` reverts with `Error::Basic(BasicError::ClaimWindowClosed)`. The deadline itself is still valid.

### Function reference

| Function | Signature | Auth | Requirements | Errors |
| :-------- | :-------- | :--- | :----------- | :----- |
| `set_insurance_config` | `set_insurance_config(env: Env, admin: Address, config: InsuranceConfig) -> Result<(), Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; contract must not be paused | `Error::Basic(BasicError::Unauthorized)` when the signer is not an admin; `Error::Basic(BasicError::ContractPaused)` when paused |
| `set_insurance_premium_tiers` | `set_insurance_premium_tiers(env: Env, admin: Address, tiers: Vec<(u32, i128)>) -> Result<(), Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; contract must not be paused; each `premium_bps` in `0..=10000`; `min_reputation` values unique | `Error::Basic(BasicError::NotAnAdmin)` when the signer is not an admin; `Error::Basic(BasicError::ContractPaused)` when paused; `Error::Basic(BasicError::InvalidBps)` when a tier rate is out of range; `Error::Basic(BasicError::InvalidInsuranceTiers)` (code `116`) on duplicate thresholds |
| `get_insurance_pool` | `get_insurance_pool(env: Env, token: Address) -> InsurancePool` | None | Reads the pool for a token; returns a zeroed default if no pool exists | None (`panic` only if storage is structurally invalid) |
| `opt_into_insurance` | `opt_into_insurance(env: Env, escrow_id: u64) -> Result<(), Error>` | None | `InsuranceConfig` must exist and `enabled` must be `true`; the escrow must be in `EscrowStatus::Locked` | `Error::Basic(BasicError::Unauthorized)` when insurance is disabled or config is missing; `Error::Escrow(EscrowError::InvalidStatus)` when the escrow is not `Locked` |
| `set_insurance_claim_window` | `set_insurance_claim_window(env: Env, admin: Address, claim_window_seconds: u64) -> Result<(), Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; contract must not be paused | `Error::Basic(BasicError::Unauthorized)` when the signer is not an admin; `Error::Basic(BasicError::ContractPaused)` when paused |
| `get_insurance_claim_deadline` | `get_insurance_claim_deadline(env: Env, escrow_id: u64) -> Option<u64>` | None | Returns `closed_at + claim_window_seconds` as a ledger timestamp. Returns `None` when no window is set, the escrow does not exist, or the escrow is not `Resolved` or `Cancelled` | None (`None` is returned instead of an error) |
| `file_insurance_claim` | `file_insurance_claim(env: Env, admin: Address, escrow_id: u64, amount: i128) -> Result<u64, Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; escrow status must be `Resolved` or `Cancelled`; the claim window, if set, must not have closed; `amount <= max_coverage` | `Error::Basic(BasicError::Unauthorized)` for non-admins, missing config, or over-coverage claims; `Error::Escrow(EscrowError::InvalidStatus)` when the escrow is neither `Resolved` nor `Cancelled`; `Error::Basic(BasicError::ClaimWindowClosed)` when the claim is filed after the deadline |
| `approve_claim` | `approve_claim(env: Env, admin: Address, claim_id: u64) -> Result<(), Error>` | `admin.require_auth()` | Claim must exist and not already be approved; pool must hold enough balance | `Error::Escrow(EscrowError::NotFound)` if the claim does not exist; `Error::Escrow(EscrowError::AlreadyProcessed)` if already approved; `Error::Escrow(EscrowError::InvalidStatus)` if the pool balance is insufficient |

### Insurance lifecycle

1. An admin sets the policy with `set_insurance_config`.
2. Any caller can invoke `opt_into_insurance` on a `Locked` escrow. The premium rate comes from the merchant's reputation tier (or `premium_bps` when no tier applies). The escrow amount is reduced by the computed premium, the premium is added to the token pool, and `InsurancePremiumCharged` is emitted.
3. After the escrow is resolved or cancelled, an admin can file a claim with `file_insurance_claim` and a claim amount up to the configured `max_coverage_bps` share.
4. An admin can then approve the claim with `approve_claim`, which transfers funds from the insurance pool to the original customer (`claim.claimant`) and marks the claim as paid.
5. Pool balances change in two directions: premium collection increases `balance` and `total_premiums_collected`, while approved payouts reduce `balance` and increase `total_claims_paid`.
6. If a claim window is set with `set_insurance_claim_window`, claims must be filed within `claim_window_seconds` of the escrow closing. `get_insurance_claim_deadline` returns the cutoff.

### Events

| Event | Topic | Fields | When |
| :---- | :---- | :----- | :--- |
| `InsuranceClaimWindowUpdated` | `insurance_claim_window_updated` | `claim_window_seconds`, `admin` | `set_insurance_claim_window` succeeds |

Other insurance functions emit no events.

### Insurance fee share (issue #991)

Part of each escrow fee the contract retains can also fund the insurance pool, so claims are not paid only from premiums. The share is a platform-wide setting that applies per token.

| Function | Signature | Auth | Requirements | Errors |
| :-------- | :-------- | :--- | :----------- | :----- |
| `set_insurance_fee_share_bps` | `set_insurance_fee_share_bps(env: Env, admin: Address, bps: i128) -> Result<(), Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; contract must not be paused. `bps` is the share in basis points (`10000` equals `100%`); it defaults to `0` (no share). | `Error::Basic(BasicError::NotAnAdmin)` when the signer is not an admin; `Error::Basic(BasicError::InvalidBps)` when `bps` is outside `0..=10000`; `Error::Basic(BasicError::ContractPaused)` when paused |
| `get_insurance_fee_share_bps` | `get_insurance_fee_share_bps(env: Env) -> i128` | None | None | None. Returns `0` if never set. |

When an escrow fee is retained by the contract (its `fee_recipient` is the contract address), the fee is split at release:

```rust
let insurance_share = (fee_amount * insurance_fee_share_bps) / 10000;
pool.balance += insurance_share;                        // get_insurance_pool(token).balance
accumulated_fees += fee_amount - insurance_share;       // get_accumulated_escrow_fees(token)
```

Only the `accumulated_fees` part is withdrawable: `withdraw_escrow_fees` reads and zeroes that balance only, so the insurance share can be paid out only through `approve_claim`. The split is applied to the fee at every release path that retains a fee. The insurance share is not counted in `total_premiums_collected`. Fees sent directly to an external `fee_recipient` are not split.

Changing the share does not affect fees already accumulated or already credited to the pool.

| Event | Fields | Emitted by |
| :---- | :----- | :--------- |
| `InsuranceFeeShareUpdated` | `bps: i128`, `admin: Address` | `set_insurance_fee_share_bps` |

---

## Watchdog

Watchdog is a release safeguard for inactive escrows. It detects a stale, unresponsive escrow and allows a release to proceed if the escrow has been inactive long enough and the watchdog policy is enabled.

### `WatchdogConfig`

`WatchdogConfig` is stored under `ConfigKey::WatchdogConfig`.

| Field | Type | Unit | Meaning |
| :----- | :--- | :--- | :------- |
| `inactivity_release_seconds` | `u64` | seconds | Inactivity threshold before the watchdog can trigger a release. |
| `enabled` | `bool` | n/a | Enables the watchdog feature. |
| `favor_customer_on_release` | `bool` | n/a | If `true`, the escrow resolves in favor of the customer; otherwise the funds are released to the merchant. |

`is_watchdog_eligible` checks inactivity using:

```rust
let now = env.ledger().timestamp();
if now < escrow.release_timestamp + config.inactivity_release_seconds {
    return false;
}
```

An escrow is eligible only if the watchdog is enabled, the escrow still exists, the escrow is `EscrowStatus::Locked`, and the ledger time is at least `release_timestamp + inactivity_release_seconds`.

### Function reference

| Function | Signature | Auth | Requirements | Errors |
| :-------- | :-------- | :--- | :----------- | :----- |
| `set_watchdog_config` | `set_watchdog_config(env: Env, admin: Address, config: WatchdogConfig) -> Result<(), Error>` | `admin.require_auth()` | Caller must be in the multisig admin set; contract must not be paused | `Error::Basic(BasicError::Unauthorized)` when the signer is not an admin; `Error::Basic(BasicError::ContractPaused)` when paused |
| `get_watchdog_config` | `get_watchdog_config(env: Env) -> WatchdogConfig` | None | Reads the current watchdog policy; returns the default if no config has been saved | None (`panic` only if storage is structurally invalid) |
| `is_watchdog_eligible` | `is_watchdog_eligible(env: Env, escrow_id: u64) -> bool` | None | The watchdog must be enabled and the escrow must exist, be `Locked`, and exceed the inactivity threshold | No error return; it returns `false` when the escrow is missing, not locked, disabled, or still within the inactivity window |
| `trigger_watchdog_release` | `trigger_watchdog_release(env: Env, escrow_id: u64) -> Result<(), Error>` | None | `is_watchdog_eligible` must be `true`; escrow is updated and funds are transferred to either the customer or merchant | `Error::Action(ActionError::NotReady)` when the escrow is not yet eligible; `Error::Basic(BasicError::ContractPaused)` when paused |

### Watchdog release behavior

- `inactivity_release_seconds` is the inactivity window measured in seconds.
- Eligibility is evaluated against `escrow.release_timestamp`, not the original creation time.
- The call is not restricted to admin addresses; any caller can trigger the release once the escrow meets the inactivity requirement.
- If `favor_customer_on_release` is `true`, the escrow status is set to `EscrowStatus::Resolved` and the escrow is released to the customer.
- Otherwise, the escrow status is set to `EscrowStatus::Released` and the funds are transferred to the merchant.
- The contract emits a `WatchdogReleaseTriggered` event with:
  - `escrow_id`
  - `released_to`
  - `triggered_by: env.current_contract_address()`

---

## Batch Release

The contract supports releasing multiple escrows in a single call via `batch_release_escrows`. This is useful for merchants or admins managing high volumes of transactions.

### Size Limits

To ensure transaction sizes remain within Soroban gas and resource limits, there is a hard limit of **20 escrows** per batch release request. Attempting to pass more than 20 IDs will revert the entire transaction with a `BatchReleaseSizeLimitExceeded` error.

### Partial-Failure Semantics

Batch releases are designed with partial-failure semantics: **one bad escrow does not revert the entire call**. If an escrow in the batch fails to release (e.g., due to it not being releasable yet, invalid status, or not found), the failure is recorded and the loop continues to the next escrow.

The function returns a structure containing:

- `succeeded`: A list of escrow IDs that were successfully released.
- `failed`: A list of escrow IDs that failed to release.
- `errors`: A list of error codes corresponding to each failure, allowing callers to programmatically handle or retry specific failures.

This approach guarantees that valid escrows are processed even if the batch contains invalid or un-releasable ones.

---

## Verification

The escrow contract provides a dedicated State Verification Interface and access-control verification mechanisms. These allow external contracts, off-chain integrators, and internal methods to verify escrow status, validate participant identities, verify observer access windows, and validate cryptographic evidence proofs.

### Verifier Roles

1. **Public & External Verifiers (Read-Only)**:
   - External contracts, cross-contract callers, client dApps, and indexers can verify escrow states and participant roles without requiring authentication or gas-intensive authorizations.
   - Used to verify state preconditions (e.g., confirming funds are `Released` before fulfilling an off-chain order, or ensuring an address is a registered participant before initiating a multi-party flow).

2. **Internal Contract Verifier (Guards & Access Control)**:
   - The contract internally executes verification checks before performing state modifications or exposing sensitive data:
     - **Escrow Inspection Guard (`get_escrow_details`)**: Verifies that the caller is either the `customer`, the `merchant`, or an active observer with valid access (`verify_observer_access`).
     - **Observer Management Guard (`add_observer` / `remove_observer`)**: Verifies that the granter is either an escrow participant (`verify_escrow_participant`) or a multisig admin.
     - **Dispute Evidence Verifier (`submit_evidence_with_proof`)**: Verifies cryptographic Keccak-256 Merkle proofs against pre-committed roots.
     - **Release Protection Guard (`release_escrow`)**: Verifies that the caller is an authorized admin or trusted bridge and rejects callers holding observer roles.

### Verification Functions and Inputs

| Function                     | Inputs                                                                                              | Return Type                         | Description                                                                                                                                             |
| :--------------------------- | :-------------------------------------------------------------------------------------------------- | :---------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `is_escrow_released`         | `escrow_id: u64`                                                                                    | `bool`                              | Returns `true` if the escrow exists and its status is `Released`. Returns `false` for non-existent IDs or unreleased escrows.                           |
| `is_escrow_disputed`         | `escrow_id: u64`                                                                                    | `bool`                              | Returns `true` if the escrow exists and its status is `Disputed`. Returns `false` for non-existent IDs or non-disputed escrows.                         |
| `get_escrow_status`          | `escrow_id: u64`                                                                                    | `Result<EscrowStatus, Error>`       | Returns the exact `EscrowStatus` (`Locked`, `Released`, `Disputed`, `Resolved`, etc.) or `EscrowNotFound` if not found.                                 |
| `get_escrow_parties`         | `escrow_id: u64`                                                                                    | `Result<(Address, Address), Error>` | Returns the `(customer, merchant)` tuple or `EscrowNotFound`.                                                                                           |
| `get_escrow_amount`          | `escrow_id: u64`                                                                                    | `Result<i128, Error>`               | Returns the locked token amount or `EscrowNotFound`.                                                                                                    |
| `verify_escrow_participant`  | `escrow_id: u64`, `address: Address`                                                                | `bool`                              | Returns `true` if `address` matches either `escrow.customer` or `escrow.merchant`. Returns `false` for non-existent IDs or non-matching addresses.      |
| `verify_observer_access`     | `escrow_id: u64`, `observer: Address`                                                               | `bool`                              | Returns `true` if `observer` has an active grant where `now < expires_at`. Returns `false` if unassigned or expired.                                    |
| `get_escrow_details`         | `caller: Address`, `escrow_id: u64`                                                                 | `Result<Escrow, Error>`             | Requires `caller.require_auth()`. Returns full `Escrow` struct if caller passes participant or observer verification; returns `Unauthorized` otherwise. |
| `submit_evidence_with_proof` | `caller: Address`, `escrow_id: u64`, `evidence: Bytes`, `proof: Vec<BytesN<32>>`, `leaf_index: u32` | `Result<(), Error>`                 | Verifies `keccak256(evidence)` against committed Merkle root using proof and leaf index. Returns `InvalidMerkleProof` if verification fails.            |

### State Effects: Passed vs. Failed Verification

- **Read-Only Verification (`is_escrow_released`, `is_escrow_disputed`, `verify_escrow_participant`, `verify_observer_access`)**:
  - **Passed (`true`)**: Indicates the condition is satisfied. No contract state or storage is altered.
  - **Failed (`false`)**: Indicates the condition is not satisfied (e.g., escrow does not exist, status does not match, or address is not a participant). No state is modified and no error is thrown.
- **State Query Verification (`get_escrow_status`, `get_escrow_parties`, `get_escrow_amount`)**:
  - **Passed (`Ok(value)`)**: Returns requested escrow metadata. No state mutations occur.
  - **Failed (`Err(EscrowError::NotFound)`)**: Operation returns a not-found error without modifying contract state.
- **Access Control Verification (`get_escrow_details`, `add_observer`, `remove_observer`)**:
  - **Passed**: The caller is authorized to view sensitive escrow records or grant/revoke observer roles.
  - **Failed**: Fails with `Error::Basic(BasicError::Unauthorized)` or `Error::Basic(BasicError::NotAnAdmin)`. Transaction reverts with zero state mutations.
- **Observer Expiry Verification**:
  - `verify_observer_access` automatically begins returning `false` once `env.ledger().timestamp() >= observer.expires_at`.
  - Expired observer entries remain stored in historical observer records (`get_observers`) but lose read access to `get_escrow_details` immediately without requiring an on-chain cleanup transaction.
- **Merkle Proof Evidence Verification**:
  - **Passed**: Evidence entry is validated against `EvidenceCommitment.merkle_root` and recorded on-chain in dispute history.
  - **Failed**: Reverts with `Error::Basic(BasicError::InvalidMerkleProof)`. No evidence is stored and no event is emitted.

---

## Conditional Escrows

Conditional escrows allow funds to be locked and released based on the evaluation of an on-chain condition.

### Creating a Conditional Escrow

```
create_conditional_escrow(customer, merchant, token, amount, condition) -> escrow_id
```

- Any address can create a conditional escrow (the caller must be the `customer`).
- `condition` is an `OnChainCondition` struct that specifies:
  - `contract_address`: The external contract to query.
  - `state_key`: The 32-byte key passed to the external contract.
  - `expected_value`: The expected byte array to match.

### Evaluation and Release

Any party can trigger the evaluation of a conditional escrow once it is in a `Locked` state:

```
evaluate_and_release(escrow_id) -> bool
```

- The contract invokes `get_state(state_key)` on the configured `contract_address`.
- If the returned state matches `expected_value`, the condition is met (`true`), funds are transferred to the merchant (minus any fees), and the escrow status transitions to `Released`.
- If it does not match, the condition is not met (`false`), and the funds remain locked.
- **Important**: Evaluation happens exactly once. If called again after evaluation, the function reverts with `ActionError::ConditionAlreadyEvaluated`.
- The evaluation result is stored permanently in the `ConditionalEscrow` record, which can be retrieved using:

```
get_conditional_escrow(escrow_id) -> ConditionalEscrow
```

---

## Oracle Conditions

Oracle conditions allow an existing `Locked` escrow to be resolved automatically based on external price feeds when a dispute arises.

### Expected Oracle Interface

The escrow contract expects the configured oracle at `oracle_address` to expose a `get_price` function:

```rust
// Expected function signature
fn get_price(env: Env, price_feed_id: BytesN<32>) -> OraclePriceData;

// Expected return type
pub struct OraclePriceData {
    pub price: i128,
    pub timestamp: u64,
}
```

### Attaching an Oracle Condition

Only a multisig admin can attach an oracle condition to a locked escrow:

```
attach_oracle_condition(admin, escrow_id, condition) -> ()
```

- `condition` is an `OracleCondition` containing:
  - `oracle`: Configuration containing `oracle_address`, `price_feed_id`, and `staleness_threshold`.
  - `target_price`: The threshold price for comparison.
  - `comparison`: How to compare the oracle price to the target (`GreaterThan`, `LessThan`, `GreaterThanOrEqual`, `LessThanOrEqual`).
  - `release_to_merchant_if_met`: Boolean flag determining who wins the dispute if the condition is met.

The attached condition can be retrieved via:

```
get_oracle_condition(escrow_id) -> OracleCondition
```

### Auto-Resolving Disputes

When an escrow with an attached oracle condition enters the `Disputed` status, any party can trigger auto-resolution:

```
auto_resolve_with_oracle(escrow_id) -> ()
```

- **Failure Modes:**
  - **Not Disputed:** Reverts with `ActionError::NotDisputed` if the escrow is not in the `Disputed` state.
  - **Oracle Unavailable:** If the `oracle_address` is unavailable or fails, the transaction reverts via standard Soroban host errors.
  - **Stale Data:** Reverts with `EscrowError::InvalidStatus` if `now - timestamp > staleness_threshold`.
- If the data is fresh, the price is evaluated against `target_price` using the `comparison` operator.
- The dispute is resolved in favor of the merchant if the condition evaluation matches `release_to_merchant_if_met`, otherwise it resolves in favor of the customer.

### Auto-Resolution Flow

```mermaid
sequenceDiagram
    participant User
    participant EscrowContract
    participant OracleContract
    
    User->>EscrowContract: auto_resolve_with_oracle(escrow_id)
    activate EscrowContract
    
    EscrowContract->>EscrowContract: Check escrow status is Disputed
    EscrowContract->>OracleContract: get_price(price_feed_id)
    activate OracleContract
    OracleContract-->>EscrowContract: OraclePriceData { price, timestamp }
    deactivate OracleContract
    
    EscrowContract->>EscrowContract: Verify now - timestamp <= staleness_threshold
    
    alt is stale
        EscrowContract-->>User: Revert (InvalidStatus)
    else is fresh
        EscrowContract->>EscrowContract: Evaluate price vs target_price
        EscrowContract->>EscrowContract: Determine winner based on release_to_merchant_if_met
        EscrowContract->>EscrowContract: internal_resolve_dispute(winner)
        EscrowContract-->>User: Ok(())
    end
    
    deactivate EscrowContract
```

---
## Admin Succession

Succession lets the current multisig admin set hand control of the contract to a new admin address after a time delay, without requiring the successor to already be part of the multisig.

### Designating a Successor

Any existing admin can designate a successor:

```
designate_successor(admin, successor, delay_seconds) -> ()
```

- `admin` must be a current member of the multisig admin set (enforced via `require_auth` and an admin-list check)
- `successor` cannot be the zero address (`InvalidAddress`) and cannot be the same address as `admin` (`SameBeneficiary`)
- Only one pending (non-activated) succession plan may exist at a time — designating while a plan is already pending returns `SuccessionPlanExists`
- The plan becomes activatable at `activatable_after = now + delay_seconds`

### Activating Succession

Once the delay has elapsed, the designated successor — not the original admin — activates the plan themselves:

```
activate_succession(successor) -> ()
```

- Must be called and authorized by the `successor` address named in the plan; any other caller gets `Unauthorized`
- Fails with `NotReady` if called before `activatable_after`
- Fails with `AlreadyProcessed` if the plan was already activated
- On success, the successor is added to the multisig admin set (if not already present) and the plan is marked `activated`

### Revoking a Pending Succession

Any current admin (not only the one who designated it) can revoke a plan before it activates:

```
revoke_succession(admin) -> ()
```

- `admin` must be a current multisig admin
- Fails with `AlreadyProcessed` if the plan has already been activated — an activated succession cannot be undone by revocation
- Removes the stored plan entirely, allowing a new one to be designated

### Interaction with Disputes

Succession only adds a new address to the multisig admin set — it does not read, lock, or modify any escrow, dispute, or appeal state. Designating, activating, or revoking a succession plan has no effect on disputes that are in flight, and an in-flight dispute has no effect on succession: the two are independent. The newly added admin can act on future admin-gated calls (e.g. `resolve_dispute`, `set_batch_limit`) once activated, exactly like any other admin.

### Queries

| Function                | Returns                                                                       |
| ----------------------- | ----------------------------------------------------------------------------- |
| `get_succession_plan()` | `Option<SuccessionPlan>` — the current pending or last-activated plan, if any |

---

## Sub-Accounts

Sub-accounts allow a merchant to split a single escrow into smaller, independently releasable allocations. Each sub-account represents a designated portion of the parent escrow's funds that can be released to the merchant on its own schedule, without requiring the entire escrow to be released at once.

### What a Sub-Account Represents

A sub-account is a child record of an existing escrow. It holds:

- An **amount** — the portion of the parent escrow's funds allocated to this sub-account
- A **label hash** — a 32-byte identifier for off-chain categorisation (e.g. milestone ID, deliverable reference)
- A **released** flag — whether funds have been transferred to the merchant
- An optional **fee override** — a per-sub-account fee in basis points that overrides the parent escrow's fee

Sub-accounts do **not** store a customer or merchant address directly. The merchant is inherited from the parent escrow at call time. The customer has no role in sub-account operations; all customer interaction happens at the parent escrow level.

### Creating a Sub-Account

Only the **merchant** of the parent escrow can create sub-accounts:

```
create_sub_account(merchant, escrow_id, label_hash, amount, fee_bps_override) -> sub_id
```

- `merchant` must be the same address stored on the parent escrow (enforced via `require_auth` and address check)
- The combined allocation of all sub-accounts (including the new one) must not exceed the parent escrow's locked amount — creating a sub-account that would over-allocate returns `SubAccountFundingExceedsEscrow`
- `fee_bps_override` is optional: `None` inherits the parent escrow's fee; `Some(0)` means zero fees on this sub-account; `Some(1000)` means a 10% fee
- Sub-accounts are assigned sequential IDs per escrow (starting at 1) and **cannot be deleted** once created

### Funding a Sub-Account

After creation, a sub-account's allocation can be increased:

```
fund_sub_account(funder, escrow_id, sub_id, amount)
```

- Any address can fund a sub-account (the `funder` must authorize the call)
- The total allocation across all sub-accounts is re-validated against the parent escrow amount on every funding call
- Returns `SubAccountFundingExceedsEscrow` if the increase would exceed the parent escrow

### Releasing a Sub-Account

Only the **admin** can release a sub-account:

```
release_sub_account(admin, escrow_id, sub_id)
```

- Transfers funds from the sub-account to the merchant, minus any applicable fee
- The effective fee is resolved as: `sub.fee_bps_override.unwrap_or(parent_escrow.fee_bps)`
- The fee portion is sent to the configured `fee_recipient`; the remainder goes to the merchant
- After release, `sub.released` is set to `true` — a released sub-account **cannot be released again** (`SubAccountAlreadyReleased`)

### Parent Escrow Release Guard

The parent escrow **cannot be released** while any sub-account remains unreleased. The `release_escrow` function checks all sub-accounts and returns `InvalidStatus` if any sub-account has `released == false`.

This enforces the invariant that all sub-accounts must be individually resolved before the parent escrow can be fully released. The typical workflow is:

1. Create escrow with locked funds
2. Create sub-accounts for each milestone/deliverable
3. Admin releases each sub-account as milestones are completed
4. Once all sub-accounts are released, the parent escrow can be released (if any remainder exists)

### Fee Override

Each sub-account can override the parent escrow's fee independently:

```
set_sub_account_fee_override(merchant, escrow_id, sub_id, fee_bps_override)
```

- Only the escrow's merchant can call this
- The sub-account must not already be released
- `fee_bps_override` can be `None` (inherit parent fee) or `Some(value)` (use `value` as the fee in basis points)

### Queries

| Function                             | Returns                                      |
| ------------------------------------ | -------------------------------------------- |
| `get_sub_account(escrow_id, sub_id)` | `Option<EscrowSubAccount>` — a single record |
| `list_sub_accounts(escrow_id)`       | `Vec<EscrowSubAccount>` — all sub-accounts   |

### Error Codes

| Error                            | Code | Meaning                                                                |
| -------------------------------- | ---- | ---------------------------------------------------------------------- |
| `SubAccountNotFound`             | 214  | No sub-account exists for the given escrow/sub ID pair                 |
| `SubAccountAlreadyReleased`      | 215  | Attempted to release or modify a sub-account that was already released |
| `SubAccountFundingExceedsEscrow` | 216  | Total sub-account allocations would exceed the parent escrow amount    |

---

## Clawback

Clawback is an admin-only emergency fund-recovery mechanism. When normal resolution paths — release, dispute arbitration, or expiry refund — are unavailable due to fraud, compliance requirements, or an irrecoverable deadlock, a multisig admin can forcibly recover the full escrow balance.

### Three-phase lifecycle

**1. Initiate**

```
initiate_clawback(admin, escrow_id, reason_hash, delay_seconds) -> request_id
```

- `admin` must be a registered multisig admin.
- `reason_hash` is a 32-byte hash of an off-chain justification document. The contract stores only the hash; the document itself lives off-chain, providing an audit trail without bloating on-chain state.
- `delay_seconds` must be at least **86,400 seconds (24 hours)**. This mandatory window gives all parties time to contest the action or seek remediation before funds move.
- Only one active clawback request may exist per escrow at a time. A second initiation while an active request exists returns `AlreadyProcessed`.
- On success, a `ClawbackRequest` is stored and the `request_id` is returned.

**2. Execute**

```
execute_clawback(admin, request_id) -> ()
```

- Can only be called after `execute_after` timestamp has elapsed. Calling before this returns `ActionError::NotReady`.
- Transfers the **full escrow amount** from the contract to the **admin's address** (not to the customer or merchant). Clawback is an administrative recovery, not a standard refund.
- Sets the escrow status to `Resolved` and marks the request as executed.

**3. Cancel**

```
cancel_clawback(admin, request_id) -> ()
```

- Any admin can cancel an active request at any time before execution.
- Cancellation is permanent — a cancelled request cannot be re-activated. A fresh initiation is required to restart the process.
- No funds move; the escrow remains in its prior state.

### Querying a request

```
get_clawback_request(request_id) -> Option<ClawbackRequest>
```

Returns the full `ClawbackRequest` record including `escrow_id`, `initiated_by`, `reason_hash`, `execute_after`, and the `executed` / `cancelled` flags.

### Error reference

| Error                                | Cause                                                                                            |
| ------------------------------------ | ------------------------------------------------------------------------------------------------ |
| `BasicError::NotAnAdmin`             | Caller is not in the multisig admin set                                                          |
| `EscrowError::ClawbackDelayTooShort` | `delay_seconds < 86,400`                                                                         |
| `EscrowError::NotFound`              | Target escrow does not exist                                                                     |
| `EscrowError::AlreadyProcessed`      | A live request already exists for this escrow (on initiate), or the request was already executed |
| `EscrowError::InvalidStatus`         | Request was already cancelled (on execute)                                                       |
| `ActionError::NotReady`              | Execution attempted before `execute_after` timestamp                                             |
| `BasicError::Unauthorized`           | `request_id` not found in storage                                                                |

---

## Recurring Escrows (Templates)

`create_escrow_from_template(customer, template_id) -> escrow_id` creates one escrow from a reusable `EscrowTemplate` (`template_id, owner, token, amount, release_delay_seconds, description, created_at, active, version`, set up via `create_template` and turned off via `deactivate_template`). Retainer-style agreements that need a fresh escrow every period build on top of this with a recurring schedule.

### Updating a template

```
update_template(owner, template_id, amount, release_delay_seconds, description) -> ()
```

- `owner` must authorize and must be the template's `owner`.
- Replaces `amount`, `release_delay_seconds` and `description`, and increments `version` (a new template starts at `version = 1`). `template_id`, `owner`, `token`, `created_at` and `active` are unchanged.
- Escrows already created from the template keep the values they were created with. Recurring schedules read the template on every trigger, so they use the new values from their next trigger onwards.
- `EscrowError::TemplateNotFound` — no template with this id.
- `BasicError::Unauthorized` — `owner` is not the template owner.
- `EscrowError::TemplateInactive` — the template was deactivated (deactivated templates cannot be updated).
- `EscrowError::InvalidTemplateParams` (`349`) — `amount` is not positive.
- Emits `TemplateUpdated { template_id, owner, version }` (topic `template_updated`).

### Creating a schedule

```
create_recurring_escrow_schedule(customer, template_id, interval, count) -> schedule_id
```

- `customer` must authorize; they fund every escrow the schedule goes on to create.
- `template_id` must reference an existing, active template (`EscrowError::TemplateNotFound` / `TemplateInactive` otherwise).
- `interval` (seconds between escrows) and `count` (total number of escrows the schedule will create) must both be non-zero (`EscrowError::InvalidRecurringScheduleParams` otherwise).
- Stores a `RecurringEscrowSchedule { schedule_id, customer, template_id, interval, total_count, created_count: 0, next_due_at, active: true, paused_at: None }` with `next_due_at = now + interval` — the schedule governs escrows *after* this call, it does not create one itself.
- Emits `RecurringEscrowScheduleCreated { schedule_id, customer, template_id, next_due_at }` (topic `recurring_escrow_created`).

### Triggering the next escrow

```
trigger_next_recurring_escrow(schedule_id) -> escrow_id
```

Permissionless — anyone may call this once the next escrow is due; the customer's own authorization still has to be present in the submitted transaction for the underlying token transfer, so a non-customer caller needs a pre-signed authorization entry from the customer (the same non-root-authorization pattern used elsewhere in this codebase for permissionless keeper calls).

- `EscrowError::RecurringScheduleNotFound` — no schedule with this id.
- `EscrowError::RecurringScheduleInactive` — the schedule was cancelled via `cancel_recurring_escrow_schedule`.
- `EscrowError::RecurringSchedulePaused` (`350`) — the schedule is paused via `pause_recurring_escrow_schedule`; resume it first.
- `EscrowError::RecurringScheduleComplete` — `created_count` already reached `total_count`.
- `EscrowError::TemplateNotFound` / `TemplateInactive` — the underlying template has since been removed or deactivated. This is re-checked fresh on every call rather than cached on the schedule (returning an error rolls back any storage writes made during the call, so a flag can't be persisted on this path) — since there is no way to reactivate a template once deactivated, re-checking it has the same effect: the schedule is permanently stopped from here on.
- `ActionError::NotReady` — called before `next_due_at`.
- On success: creates an escrow from the template exactly like `create_escrow_from_template` does, increments `created_count`, and advances `next_due_at` by `interval`. Emits `RecurringEscrowTriggered { schedule_id, escrow_id, created_count, next_due_at }`.

### Cancelling a schedule

```
cancel_recurring_escrow_schedule(customer, schedule_id) -> ()
```

- `customer` must authorize and must match the schedule's `customer` (`BasicError::Unauthorized` otherwise).
- `EscrowError::RecurringScheduleNotFound` if the schedule does not exist.
- Marks the schedule inactive; a subsequent `trigger_next_recurring_escrow` call fails with `RecurringScheduleInactive`. Calling it again on an already-inactive schedule succeeds as a no-op.
- Emits `RecurringEscrowScheduleCancelled { schedule_id }` (topic `recurring_escrow_cancelled`).

### Pausing a schedule

```
pause_recurring_escrow_schedule(customer, schedule_id) -> ()
```

- `customer` must authorize and must match the schedule's `customer` (`BasicError::Unauthorized` otherwise).
- `EscrowError::RecurringScheduleNotFound` if the schedule does not exist.
- `EscrowError::RecurringScheduleInactive` if the schedule was cancelled.
- `EscrowError::RecurringSchedulePaused` (`350`) if the schedule is already paused.
- Sets `paused_at` to the current ledger timestamp. While paused, `trigger_next_recurring_escrow` fails with `RecurringSchedulePaused`.
- Emits `RecurringEscrowSchedulePaused { schedule_id, paused_at }` (topic `recurring_escrow_paused`).

### Resuming a schedule

```
resume_recurring_escrow_schedule(customer, schedule_id) -> ()
```

- `customer` must authorize and must match the schedule's `customer` (`BasicError::Unauthorized` otherwise).
- `EscrowError::RecurringScheduleNotFound` if the schedule does not exist.
- `EscrowError::RecurringScheduleInactive` if the schedule was cancelled.
- `EscrowError::RecurringScheduleNotPaused` (`351`) if the schedule is not paused.
- Moves `next_due_at` forward by the paused duration (`now - paused_at`), clears `paused_at`, so the remaining time until the next escrow is unchanged by the pause.
- Emits `RecurringEscrowScheduleResumed { schedule_id, paused_duration, next_due_at }` (topic `recurring_escrow_resumed`).

### Querying a schedule

```
get_recurring_escrow_schedule(schedule_id) -> Option<RecurringEscrowSchedule>
```

Returns the full schedule record, or `None` if it does not exist.

---

## Escrow Hierarchy

The hierarchy feature lets a single parent escrow own a tree of child escrows. This models complex multi-party or multi-milestone structures — for example, a master contract that has separate sub-agreements for each deliverable — where the top-level payment must not settle until every downstream obligation is resolved.

### How the tree is structured

Each escrow can optionally be a node in a hierarchy. Nodes are represented by `EscrowHierarchyNode`:

| Field       | Type          | Description                                       |
| ----------- | ------------- | ------------------------------------------------- |
| `escrow_id` | `u64`         | The escrow this node describes                    |
| `parent_id` | `Option<u64>` | `None` for root nodes; `Some(id)` for child nodes |
| `children`  | `Vec<u64>`    | Direct child escrow IDs                           |
| `depth`     | `u32`         | Distance from the root; root = `0`, max = `3`     |

The maximum supported depth is **3**, meaning the tree can have four tiers: root (depth 0), children (depth 1), grandchildren (depth 2), and great-grandchildren (depth 3). Attempting to add a node at depth 4 returns `MaxHierarchyDepth`.

### Creating child escrows

Child escrows are created by an admin, not by the customer or merchant:

```
create_child_escrow(admin, parent_id, amount, token, customer, merchant) -> child_id
```

- `admin` must be a registered multisig admin.
- `parent_id` must refer to an existing escrow. A missing parent returns `ParentEscrowNotFound`.
- The child **inherits** `release_timestamp`, `min_hold_period`, `expiry_timestamp`, and `auto_refund_on_expiry` from the parent. These cannot be overridden at creation time.
- `customer` and `merchant` on the child are set independently and may differ from the parent's parties, enabling sub-contracts with different counterparties under the same root.
- At creation, the child's `amount` is transferred from the customer's wallet into the contract, the same as a top-level `create_escrow`.
- The parent's children list is updated to include the new child ID, and a `EscrowHierarchyNode` record is created for both the parent and child.

### Release guard

A parent escrow **cannot be released while any of its descendants remain unresolved**. The `release_escrow` function checks the full subtree using a breadth-first traversal:

- Every node in the tree is visited.
- If any child (or grandchild, or deeper) has a status other than `Resolved`, the release is blocked with `EscrowError::ChildrenNotResolved`.
- This check is recursive — grandchildren must be resolved before grandparents can release.

The `can_parent_release(parent_id)` function exposes this check directly, returning `true` if the full subtree is resolved and `false` otherwise. Off-chain services can poll this before attempting a release to avoid failed transactions.

### Inspecting the full tree

```
get_escrow_hierarchy(root_id) -> Vec<EscrowHierarchyNode>
```

Returns all nodes in the subtree rooted at `root_id`, in breadth-first order: root first, then its direct children, then grandchildren, and so on. Returns an empty vector if `root_id` does not exist.

Example — a root with two children, one of which has a grandchild:

```
index 0  →  root          (depth 0, parent: None,       children: [child_1, child_2])
index 1  →  child_1       (depth 1, parent: root,       children: [grandchild_1])
index 2  →  child_2       (depth 1, parent: root,       children: [])
index 3  →  grandchild_1  (depth 2, parent: child_1,    children: [])
```

### Typical workflow

1. Create the root escrow via `create_escrow`.
2. For each sub-deliverable or sub-party, call `create_child_escrow` under the appropriate parent.
3. As sub-deliverables are completed, release each child escrow independently via `release_escrow`.
4. Once all descendants are resolved, the root escrow becomes releasable.

### Error reference

| Error                               | Cause                                                           |
| ----------------------------------- | --------------------------------------------------------------- |
| `BasicError::NotAnAdmin`            | Caller is not a multisig admin                                  |
| `EscrowError::ParentEscrowNotFound` | `parent_id` does not refer to an existing escrow                |
| `EscrowError::MaxHierarchyDepth`    | Adding a child would push a node beyond depth 3                 |
| `EscrowError::ChildrenNotResolved`  | `release_escrow` called on a parent with unresolved descendants |

---

## Swap Flow

Escrow swaps are a controlled token conversion for a locked escrow. They are designed for a merchant or admin to convert an escrow's current `source_token` into a new `target_token` while preserving the escrow's lifecycle and preventing accidental low-value swaps.

### Who can configure and execute a swap

- `configure_escrow_swap(merchant_or_admin, escrow_id, target_token, min_output, oracle)`
  - allowed for the escrow merchant or any current admin
  - the escrow must still be in the `Locked` state
  - the swap config is stored per escrow and can only be executed once
- `execute_escrow_swap(caller, escrow_id)`
  - allowed for the same callers as above
  - checks the previously configured oracle and minimum output threshold
  - updates the escrow token and amount in place after successful execution

### Supported tokens and pricing

- The escrow's source token is the token already stored on the escrow record.
- The target token is arbitrary as long as it is a valid `Address`; the contract does not hard-code a whitelist. In practice, this is used for a configured conversion path such as USDC -> EURC or USDC -> XLM depending on the oracle and target address.
- Pricing is taken from the configured oracle via `get_rate()`, which returns a `1e7` fixed-point value. The contract computes:

```rust
output_amount = (escrow.amount * rate) / 10_000_000;
```

- `min_output_amount` acts as slippage protection. If `output_amount < min_output_amount`, execution reverts with `SwapOutputBelowMinimum` and the escrow is not mutated.
- The swap is not a true on-chain AMM swap; it is a contract-level conversion that updates the escrow's recorded `token` and `amount` to the newly computed value once the oracle output is accepted.

### Execution guarantees

- `SwapAlreadyExecuted` rejects a second execution of the same escrow swap.
- `SwapConfigNotFound` rejects attempts to execute before configuration.
- `Unauthorized` rejects non-merchant, non-admin callers.
- The escrow's status must remain `Locked` during execution; once executed, the change is persisted to storage and the config is marked as executed.

---

## Health Monitoring

The escrow contract exposes a health check for off-chain monitoring and admin review rather than for on-chain settlement. The public surface is `get_escrow_health(escrow_id)` and `get_stale_escrows(limit)`, backed by `set_stale_threshold(...)`.

### What it verifies

`get_escrow_health` classifies a single escrow using the configured thresholds:

- `Disputed` if the escrow status is already in dispute
- `Expired` if `expiry_timestamp != 0` and `now >= expiry_timestamp`
- `NearExpiry` if the escrow is still active but within the configured safety window
- `Stale` if the escrow has been inactive longer than `inactivity_seconds`
- `Healthy` otherwise

The health report also includes:

- `last_activity` — the escrow's last recorded activity timestamp
- `seconds_until_expiry` — the remaining time until expiry, or `None` if the escrow has no expiry

### Intended caller

This is primarily for:

- off-chain monitoring services and indexers
- admin dashboards checking stale or near-expiry escrows
- operational automation that decides whether to escalate or investigate a lock

The contract is intentionally read-only here; health checks do not mutate escrow state or resolve disputes. They are a verification and reporting utility, not an approval or release path.

### Threshold configuration

`set_stale_threshold(admin, config)` stores:

- `inactivity_seconds` — how long an escrow can remain idle before it is considered stale
- `near_expiry_buffer_seconds` — how close to expiry it must be before it is labelled `NearExpiry`

If no threshold has been configured, `get_escrow_health` and `get_stale_escrows` panic with `StaleThresholdNotConfigured`.

---

## Migrations

The escrow contract stores its records under an explicit storage schema version and ships a
three-step, admin-driven migration for upgrading them from version `1` to version `2`:
`begin_migration` → `migrate_escrow` / `migrate_escrow_batch` → `complete_migration`.
Progress and completion are observed with `get_migration_status`.

While a migration is in progress, `create_escrow` returns `ContractPaused`; existing escrows keep
operating normally. See **[docs/ESCROW_MIGRATION.md](../../docs/ESCROW_MIGRATION.md)** for the full
operator runbook — caller permissions, each step's exact semantics, batch-size guidance, and the
`get_migration_status` verification checklist.

---

## Escrow Expiry and Renewal

Escrows can be created with an optional expiry timestamp. When an escrow expires, it transitions to `Cancelled`, and funds are refunded to the customer (minus any configured keeper reward). A separate renewal mechanism allows customers or merchants to extend an escrow's lifetime before it expires, subject to admin-configured constraints.

### Global Expiry Configuration

`set_global_expiry_config(admin, default_expiry_seconds, keeper_reward_bps)` stores a contract-wide policy that governs how expiry behaves.

| Field | Type | Meaning |
| :---- | :--- | :------ |
| `default_expiry_seconds` | `u64` | Informational default for new escrows (not automatically applied; callers supply the concrete `expiry_timestamp` at creation time). |
| `keeper_reward_bps` | `u32` | Share of the platform fee paid to the keeper address that triggers expiry, in basis points. `10000` = 100 %. Must be ≤ 10 000; higher values are rejected with `InvalidBps`. |

`GlobalExpiryConfig` is stored under `ConfigKey::GlobalExpiryConfig`. If it has never been set, `expire_escrow` falls back to a zero-reward config (no keeper reward is paid).

#### Auth

`admin.require_auth()` is called, and `admin` must be in the multisig admin set. The contract must not be paused.

#### Errors

| Error | Code | Condition |
| :---- | :--- | :-------- |
| `BasicError::NotAnAdmin` | `101` | Caller is not in the multisig admin set |
| `BasicError::InvalidBps` | `111` | `keeper_reward_bps > 10000` |
| `BasicError::ContractPaused` | `103` | Contract is globally paused |

---

### Checking Expiry

`is_escrow_expired(escrow_id) -> bool` is a read-only query with no auth requirement.

It returns `false` in any of the following cases:
- The escrow does not exist.
- The escrow's `expiry_timestamp` is `0` (no expiry was configured at creation).
- `ledger_timestamp < expiry_timestamp` (the deadline has not been reached yet).

It returns `true` only when the escrow exists, has a non-zero `expiry_timestamp`, and `ledger_timestamp >= expiry_timestamp`.

This function never mutates state and can be called without authorization.

---

### Triggering Expiry

`expire_escrow(keeper, escrow_id)` processes an expired escrow. Any address can call it; the `keeper` parameter names the address that receives the keeper reward.

#### What it does

1. Validates that the escrow is `Locked` and its `expiry_timestamp` has been reached.
2. Sets the escrow status to `Cancelled`.
3. Computes the keeper reward:

```
platform_fee = escrow.amount * escrow.fee_bps / 10000
keeper_reward = platform_fee * global_config.keeper_reward_bps / 10000
```

4. Transfers `escrow.amount - keeper_reward` back to the customer.
5. If `keeper_reward > 0`, transfers the reward to `keeper` and emits a `KeeperReward` event.
6. Emits `EscrowExpired { escrow_id, refunded_to: customer, amount: customer_refund_amount }`.

#### Keeper reward model

The reward is carved from the **platform fee**, not the principal. An escrow with `fee_bps = 0` produces no platform fee and therefore no keeper reward regardless of `keeper_reward_bps`. The customer always receives at minimum `escrow.amount - platform_fee`.

#### Batch expiry

`expire_escrows_batch(keeper, escrow_ids: Vec<u64>) -> Result<Vec<u64>, Error>` lets a keeper expire several escrows in one call. Each id is processed exactly as `expire_escrow` would process it, with the same keeper reward, refund and events.

- The length of `escrow_ids` must not exceed the configured batch limit (`get_batch_limit`, default `50`, set with `set_batch_limit`). Larger batches fail with `EscrowError::BatchTooLarge` (`221`) before anything is processed.
- Ineligible ids are skipped rather than failing the batch. An id is skipped when it does not exist, is already `Released`, `Resolved` or `Cancelled`, is `Disputed`, or has not reached its expiry. This includes duplicates of an id already expired earlier in the same call.
- Eligibility is checked before any state is written for an id, so a skipped id has no side effects.
- Returns the ids that were expired, in input order.
- Like `expire_escrow`, no admin role is required and the contract must not be paused.

| Error | Code | Condition |
| :---- | :--- | :-------- |
| `EscrowError::BatchTooLarge` | `221` | `escrow_ids.len()` exceeds the batch limit |
| `BasicError::ContractPaused` | `103` | Contract is globally paused |

Events are emitted per expired escrow: `EscrowExpired` for every expired id, and `KeeperReward` when a reward is paid. No separate batch event is emitted.

#### Disputed escrows are blocked

`expire_escrow` returns `EscrowError::InvalidStatus` (code `201`) when the escrow is in `Disputed` state. Active disputes must be resolved or withdrawn before expiry can be triggered.

#### Auth

No admin role is required. Any caller can act as the keeper. The contract must not be paused.

#### Errors

| Error | Code | Condition |
| :---- | :--- | :-------- |
| `EscrowError::NotFound` | `200` | Escrow does not exist |
| `EscrowError::EscrowAlreadyExpired` | `210` | Escrow status is already `Released`, `Resolved`, or `Cancelled` |
| `EscrowError::InvalidStatus` | `201` | Escrow is in `Disputed` state |
| `EscrowError::EscrowNotExpired` | `209` | `expiry_timestamp` is `0` or deadline has not been reached yet |
| `BasicError::ContractPaused` | `103` | Contract is globally paused |

#### Events

| Event | Topic | Payload fields | Fires when |
| :---- | :---- | :------------- | :--------- |
| `EscrowExpired` | `escrow_expired` | `escrow_id`, `refunded_to`, `amount` | Expiry succeeds; `amount` is the customer refund (after keeper reward) |
| `KeeperReward` | `keeper_reward` | `escrow_id`, `keeper`, `reward_amount`, `trigger_type: "expiry"` | `keeper_reward > 0` |

---

### auto_refund_on_expiry

The `auto_refund_on_expiry` flag is stored on each `Escrow` record. It is set at creation time (passed as a parameter to `create_escrow` and `create_escrow_with_reference`) and signals to off-chain keepers that this escrow should be expired automatically on their behalf. The contract itself does not run automatic expiry on any schedule — a keeper (an external account or bot) must explicitly call `expire_escrow` after the deadline.

When `auto_refund_on_expiry` is `true`, the intended workflow is:
1. A keeper monitors escrows for expired entries where this flag is set.
2. The keeper calls `expire_escrow(keeper_address, escrow_id)` to trigger the refund.
3. The keeper receives the configured `keeper_reward_bps` share of the platform fee as compensation.

When `auto_refund_on_expiry` is `false`, the customer is expected to call `expire_escrow` themselves or arrange for the expiry to be processed manually.

---

### Renewal Configuration

`set_renewal_config(admin, config)` stores a contract-wide `EscrowRenewalConfig` that governs whether extensions are allowed and what constraints apply.

#### `EscrowRenewalConfig` fields

| Field | Type | Meaning |
| :---- | :--- | :------ |
| `enabled` | `bool` | If `false`, all `extend_escrow_expiry` calls return `EscrowError::RenewalDisabled`. |
| `max_renewals` | `u32` | Maximum number of times any single escrow can be renewed. Tracked per escrow. |
| `renewal_fee_bps` | `u32` | Fee charged to the caller on each extension, as a basis-point share of the escrow amount. Recorded in the renewal history but not currently transferred on-chain (the fee value is stored for audit purposes). |
| `min_renewal_period` | `u64` | Minimum extension length in seconds. The extension size is `new_expiry_timestamp - current_expiry_timestamp` (or `now` if no current expiry). |
| `max_renewal_period` | `u64` | Maximum extension length in seconds. |

The config is stored under `DisputeKey::EscrowRenewalConfig`. If no config exists, `extend_escrow_expiry` proceeds without checking the renewal constraints (no limit on renewals is enforced when the config is absent).

#### Auth

`admin.require_auth()` is called, and `admin` must be in the multisig admin set. The contract must not be paused.

#### Events

| Event | Topic | Payload fields | Fires when |
| :---- | :---- | :------------- | :--------- |
| `EscrowRenewalConfigUpdated` | `escrow_renewal_config_updated` | `max_renewals`, `renewal_fee_bps`, `min_renewal_period`, `max_renewal_period`, `updated_by` | Config is saved successfully |

#### Errors

| Error | Code | Condition |
| :---- | :--- | :-------- |
| `BasicError::NotAnAdmin` | `101` | Caller is not in the multisig admin set |
| `BasicError::ContractPaused` | `103` | Contract is globally paused |

---

### Extending Expiry

`extend_escrow_expiry(caller, escrow_id, new_expiry_timestamp)` lets the escrow customer or merchant push the expiry deadline forward.

#### Preconditions

- `caller` must be the escrow's `customer` or `merchant` (`Unauthorized` otherwise).
- The escrow must be in `Locked` status.
- `new_expiry_timestamp` must be strictly after the current ledger timestamp (`EscrowAlreadyExpired` if not).
- If the escrow already has an `expiry_timestamp > 0`, `new_expiry_timestamp` must be strictly after the current expiry (`NewExpiryNotAfterCurrent`).

#### Renewal config enforcement (when a config exists)

When `EscrowRenewalConfig` has been set by an admin, the following additional checks apply:

1. `config.enabled` must be `true` (`RenewalDisabled` if not).
2. The per-escrow renewal count (stored under `DisputeKey::EscrowRenewalCount(escrow_id)`) must be less than `config.max_renewals` (`MaxRenewalsReached` if not).
3. The extension size — `new_expiry_timestamp - current_expiry_timestamp` (or `now` when there is no current expiry) — must satisfy `min_renewal_period ≤ extension ≤ max_renewal_period` (`RenewalPeriodTooShort` or `RenewalPeriodTooLong`).

#### What it does on success

1. Computes and stores the `renewal_fee = escrow.amount * renewal_fee_bps / 10_000` (recorded in history; not transferred).
2. Increments the per-escrow renewal count.
3. Writes an `EscrowRenewal` record.
4. Updates `escrow.expiry_timestamp` to `new_expiry_timestamp`.
5. Updates `escrow.last_activity_at`.
6. Emits `EscrowRenewed`.

#### Auth

`caller.require_auth()` is called. No admin role is needed. Contract must not be paused.

#### Errors

| Error | Code | Condition |
| :---- | :--- | :-------- |
| `EscrowError::NotFound` | `200` | Escrow does not exist |
| `BasicError::Unauthorized` | `100` | Caller is neither the customer nor the merchant |
| `EscrowError::InvalidStatus` | `201` | Escrow is not `Locked` |
| `EscrowError::EscrowAlreadyExpired` | `210` | `new_expiry_timestamp ≤ ledger_timestamp` |
| `EscrowError::NewExpiryNotAfterCurrent` | `224` | `new_expiry_timestamp ≤ current expiry_timestamp` |
| `EscrowError::RenewalDisabled` | `222` | Config exists but `enabled = false` |
| `EscrowError::MaxRenewalsReached` | `223` | Per-escrow renewal count has hit `max_renewals` |
| `EscrowError::RenewalPeriodTooShort` | `225` | Extension shorter than `min_renewal_period` |
| `EscrowError::RenewalPeriodTooLong` | `226` | Extension longer than `max_renewal_period` |
| `BasicError::ContractPaused` | `103` | Contract is globally paused |

#### Events

| Event | Topic | Payload fields | Fires when |
| :---- | :---- | :------------- | :--------- |
| `EscrowRenewed` | `escrow_renewed` | `escrow_id`, `renewed_by`, `new_expiry_timestamp`, `renewal_fee`, `renewal_count` | Extension succeeds |

---

### Expiry Warnings (issue #979)

`announce_expiring_escrows(within_seconds, limit) -> Vec<u64>` lets any keeper announce escrows that are about to expire, so customers and merchants can act before auto-refund.

#### Parameters

- `within_seconds` - Window after the ledger timestamp. Candidates satisfy `now < expiry_timestamp <= now + within_seconds`.
- `limit` - Maximum number of escrows announced by this call. Values above `50` are capped to `50`. A `limit` of `0` announces nothing.

#### Behaviour

- Only escrows in `Locked` status with a non-zero `expiry_timestamp` are considered.
- Each escrow is announced at most once per expiry. The announced expiry is recorded under `EscrowExt::ExpiryWarningAnnounced(escrow_id)`, and an escrow is skipped while that value equals its current `expiry_timestamp`.
- `extend_escrow_expiry` changes `expiry_timestamp`, so the escrow is announced again for its new deadline if it falls inside a later window.
- Iteration walks escrow IDs from `1` to the escrow counter and stops after `limit` announcements.

#### Errors

No function-specific errors. Returns `BasicError::ContractPaused` (`103`) when the contract is paused.

#### Events

| Event | Topic | Payload fields | Fires when |
| :---- | :---- | :------------- | :--------- |
| `EscrowExpiringSoon` | `escrow_expiring_soon` | `escrow_id`, `customer`, `merchant`, `expiry_timestamp` | An escrow is announced by `announce_expiring_escrows` |

---

### Renewal Storage and Lifecycle

Renewal history is stored per escrow using two keys:

| Key | Type | Meaning |
| :-- | :--- | :------ |
| `DisputeKey::EscrowRenewalCount(escrow_id)` | `u32` | Running count of successful renewals for this escrow. Starts at `0`; incremented by `extend_escrow_expiry`. |
| `DisputeKey::EscrowRenewal(escrow_id)` | `EscrowRenewal` | Most recent renewal record. Each successful call overwrites this entry. |

The `EscrowRenewal` struct captures a full audit trail for each extension:

| Field | Type | Meaning |
| :---- | :--- | :------ |
| `renewal_id` | `u64` | Equal to the new `renewal_count` after this extension. |
| `escrow_id` | `u64` | The escrow that was extended. |
| `renewed_by` | `Address` | Customer or merchant address that called `extend_escrow_expiry`. |
| `new_expiry_timestamp` | `u64` | The updated expiry timestamp written to the escrow. |
| `renewal_fee` | `i128` | Fee computed at extension time (`amount * renewal_fee_bps / 10_000`). Stored for audit; not transferred. |
| `renewed_at` | `u64` | Ledger timestamp at the time of the call. |
| `renewal_count` | `u32` | Renewal count after this extension (same as `renewal_id`). |

Renewal records persist for the lifetime of the contract's instance storage (see **Storage TTL** above). They are not deleted when an escrow expires, is released, or is resolved.

---

### Typical Expiry and Renewal Workflow

```
1. Admin calls set_global_expiry_config(admin, 2_592_000, 500)
   → 30-day default, keepers earn 5% of the platform fee

2. Admin calls set_renewal_config(admin, EscrowRenewalConfig {
     enabled: true, max_renewals: 3,
     renewal_fee_bps: 50,          // 0.5% of escrow amount
     min_renewal_period: 86_400,   // 1 day minimum extension
     max_renewal_period: 7_776_000 // 90 day maximum extension
   })

3. Customer creates an escrow with expiry_timestamp = now + 2_592_000
   and auto_refund_on_expiry = true

4. Before expiry, merchant calls extend_escrow_expiry(
     merchant, escrow_id, now + 5_184_000)
   → Extends by 30 days; renewal_count becomes 1

5. At expiry, keeper calls expire_escrow(keeper_address, escrow_id)
   → Customer is refunded; keeper earns 5% of the platform fee
```

### Function Summary

| Function | Signature | Auth | Returns |
| :------- | :-------- | :--- | :------ |
| `set_global_expiry_config` | `(admin: Address, default_expiry_seconds: u64, keeper_reward_bps: u32) -> Result<(), Error>` | Multisig admin | `Ok(())` |
| `is_escrow_expired` | `(escrow_id: u64) -> bool` | None | `true` when past deadline |
| `expire_escrow` | `(keeper: Address, escrow_id: u64) -> Result<(), Error>` | None (any caller) | `Ok(())` |
| `expire_escrows_batch` | `(keeper: Address, escrow_ids: Vec<u64>) -> Result<Vec<u64>, Error>` | None (any caller) | Ids that were expired |
| `set_renewal_config` | `(admin: Address, config: EscrowRenewalConfig) -> Result<(), Error>` | Multisig admin | `Ok(())` |
| `extend_escrow_expiry` | `(caller: Address, escrow_id: u64, new_expiry_timestamp: u64) -> Result<(), Error>` | Customer or merchant | `Ok(())` |
| `announce_expiring_escrows` | `(within_seconds: u64, limit: u32) -> Result<Vec<u64>, Error>` | None (any caller) | IDs of escrows announced |

---

[⬅ Back to Main README](../../README.md)

---

## Hashlock Escrows (issue #877)

Hashlock escrows support atomic cross-chain or off-chain-delivery flows: funds are released only when a secret is revealed.

| Function | Parameters | Description |
|---|---|---|
| `create_hashlock_escrow(customer, merchant, amount, token, hash, timeout, relayer_tip)` | `hash: BytesN<32>` = expected `sha256(preimage)`; `timeout: u64` = absolute ledger timestamp after which the customer may reclaim; `relayer_tip: i128` = fixed tip paid to the claim submitter out of `amount` (`0` for none, must satisfy `0 <= relayer_tip <= amount`). | Customer must authorize. Funds are locked in a standard `Locked` escrow, with `timeout` used as the expiry. Emits `HashlockEscrowCreated { escrow_id, hash, timeout }`. |
| `claim_hashlock_escrow(relayer, escrow_id, preimage)` | `relayer: Address` = the caller submitting the claim (receives the tip); `preimage: Bytes` | `relayer` must authorize (any address may submit) and the escrow must be `Locked`. Verifies `sha256(preimage) == hash`, marks the escrow `Released`, transfers `amount - relayer_tip` to the stored merchant and `relayer_tip` to `relayer` (skipped when the tip is `0`). Emits `HashlockEscrowClaimed { escrow_id, merchant, relayer, preimage }` — the revealed preimage is included in the event. |
| `refund_hashlock_escrow(customer, escrow_id)` | — | Customer must authorize. Allowed only at/after `timeout` while the escrow is still `Locked`; marks it `Cancelled`, refunds the customer in full and emits `HashlockEscrowRefunded { escrow_id, customer, amount }`. |

**Errors:** `InvalidPreimage` (236) for a wrong preimage — no state or funds change; `NotFound` (200) when no hashlock parameters exist; `InvalidStatus` (201) if the escrow is not Locked or the caller is not the expected party; `TimeoutNotReached` (204) for a claim after the timeout or a refund before it; `InvalidRelayerTip` (352) when `relayer_tip` is negative or exceeds the escrow `amount`. Creation also uses the standard `create_escrow` validation errors. **Events:** `HashlockEscrowCreated`, `HashlockEscrowClaimed` (includes the preimage), `HashlockEscrowRefunded`, plus the normal escrow status-index update.

## Merchant Cooling-Off (issue #878)

An admin can give customers a window to undo a mistaken payment before the merchant accepts it.

| Function | Parameters | Description |
|---|---|---|
| `set_merchant_cooling_off(admin, merchant, cooling_off_seconds)` | `cooling_off_seconds: u64` | Admin-only (must be in the multisig admin set). Stores the window for `merchant` and emits `CoolingOffConfigUpdated { merchant, cooling_off_seconds }`. |
| `cancel_within_cooling_off(customer, escrow_id)` | — | Customer must authorize. Refunds the full amount and marks the escrow `Cancelled` only while `now < created_at + cooling_off_seconds` and the merchant has not accepted the escrow. Emits `CancelledWithinCoolingOff { escrow_id, customer, amount }`. |

**Errors:** `CoolingOffNotConfigured` (237) when the merchant has no configured window, `CoolingOffWindowEnded` (238) at/after the deadline, `CoolingOffMerchantAccepted` (239) once the merchant has accepted, plus `NotFound`/`InvalidStatus` for unknown or non-Locked escrows and `NotAnAdmin` for a non-admin setter. **Events:** `CoolingOffConfigUpdated`, `CancelledWithinCoolingOff`.

## Merchant escrow payout address (issue #988)

A merchant that receives into a cold wallet can have releases paid there directly, instead of sweeping each escrow by hand.

| Function | Parameters | Description |
|---|---|---|
| `set_escrow_payout_address(merchant, payout_address)` | `merchant: Address`, `payout_address: Address` | Merchant must authorize. Stores `payout_address` as the merchant's payout destination and emits `EscrowPayoutAddressSet { merchant, payout_address }`. |

**Snapshot semantics:** each escrow records the payout address that is current when it is created. Changing the address later does not affect escrows that already exist, so in-flight transfers are never redirected. Escrows created before any address was set pay the merchant. If an escrow's merchant is later changed (`change_merchant` or the beneficiary transfer), the release pays the new merchant directly.

**Release paths** that pay the merchant use the snapshotted address: `release_escrow` (and delegated or queued releases that call it), `release_partial`, `release_milestone`, `release_vested_amount`, `release_multi_token_escrow`, `release_sub_account`, and `claim_hashlock_escrow`. The `EscrowReleased` and `EscrowPartiallyReleased` `recipient` fields report the address that was paid. Dispute resolutions and refunds are unchanged and still go to the merchant.

**Errors:** `ActionError::InvalidPayoutAddress` (353) when `payout_address` is this contract's own address, since funds sent there could never be released. `ContractPaused` when paused.

## Merchant-scoped escrow hooks (issue #987)

`register_escrow_hook` (see the hook errors in `ActionError codes 317–338`) fires for every escrow on the platform. A merchant-scoped hook fires only for escrows whose merchant is the scoped merchant. Unscoped hooks are unchanged.

| Function | Parameters | Description |
|---|---|---|
| `register_merchant_escrow_hook(caller, subscriber, merchant, events)` | `caller: Address`, `subscriber: Address`, `merchant: Address`, `events: Vec<EscrowEventType>` | `caller` must authorize and must be `merchant` or a multisig admin. `subscriber` must answer the `ping` check. Returns the new `hook_id`. Each event in `events` is delivered to `subscriber` via `on_escrow_event` only for escrows whose merchant is `merchant`. |

**Behaviour:** the scope is checked when an event fires, against the escrow's current merchant. Only the subscriber can deregister the hook (`deregister_escrow_hook`), as for unscoped hooks. The per-event limit (`MaxHooksPerEventReached`) counts scoped and unscoped hooks together.

**Errors:** `BasicError::Unauthorized` (100) when `caller` is neither `merchant` nor a multisig admin. `ContractPaused` when paused. The `register_escrow_hook` errors `InvalidStatus`, `InvalidHookAddress` (322) and `MaxHooksPerEventReached` (321) also apply.

**Events:** `MerchantEscrowHookRegistered { hook_id, subscriber, merchant, event_count }` (topic `merchant_escrow_hook_registered`) on success. It is emitted instead of `EscrowHookRegistered`. Deregistration emits `EscrowHookDeregistered` as before.

## Partial release (issue #687)

`release_partial(admin, escrow_id, amount)` releases part of a standard escrow's locked funds to the merchant.

- Multiple calls accumulate in `escrow.released_amount`.
- When `released_amount` reaches `amount` the escrow status becomes `Released`.
- `refund_escrow` and dispute resolution operate on the **remaining balance** (`amount - released_amount`) only.
- Emits `EscrowPartiallyReleased { escrow_id, recipient, amount, released_total, token }`.

**Errors:** `NotAnAdmin`, `InvalidStatus` (escrow not Locked), `PartialReleaseExceedsBalance` (amount ≤ 0 or > remaining).

---

## Milestone deadlines with auto-refund (issue #688)

`VestingMilestone` now carries an optional `deadline: Option<u64>` (ledger timestamp).

`claim_missed_milestone(customer, escrow_id, milestone_id)` — callable by the customer after the deadline has passed if the milestone was never approved.

- Approved or already-released milestones cannot be claimed.
- Milestones without a deadline cannot be claimed via this path.
- Emits `MissedMilestoneClaimed { escrow_id, milestone_id, customer, amount }`.

**Errors:** `Unauthorized` (caller not the customer), `NotFound`, `MilestoneAlreadyReleased`, `MilestoneAlreadyClaimed`, `InvalidStatus` (approved or no deadline), `MilestoneDeadlineNotPassed`.

---

## Release to multiple beneficiaries (issue #689)

`create_escrow_with_beneficiaries(customer, merchant, amount, token, release_timestamp, min_hold_period, expiry_timestamp, auto_refund_on_expiry, shares)` — like `create_escrow` but accepts a list of `BeneficiaryShare { address, bps }` whose `bps` values must sum to exactly **10 000** with no duplicate addresses.

On release the payout is split across the configured beneficiaries proportionally; the last entry absorbs any rounding dust.

**Errors (creation):** `InvalidBeneficiaryShares` (empty list or bps ≠ 10 000), `DuplicateBeneficiary`.

---

## Dispute reason code (issue #690)

`dispute_escrow_with_reason(caller, escrow_id, reason, details_hash)` — like `dispute_escrow` but stores a `DisputeReason` (one of `NonDelivery`, `NotAsDescribed`, `Damaged`, `Fraud`, `Other`) and a 32-byte evidence hash.

- The old `dispute_escrow` continues to work and now emits `EscrowDisputed` as before; it does **not** record a reason or hash.
- Per-reason dispute counts are updated in storage and can be queried with `get_dispute_reason_count(reason) → u64`.
- Emits `EscrowDisputedWithReason { escrow_id, disputed_by, reason: u32, details_hash }`.

---

## Merchant Assignment (issue #997)

The merchant side of an escrow can be assigned to a new merchant (for example when the merchant sells its business). The assignment is two-step and needs the customer's consent.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `assign_escrow_merchant` | `merchant: Address`, `escrow_id: u64`, `new_merchant: Address` | `Result<(), Error>` | The escrow's current merchant | Escrow is not `Disputed` or `Resolved` |
| `accept_merchant_assignment` | `customer: Address`, `escrow_id: u64` | `Result<(), Error>` | The escrow's customer | A pending assignment exists; escrow is not `Disputed` or `Resolved` |

- `assign_escrow_merchant` stores a pending assignment for the escrow. It does not change `escrow.merchant`. A new proposal replaces any pending one.
- `accept_merchant_assignment` completes the transfer: `escrow.merchant` becomes `new_merchant`, the transfer is appended to `get_transfer_history(escrow_id)` with `authorised_by` set to the customer, and the pending assignment is removed.
- If the escrow's merchant changes (for example through `transfer_escrow_beneficiary`) after a proposal was made, the proposal is stale. `accept_merchant_assignment` discards it and returns `ActionError::MerchantAssignmentNotFound`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `assign_escrow_merchant`: caller is not the current merchant; `accept_merchant_assignment`: caller is not the customer |
| `ActionError::TransferNotAllowed` | `305` | Escrow is `Disputed` or `Resolved` |
| `ActionError::SameBeneficiary` | `306` | `assign_escrow_merchant`: `new_merchant` is the current merchant |
| `ActionError::MerchantAssignmentNotFound` | `349` | `accept_merchant_assignment`: no pending assignment, or the proposal is stale |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `BeneficiaryTransferred` | `beneficiary_transferred` | `escrow_id`, `old_merchant`, `new_merchant` | `accept_merchant_assignment` succeeds |

## Large Escrow Admin Co-Signature (issue #995)

Escrows at or above a per-token threshold cannot be released until a multisig admin co-signs them. This limits the damage a compromised party key can do on very large escrows.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `set_large_escrow_threshold` | `env: Env`, `admin: Address`, `token: Address`, `amount: i128` | `Result<(), Error>` | Multisig admin (`admin.require_auth()`) | None |
| `admin_cosign_release` | `env: Env`, `admin: Address`, `escrow_id: u64` | `Result<(), Error>` | Multisig admin (`admin.require_auth()`) | Escrow is `Locked` and its `amount >= threshold` for its token |

- An escrow is **large** when `escrow.amount >= threshold` for `escrow.token`. No threshold set means no escrow is large.
- Large escrows need a co-signature before any release of their funds: `release_escrow`, `batch_release_escrows`, delegate releases, timelocked `ForceRelease`, `release_partial`, `release_milestone`, `release_vested_amount`, and `release_sub_account`. A co-signature is recorded once per escrow and is not consumed by a release, so later partial releases of the same escrow do not need a new one.
- Disputes (`dispute_escrow`, dispute resolution) and refunds (`refund_escrow`, `refund_hashlock_escrow`, `cancel_within_cooling_off`) are **not** blocked by the co-signature.
- Changing the threshold affects only subsequent release checks; it does not revoke existing co-signatures.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::NotAnAdmin` | `101` | `set_large_escrow_threshold` or `admin_cosign_release`: caller is not a multisig admin |
| `EscrowError::NotFound` | `200` | `admin_cosign_release`: escrow does not exist |
| `EscrowError::InvalidStatus` | `201` | `admin_cosign_release`: escrow is not `Locked` |
| `ActionError::LargeEscrowCosignNotRequired` | `352` | `admin_cosign_release`: escrow is below the threshold or no threshold is set |
| `ActionError::LargeEscrowAlreadyCosigned` | `351` | `admin_cosign_release`: escrow already has a co-signature |
| `ActionError::LargeEscrowCosignRequired` | `350` | A release of a large escrow was attempted before `admin_cosign_release` |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `LargeEscrowCosigned` | `large_escrow_cosigned` | `escrow_id`, `token`, `admin` | `admin_cosign_release` succeeds |

## Multi-Party and Multi-Token Escrows

Two escrow variants exist alongside the standard single-customer/single-merchant/single-token `Escrow`: a **multi-party** escrow that splits one token's payout across several participants once a weighted quorum approves, and a **multi-token** escrow that locks several different tokens under one agreement for a single customer/merchant pair.

### Multi-Party Escrow

**`Participant`**

```rust
pub struct Participant {
    pub address: Address,
    pub role: ParticipantRole,
    pub share_bps: u32,  // payout share in basis points (out of 10000)
    pub weight_bps: u32, // voting weight in basis points (out of 10000)
    pub approved: bool,
    pub approved_at: Option<u64>,
}
```

`share_bps` controls how much of `total_amount` a participant receives on release; `weight_bps` is their declared voting weight toward the release quorum. The two are tracked separately on the struct, but see the ⚠️ note below on `create_multi_party_escrow` — in the current code they are not kept separate in practice until `set_participant_weight` is called.

**`create_multi_party_escrow(env, customer: Address, participants: Vec<Participant>, total_amount: i128, token: Address, release_timestamp: u64) -> Result<u64, Error>`**

- `customer` must authorize (`require_auth`); this is the funder, not a registered participant.
- Requires 2–10 participants. Errors `Escrow(InvalidStatus)` if there are fewer than 2 or more than 10, if the participants' `share_bps` don't sum to exactly `10000`, or if their `weight_bps` don't sum to exactly `10000`.
- Errors `Basic(DuplicateApproval)` if any two participants share the same address.
- Every participant's `approved`/`approved_at` is reset to `false`/`None` regardless of what the caller passed in.
- `total_amount` of `token` is pulled from `customer` into the contract via a direct `token::Client::transfer` (not the fee-aware `transfer_if_token_contract` path — multi-party escrows do not apply the platform escrow fee).
- The release threshold defaults to **10000 bps (unanimous)**; lower it later with `update_approval_threshold_bps`.
- Emits `MultiPartyEscrowCreated { escrow_id, participant_count }`.

⚠️ **Known quirk — initial voting weight is seeded from `share_bps`, not `weight_bps`.** At creation, the contract stores each participant's per-escrow vote weight as `p.share_bps` (not `p.weight_bps`). `approve_release` and the quorum calculation in `release_multi_party_escrow` both read that stored vote weight (falling back to `weight_bps` only if nothing was ever stored for that participant — which does not happen, since creation always stores one). In practice this means **`share_bps` is what actually determines voting power until an admin calls `set_participant_weight` to overwrite it** with the intended `weight_bps`. If your `share_bps` and `weight_bps` values differ, call `set_participant_weight` for every participant immediately after creation if you need voting power to track the declared `weight_bps` rather than the payout share.

**`approve_release(env, caller: Address, escrow_id: u64) -> Result<(), Error>`**

- `caller` must authorize.
- Errors: `Escrow(NotFound)` (no such escrow), `Escrow(InvalidStatus)` (escrow not `Locked`), `Basic(DuplicateApproval)` (caller already recorded an approval, or that participant's `approved` flag is already set), `Basic(Unauthorized)` (caller is not one of the escrow's participants, or their current stored vote weight is `0`).
- On success, records the caller in `approvals`, flips their `approved`/`approved_at`, and emits `ParticipantApproved { escrow_id, approver }`.

**`get_approval_weight(env, escrow_id: u64) -> Result<(u32, u32), Error>`**

Returns `(current_cumulative_approved_weight_bps, required_threshold_bps)`. Errors `Escrow(NotFound)` if the escrow doesn't exist.

**`set_participant_weight(env, admin: Address, escrow_id: u64, participant: Address, weight_bps: u32) -> Result<(), Error>`**

- `admin` must authorize and be a member of the multisig admin set (`Basic(NotAnAdmin)` otherwise).
- Errors `Escrow(InvalidStatus)` if the escrow is not `Locked`, or if **any** participant has already approved (weights are frozen once voting has started).
- Errors `Basic(ParticipantNotFound)` if `participant` is not one of the escrow's participants.
- Errors `Escrow(InvalidStatus)` if the resulting total of all participants' `weight_bps` would not equal exactly `10000`.
- On success, updates both the participant's `weight_bps` on the stored struct and the per-escrow vote weight actually used by `approve_release`/quorum checks, and emits `WeightUpdated { escrow_id, participant, weight_bps }`.

**`update_approval_threshold_bps(env, admin: Address, escrow_id: u64, threshold_bps: u32) -> Result<(), Error>`**

- `admin` must authorize and be a multisig admin (`Basic(NotAnAdmin)` otherwise).
- `threshold_bps` must be in `1..=10000`, else `Escrow(InvalidThreshold)`.
- Errors `Escrow(InvalidStatus)` if the escrow is not `Locked`.
- Emits `ThresholdUpdated { escrow_id, threshold_bps }`.

**`release_multi_party_escrow(env, escrow_id: u64) -> Result<(), Error>`**

⚠️ **This function takes no caller parameter and performs no authorization check at all — it is callable by anyone, including addresses with no relationship to the escrow**, once the quorum and timing conditions below are met.

- Errors `Action(ApprovalsThresholdNotMet)` if the cumulative approved weight is below the stored threshold.
- Errors `Escrow(ReleaseNotYetAvailable)` if `now < release_timestamp`.
- On success, pays each participant `total_amount * share_bps / 10000` directly via `token::Client::transfer`, sets status to `Released`, and emits `MultiPartyEscrowReleased { escrow_id }`.

**`cancel_multi_party_escrow(env, customer: Address, escrow_id: u64) -> Result<(), Error>`**

⚠️ **Despite its doc comment and parameter name, this function performs no ownership check whatsoever.** `MultiPartyEscrow` has no `customer` field — it only has `id, participants, total_amount, token, status, approvals, threshold_bps, created_at, release_timestamp`. The function body only calls `customer.require_auth()`; it never checks that `customer` is a participant, the original funder, or anyone with any prior relationship to the escrow. **In the current implementation, any address that can produce its own valid signature may call this once `release_timestamp` has passed on a `Locked` escrow, and the full `total_amount` is refunded to whatever address was passed in as `customer`** — not necessarily the party that funded it. Treat this as a known gap rather than relying on the parameter name for access control.

- Errors `Escrow(NotFound)` if the escrow doesn't exist, `Escrow(InvalidStatus)` if not `Locked`, `Escrow(ReleaseNotYetAvailable)` if `now < release_timestamp`.
- On success, sets status to `Cancelled` and transfers the full `total_amount` back via `token::Client::transfer`. No event is emitted.

**`get_multi_party_escrow(env, escrow_id: u64) -> Result<MultiPartyEscrow, Error>`** — read-only getter for the full struct; `Escrow(NotFound)` if missing.

### Multi-Token Escrow

**`TokenEntry`**

```rust
pub struct TokenEntry {
    pub token: Address,
    pub amount: i128,
}
```

**`create_multi_token_escrow(env, customer: Address, merchant: Address, tokens: Vec<TokenEntry>, release_timestamp: u64) -> Result<u64, Error>`**

- `customer` must authorize.
- Requires 1–10 token entries with no duplicate `token` addresses; both violations error `Escrow(InvalidStatus)`.
- Pulls each entry's `amount` of its `token` from `customer` into the contract, one `token::Client::transfer` per token.
- Emits `MultiTokenEscrowCreated { escrow_id, customer, merchant, token_count, release_timestamp }`.

**`release_multi_token_escrow(env, escrow_id: u64) -> Result<(), Error>`**

⚠️ Like its multi-party counterpart, this takes no caller parameter and has no authorization check — callable by anyone once the conditions below hold.

- Errors `Escrow(InvalidStatus)` if not `Locked`, `Escrow(ReleaseNotYetAvailable)` if `now < release_timestamp`.
- **Atomic pre-flight check:** before moving any funds, the contract checks every token's actual contract balance via `try_balance`; if any token's balance is insufficient, or the balance call itself fails, the whole call errors `Escrow(InvalidStatus)` and nothing moves.
- Only after every balance check passes does it transfer each token's full `amount` to `merchant` via `try_transfer`; if any individual transfer fails at this point, the call still errors `Escrow(InvalidStatus)` (a transfer failure after the pre-flight check, though not expected in normal operation, is not rolled back for earlier transfers in the same call — see the contract's general atomicity notes elsewhere in this README for how Soroban's own transaction semantics bound this).
- On full success, sets status to `Released` and emits `MultiTokenEscrowReleased { escrow_id, merchant, token_count }`.

**`cancel_multi_token_escrow(env, customer: Address, escrow_id: u64) -> Result<(), Error>`**

Unlike `cancel_multi_party_escrow`, this one is properly authorized: `MultiTokenEscrow` does store a `customer` field, and the function checks `escrow.customer != customer` → `Basic(Unauthorized)` before proceeding.

- Errors `Escrow(NotFound)` if missing, `Escrow(InvalidStatus)` if not `Locked`, `Escrow(ReleaseNotYetAvailable)` if `now < release_timestamp`.
- On success, refunds every token entry's full amount back to `customer`. No event is emitted.

**`get_multi_token_escrow(env, escrow_id: u64) -> Result<MultiTokenEscrow, Error>`** — read-only getter; `Escrow(NotFound)` if missing.

---

## Dispute Evidence API

Evidence for a `Disputed` escrow can be submitted three ways: a single unverified item (`submit_evidence`, documented elsewhere in this README), a single item verified against a pre-committed Merkle root (`submit_evidence_with_proof`), or an unverified batch of up to 10 items in one call (`submit_evidence_batch`). All three require the caller to be the escrow's `customer` or `merchant` while it is `Disputed`.

### Committing a Merkle root

**`commit_evidence_root(env, caller: Address, escrow_id: u64, merkle_root: BytesN<32>) -> Result<(), Error>`**

- `caller` must authorize and be the escrow's customer or merchant (`Basic(Unauthorized)` otherwise); the escrow must be `Disputed` (`Action(NotDisputed)` otherwise).
- Can be called **at most once per escrow** — errors `Basic(RootAlreadyCommitted)` if a root was already committed.
- Stores `EvidenceCommitment { escrow_id, merkle_root, committed_at, committed_by }`. No event is emitted.

**`get_evidence_commitment(env, escrow_id: u64) -> Result<EvidenceCommitment, Error>`**

Errors `Escrow(NotFound)` if the escrow itself doesn't exist. ⚠️ **If the escrow exists but no root was ever committed, this also errors `Basic(RootAlreadyCommitted)`** — the same variant `commit_evidence_root` uses to mean "a root already exists, you can't commit another." The name is misleading for this case: treat `Err(Basic(RootAlreadyCommitted))` from `get_evidence_commitment` as "no commitment exists yet" rather than literally "already committed."

### Building a Merkle root and proof off-chain

`submit_evidence_with_proof` verifies a standard binary Merkle tree of Keccak-256 hashes:

1. Hash each piece of evidence with Keccak-256 to get its leaf hash: `leaf = keccak256(evidence_bytes)`.
2. Build the tree bottom-up: pair adjacent leaves left-to-right and hash each pair as `keccak256(left_bytes || right_bytes)` (32 + 32 raw bytes concatenated, not re-encoded) to get the parent level. Repeat until one root remains. Commit that root with `commit_evidence_root`.
3. For a given leaf at `leaf_index`, the proof is the array of sibling hashes along the path from that leaf to the root, ordered from the leaf's level upward.
4. On-chain verification (`verify_keccak_merkle_proof`) walks the proof: starting from `computed = leaf_hash` and `idx = leaf_index`, at each proof step it computes `keccak256(computed || sibling)` if `idx` is even (the current node is a left child) or `keccak256(sibling || computed)` if `idx` is odd (the current node is a right child), then halves `idx` and moves to the next proof entry. The final `computed` value must equal the committed root.

**`submit_evidence_with_proof(env, caller: Address, escrow_id: u64, evidence: Bytes, proof: Vec<BytesN<32>>, leaf_index: u32) -> Result<(), Error>`**

- `caller` must authorize and be the escrow's customer or merchant on a `Disputed` escrow (same checks as `commit_evidence_root`).
- If no root has been committed yet for this escrow, this falls back to the same unverified path as `submit_evidence` (the `proof`/`leaf_index` arguments are ignored in that case).
- If a root has been committed, the proof is verified as above; an invalid proof errors `Basic(InvalidMerkleProof)` and emits no event.
- ⚠️ **Unlike `submit_evidence` and `submit_evidence_batch`, this function does not check `escrow.evidence_deadline` at all** — it has no deadline enforcement in either the fallback or proof-verified path. A proof-verified submission is accepted even after the configured evidence deadline has passed.
- On success (either path), stores an `Evidence { submitter, ipfs_hash, submitted_at }` entry and emits `EvidenceSubmitted { escrow_id, submitter, ipfs_hash }`.

### Reading single-item evidence

**`get_evidence_count(env: &Env, escrow_id: u64) -> u64`** — note the `&Env` parameter (unlike most functions in this contract, which take `Env` by value); it is still exposed through the generated client and callable externally (`client.get_evidence_count(&escrow_id)`). Returns `0` if nothing has been submitted via `submit_evidence`/`submit_evidence_with_proof`.

**`get_evidence(env, escrow_id: u64, limit: u64, offset: u64) -> Vec<Evidence>`** — paginated. Returns an empty vector if `limit == 0` or `offset >= total`; otherwise returns items `offset..min(total, offset + limit)`.

### Batch submission

**`submit_evidence_batch(env, caller: Address, escrow_id: u64, evidence_items: Vec<Bytes>) -> Result<u32, Error>`**

- `caller` must authorize and be the escrow's customer or merchant on a `Disputed` escrow.
- Capped at **10 items per batch** — errors `Escrow(BatchTooLarge)` if `evidence_items.len() > 10`.
- If the escrow has an evidence deadline set and `now > deadline`, emits `EvidenceDeadlineExceeded { escrow_id, deadline, submitted_at }` and errors `Action(EvidenceDeadlinePassed)`.
- Each item is converted to a stored label string using a UTF-8-safe prefix **capped at 160 bytes** (longer evidence blobs are truncated for the on-chain label; store the full content off-chain and reference it by this label/hash).
- ⚠️ **Batch evidence is stored separately from single-item evidence.** `submit_evidence_batch` writes to its own page-indexed storage (`EvidencePage`/`EvidencePageCount`), distinct from the `Evidence`/`EvidenceCount` keys that back `get_evidence`/`get_evidence_count`. Items submitted via `submit_evidence_batch` do **not** appear in `get_evidence` or count toward `get_evidence_count`, and vice versa.
- Returns the **1-based** page number just written (the first batch call returns `1`, the second returns `2`, and so on).

**`get_evidence_page(env, escrow_id: u64, page: u32) -> Vec<Evidence>`**

Reads back a batch page. ⚠️ **This is 0-indexed**, while `submit_evidence_batch` returns a 1-based count — to read the page written by a call that returned `N`, pass `page = N - 1` (the first batch you submit is read back with `get_evidence_page(escrow_id, 0)`, not `1`). Returns an empty vector if that page doesn't exist.

### Evidence deadline configuration

**`set_evidence_deadline_config(env, admin: Address, config: EvidenceDeadlineConfig) -> Result<(), Error>`**

- `admin` must authorize and be a multisig admin (`Basic(NotAnAdmin)` otherwise).
- Sets the **global default** `evidence_deadline_seconds` used for every dispute opened from this point forward. Changing it does not retroactively affect disputes already in progress (their deadline was already computed and stored on the escrow when the dispute opened).

**`get_evidence_deadline_config(env) -> EvidenceDeadlineConfig`**

No auth required. Defaults to `{ evidence_deadline_seconds: 604800 }` (7 days) if never configured.

**When the deadline actually starts counting:** the global `evidence_deadline_seconds` is only read once, at the moment `dispute_escrow` transitions an escrow from `Locked` to `Disputed`. At that point the contract computes `escrow.evidence_deadline = Some(dispute_started_at + evidence_deadline_seconds)` and emits `EvidenceDeadlineSet { escrow_id, deadline, set_at }`. It is **not** a global wall-clock deadline — it is per-escrow, anchored to when that escrow's dispute began. `submit_evidence` and `submit_evidence_batch` both enforce this per-escrow deadline; `submit_evidence_with_proof` does not (see the ⚠️ note above).

## Negotiation

After an escrow is created, its customer and merchant can still change what they agreed to without the admin's help. Each feature below is a propose/respond flow between the two parties, or a single-party action that the other party can see on-chain.

Rules that apply to every function in this section:

- The caller must authorize the call (`require_auth`).
- Every state-changing function fails with `BasicError::ContractPaused` (`103`) while the contract, or that particular function, is paused.
- "Party" means the escrow's `customer` or `merchant`. Anyone else gets `BasicError::Unauthorized` (`100`).
- The milestone-amendment and settlement-offer functions load the escrow with `get_escrow`, which **panics** ("Escrow not found") for an unknown `escrow_id` instead of returning `EscrowError::NotFound`. The other functions return `EscrowError::NotFound` (`200`).

### Milestone Amendments

Either party can propose new terms for one milestone of the escrow's vesting schedule. The **other** party accepts or rejects it. Only one amendment can be pending per milestone.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `propose_milestone_amendment` | `caller: Address`, `escrow_id: u64`, `milestone_id: u64`, `new_amount: i128`, `new_unlock_timestamp: u64`, `new_deadline: Option<u64>`, `new_description: String` | `Result<(), Error>` | Either party | The escrow has a vesting schedule containing `milestone_id`, and no amendment is stored for that milestone |
| `accept_milestone_amendment` | `caller: Address`, `escrow_id: u64`, `milestone_id: u64` | `Result<(), Error>` | The party that did **not** propose | A pending, not yet accepted amendment exists |
| `reject_milestone_amendment` | `caller: Address`, `escrow_id: u64`, `milestone_id: u64` | `Result<(), Error>` | The party that did **not** propose | A pending amendment exists |

- Proposing stores a `MilestoneAmendment` record. The escrow status is not checked.
- Accepting overwrites the milestone's `amount`, `unlock_timestamp`, `deadline` and `description` in the vesting schedule. The amendment record is kept with `accepted: true`, so a later proposal for the **same milestone** fails with `MilestoneAmendmentAlreadyExists`.
- Rejecting deletes the amendment record, so a new proposal can be made for that milestone.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not a party, or the proposer tries to accept/reject their own amendment |
| `EscrowError::NotFound` | `200` | The escrow has no vesting schedule |
| `ActionError::MilestoneNotFound` | `335` | `propose_milestone_amendment`: no milestone with `milestone_id` in the schedule |
| `ActionError::MilestoneAmendmentAlreadyExists` | `336` | `propose_milestone_amendment`: an amendment (pending or accepted) is already stored for this milestone |
| `ActionError::MilestoneAmendmentNotFound` | `337` | `accept_*` / `reject_*`: no amendment stored for this milestone |
| `ActionError::MilestoneAmendmentAlreadyAccepted` | `338` | `accept_milestone_amendment`: the amendment was already accepted |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `MilestoneAmendmentProposed` | `milestone_amendment_proposed` | `escrow_id`, `milestone_id`, `proposed_by`, `new_amount`, `new_deadline`, `proposed_at` | `propose_milestone_amendment` succeeds |
| `MilestoneAmendmentAccepted` | `milestone_amendment_accepted` | `escrow_id`, `milestone_id`, `accepted_by`, `new_amount`, `new_deadline`, `accepted_at` | `accept_milestone_amendment` applies the amendment |
| `MilestoneAmendmentRejected` | `milestone_amendment_rejected` | `escrow_id`, `milestone_id`, `rejected_by`, `rejected_at` | `reject_milestone_amendment` discards the amendment |

### Milestone Deliverables (issue #978)

The merchant can record a 32-byte hash of what was delivered for each milestone, so a later dispute can be checked against an on-chain record. The customer can opt an escrow in so that `approve_milestone` refuses milestones with no submitted deliverable.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `submit_milestone_deliverable` | `merchant: Address`, `escrow_id: u64`, `milestone_id: u64`, `deliverable_hash: BytesN<32>` | `Result<(), Error>` | The escrow's merchant | The milestone exists, is not released, and is not yet approved |
| `require_milestone_deliverable` | `customer: Address`, `escrow_id: u64` | `Result<(), Error>` | The escrow's customer | The escrow has a vesting schedule |

- Submitting stores the hash on the milestone as `VestingMilestone.deliverable_hash: Option<BytesN<32>>`. A later submission for the same milestone replaces the hash until the milestone is approved.
- `get_pending_milestones` returns the stored hash in each milestone's `deliverable_hash`.
- The opt-in is one-way and per escrow. Once set, `approve_milestone` fails with `MilestoneDeliverableMissing` for any milestone whose `deliverable_hash` is `None`. Escrows that have not opted in approve as before.
- `deliverable_hash` is ignored when a vesting schedule is created or a milestone is added, so it can only be set by `submit_milestone_deliverable`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `submit_milestone_deliverable`: caller is not the merchant. `require_milestone_deliverable`: caller is not the customer |
| `EscrowError::NotFound` | `200` | No escrow, or the escrow has no vesting schedule |
| `EscrowError::MilestoneAlreadyReleased` | `208` | `submit_milestone_deliverable`: the milestone was already released |
| `EscrowError::InvalidStatus` | `201` | `submit_milestone_deliverable`: the milestone was already approved |
| `ActionError::MilestoneNotFound` | `335` | `submit_milestone_deliverable`: no milestone with this ID in the schedule |
| `ActionError::MilestoneDeliverableMissing` | `349` | `approve_milestone`: the escrow opted in and the milestone has no deliverable hash |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `MilestoneDeliverableSubmitted` | `milestone_deliverable_submitted` | `escrow_id`, `milestone_id`, `merchant`, `deliverable_hash` | `submit_milestone_deliverable` succeeds |

### Settlement Offers

While an escrow is `Disputed`, either party can offer to split the funds instead of waiting for the dispute to be resolved. If the other party accepts before the offer expires, the split is paid out and the escrow becomes `Resolved`.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `propose_settlement_offer` | `caller: Address`, `escrow_id: u64`, `customer_amount: i128`, `merchant_amount: i128`, `expiry_seconds: u64` | `Result<(), Error>` | Either party | Escrow is `Disputed`; no live offer (an existing offer must have expired) |
| `accept_settlement_offer` | `caller: Address`, `escrow_id: u64` | `Result<(), Error>` | The party that did **not** propose | Escrow is `Disputed`; offer exists and `now < expires_at` |
| `reject_settlement_offer` | `caller: Address`, `escrow_id: u64` | `Result<(), Error>` | The party that did **not** propose | An offer exists (status and expiry are not checked) |

- `customer_amount + merchant_amount` must equal `escrow.amount` exactly. No escrow fee is taken from a settlement. The two amounts are not checked individually, and a share of `0` or less is simply not transferred.
- The offer expires at `proposed_at + expiry_seconds`. Once it has expired, a new `propose_settlement_offer` replaces it.
- Accepting sets the escrow status to `Resolved`, transfers `customer_amount` to the customer and `merchant_amount` to the merchant, and keeps the offer with `accepted: true`.
- Rejecting deletes the offer, so either party can propose again straight away.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not a party, or the proposer tries to accept/reject their own offer |
| `EscrowError::InvalidStatus` | `201` | `accept_settlement_offer`: a token transfer failed |
| `ActionError::NotDisputed` | `301` | `propose_*` / `accept_*`: the escrow is not `Disputed` |
| `ActionError::SettlementOfferAlreadyExists` | `329` | `propose_settlement_offer`: an unexpired offer is already pending |
| `ActionError::SettlementOfferNotFound` | `330` | `accept_*` / `reject_*`: no offer stored for this escrow |
| `ActionError::SettlementOfferExpired` | `331` | `accept_settlement_offer`: `now >= expires_at` |
| `ActionError::SettlementOfferAlreadyAccepted` | `332` | `accept_settlement_offer`: the offer was already accepted (in practice the escrow is then `Resolved`, so `NotDisputed` is returned first) |
| `ActionError::InvalidSettlementAmount` | `333` | `propose_settlement_offer`: the amounts do not sum to `escrow.amount` |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `SettlementOfferProposed` | `settlement_offer_proposed` | `escrow_id`, `proposed_by`, `customer_amount`, `merchant_amount`, `proposed_at`, `expires_at` | `propose_settlement_offer` succeeds |
| `SettlementOfferAccepted` | `settlement_offer_accepted` | `escrow_id`, `accepted_by`, `customer_amount`, `merchant_amount`, `accepted_at` | `accept_settlement_offer` pays out the split |
| `EscrowResolved` | `escrow_resolved` | `escrow_id`, `released_to_merchant` (`true` if `merchant_amount > customer_amount`), `amount` (the full escrow amount) | Emitted right after `SettlementOfferAccepted` |
| `SettlementOfferRejected` | `settlement_offer_rejected` | `escrow_id`, `rejected_by`, `rejected_at` | `reject_settlement_offer` discards the offer |

#### Example: settling a dispute

A 1,000-unit escrow is disputed. The customer offers to take 400 back and let the merchant keep 600. The merchant first rejects a lower offer, then accepts a better one.

```rust
// 1. The customer disputes the escrow. Status: Locked -> Disputed.
client.dispute_escrow(&customer, &escrow_id);

// 2. Customer proposes 700 / 300, valid for 24 hours.
client.propose_settlement_offer(&customer, &escrow_id, &700, &300, &86_400);
//    -> SettlementOfferProposed

// 3. Merchant rejects it. The offer is deleted.
client.reject_settlement_offer(&merchant, &escrow_id);
//    -> SettlementOfferRejected

// 4. Customer proposes 400 / 600. Amounts must sum to the escrow amount (1,000).
client.propose_settlement_offer(&customer, &escrow_id, &400, &600, &86_400);

// 5. Before expiry, the merchant accepts. 400 goes to the customer, 600 to the merchant.
client.accept_settlement_offer(&merchant, &escrow_id);
//    -> SettlementOfferAccepted, EscrowResolved; status: Disputed -> Resolved
```

If the merchant waits past `expires_at`, step 5 fails with `SettlementOfferExpired` (331), and either party may call `propose_settlement_offer` again.

### Terms Hash and Terms Amendments

An escrow can carry a 32-byte hash of its off-chain terms (for example a hash of the contract PDF). Changing it after the fact through an amendment needs both parties' approval.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `set_terms_hash` | `caller: Address`, `escrow_id: u64`, `hash: BytesN<32>` | `Result<(), Error>` | Either party | Escrow exists |
| `propose_terms_amendment` | `proposer: Address`, `escrow_id: u64`, `new_hash: BytesN<32>` | `Result<u64, Error>`: the new amendment index | Either party | Escrow exists |
| `approve_terms_amendment` | `approver: Address`, `escrow_id: u64`, `amendment_index: u64` | `Result<(), Error>` | Either party | The amendment exists and is not finalized |
| `get_terms_hash` | `escrow_id: u64` | `Option<TermsHash>` | Anyone | — |
| `get_terms_amendment` | `escrow_id: u64`, `amendment_index: u64` | `Option<TermsAmendment>` | Anyone | — |
| `get_all_terms_amendments` | `escrow_id: u64` | `Vec<TermsAmendment>` (oldest first; empty if none) | Anyone | — |

- `set_terms_hash` writes the hash directly, replacing any previous one, without the other party's approval. Use it to record the initial terms; use amendments to change them.
- `propose_terms_amendment` stores a `TermsAmendment` at the next index (starting at `0`) and counts as the proposer's approval. Several amendments can be pending at once; each is approved on its own.
- `approve_terms_amendment` records the approver's side. When both `customer_approved` and `merchant_approved` are `true`, the amendment is finalized and `new_hash` becomes the escrow's terms hash. Approving again from the side that already approved changes nothing but the timestamp.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not a party |
| `EscrowError::NotFound` | `200` | No escrow with this ID |
| `EscrowError::AlreadyProcessed` | `202` | `approve_terms_amendment`: the amendment is already finalized |
| `ActionError::InvalidTermsHash` | `325` | `approve_terms_amendment`: no amendment at `amendment_index` |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `TermsHashSet` | `terms_hash_set` | `escrow_id`, `hash` | `set_terms_hash` succeeds |
| `TermsAmendmentProposed` | `terms_amendment_proposed` | `escrow_id`, `amendment_index`, `new_hash`, `proposed_by` | `propose_terms_amendment` succeeds |
| `TermsAmendmentApproved` | `terms_amendment_approved` | `escrow_id`, `amendment_index`, `approved_by` | Every successful `approve_terms_amendment` |
| `TermsAmendmentFinalized` | `terms_amendment_finalized` | `escrow_id`, `amendment_index`, `new_hash` | The approval that completes both sides (emitted before `TermsAmendmentApproved`) |

### Release Delegates

A merchant can name one delegate (for example an agent or fulfilment service) who may release the escrow on their behalf.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `set_release_delegate` | `caller: Address`, `escrow_id: u64`, `delegate: Address` | `Result<(), Error>` | The merchant | Escrow is `Locked` or `Disputed` |
| `remove_release_delegate` | `caller: Address`, `escrow_id: u64` | `Result<(), Error>` | The merchant | Escrow exists (any status) |
| `approve_release_as_delegate` | `caller: Address`, `escrow_id: u64` | `Result<(), Error>` | The current delegate | Escrow is `Locked` |

- Setting a delegate replaces any existing one. The delegate is stored in `Escrow.release_delegate`.
- `approve_release_as_delegate` runs the normal release path: the release checks (release time, hold period, multisig approvals and so on) apply, the escrow fee is charged, and the funds go to the merchant (or the configured beneficiaries). The escrow becomes `Released`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `set_*` / `remove_*`: caller is not the merchant. `approve_release_as_delegate`: caller is not the delegate |
| `EscrowError::NotFound` | `200` | No escrow with this ID |
| `EscrowError::InvalidStatus` | `201` | `set_release_delegate`: escrow is not `Locked`/`Disputed`. `approve_release_as_delegate`: escrow is not `Locked` |
| `ActionError::ReleaseDelegateNotSet` | `334` | `approve_release_as_delegate`: no delegate is set |
| `ActionError::ApprovalsThresholdNotMet` | `314` | `approve_release_as_delegate`: a release multisig is configured and has too few approvals |

`approve_release_as_delegate` can also return every error the release checks return.

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `ReleaseDelegateSet` | `release_delegate_set` | `escrow_id`, `delegate`, `set_by` | `set_release_delegate` succeeds |
| `ReleaseDelegateRemoved` | `release_delegate_removed` | `escrow_id`, `removed_by` | `remove_release_delegate` succeeds (even if no delegate was set) |
| `DelegatedReleaseApproved` | `delegated_release_approved` | `escrow_id`, `approved_by` | `approve_release_as_delegate`, before the release; followed by the usual release events (`EscrowFeeCollected` when a fee applies, `EscrowReleased`, `EscrowStatusChanged`) |

### Merchant Acceptance

The merchant can record on-chain that they accept an escrow. Acceptance is one-way: it cannot be withdrawn.

| Function | Parameters | Returns | Who may call | Required state |
| --- | --- | --- | --- | --- |
| `merchant_accept_escrow` | `merchant: Address`, `escrow_id: u64` | `Result<(), Error>` | The escrow's merchant | Escrow exists and has not been accepted yet (status is not checked) |
| `get_merchant_acceptance` | `escrow_id: u64` | `Option<MerchantAcceptance>` (`None` until accepted) | Anyone | — |

`MerchantAcceptance { escrow_id, accepted, accepted_at: Option<u64> }` is stored on acceptance. Once accepted, the customer can no longer use `cancel_within_cooling_off` (it fails with `CoolingOffMerchantAccepted`, 239; see [Merchant Cooling-Off](#merchant-cooling-off-issue-878)). `ActionError::MerchantAcceptanceRequired` (323) is reserved for flows that require acceptance first; no public function returns it at the moment.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not the escrow's merchant |
| `EscrowError::NotFound` | `200` | No escrow with this ID |
| `ActionError::MerchantAlreadyAccepted` | `324` | The merchant has already accepted this escrow |

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `MerchantAccepted` | `merchant_accepted` | `escrow_id`, `merchant`, `accepted_at` | `merchant_accept_escrow` succeeds |

### `ActionError` codes 317–338

| Code | Variant | Returned by | Meaning |
| --- | --- | --- | --- |
| `317` | `MutualCancelAlreadyRequested` | `request_mutual_cancel` | The caller already requested a mutual cancel for this escrow |
| `318` | `MutualCancelNotRequested` | `withdraw_mutual_cancel` | The caller has no mutual-cancel request to withdraw |
| `319` | `HookNotFound` | `deregister_escrow_hook` | No hook with this ID |
| `320` | `HookNotOwnedBySubscriber` | `deregister_escrow_hook` | The hook belongs to a different subscriber |
| `321` | `MaxHooksPerEventReached` | `register_escrow_hook` | The event type already has the maximum number of hooks |
| `322` | `InvalidHookAddress` | `register_escrow_hook` | The subscriber contract did not answer the `ping` check |
| `323` | `MerchantAcceptanceRequired` | — (reserved) | The merchant must accept the escrow first; not returned by any public function yet |
| `324` | `MerchantAlreadyAccepted` | `merchant_accept_escrow` | The merchant already accepted this escrow |
| `325` | `InvalidTermsHash` | `approve_terms_amendment` | No terms amendment at the given index |
| `326` | `AmendmentRequiresBothParties` | — (reserved) | Defined but not returned by any function |
| `327` | `MerchantCreationPaused` | escrow creation functions | The merchant has paused new escrows |
| `328` | `ResolverMustBeDifferent` | `assign_third_party_resolver` | The resolver is the escrow's customer or merchant |
| `329` | `SettlementOfferAlreadyExists` | `propose_settlement_offer` | An unexpired settlement offer is already pending |
| `330` | `SettlementOfferNotFound` | `accept_settlement_offer`, `reject_settlement_offer` | No settlement offer for this escrow |
| `331` | `SettlementOfferExpired` | `accept_settlement_offer` | The offer's `expires_at` has passed |
| `332` | `SettlementOfferAlreadyAccepted` | `accept_settlement_offer` | The offer was already accepted |
| `333` | `InvalidSettlementAmount` | `propose_settlement_offer` | `customer_amount + merchant_amount != escrow.amount` |
| `334` | `ReleaseDelegateNotSet` | `approve_release_as_delegate` | The escrow has no release delegate |
| `335` | `MilestoneNotFound` | `propose_milestone_amendment` | No milestone with this ID in the vesting schedule |
| `336` | `MilestoneAmendmentAlreadyExists` | `propose_milestone_amendment` | An amendment is already stored for this milestone |
| `337` | `MilestoneAmendmentNotFound` | `accept_milestone_amendment`, `reject_milestone_amendment` | No amendment for this milestone |
| `338` | `MilestoneAmendmentAlreadyAccepted` | `accept_milestone_amendment` | The amendment was already accepted |

### `ActionError` codes 352–354 (issue #980)

| Code | Variant | Returned by | Meaning |
| --- | --- | --- | --- |
| `352` | `ResolverDeadlineNotPassed` | `revert_to_admin_resolution` | The resolver's `resolve_by` has not yet passed (`now <= resolve_by`) |
| `353` | `ResolverNotAssigned` | `revert_to_admin_resolution` | The escrow has no third-party resolver to revert from |
| `354` | `InvalidResolverDeadline` | `assign_third_party_resolver` | `resolve_by` is not later than the current ledger timestamp |

## Third-Party Dispute Resolvers: Deadline (issue #980)

An assigned third-party resolver has until `resolve_by` (a ledger timestamp) to resolve a dispute. While a resolver is assigned, only that resolver can call `resolve_dispute` or `resolve_dispute_split`. Once `resolve_by` has passed, anyone can call `revert_to_admin_resolution` to remove the resolver, which restores admin resolution.

### Functions

| Function | Parameters | Returns | Auth |
| --- | --- | --- | --- |
| `assign_third_party_resolver` | `caller: Address`, `escrow_id: u64`, `resolver: Address`, `resolve_by: u64` | `Result<(), Error>` | `caller` (customer or merchant) |
| `revert_to_admin_resolution` | `escrow_id: u64` | `Result<(), Error>` | None; callable by anyone |

- `assign_third_party_resolver` stores `resolve_by` on the resolver record. It must be later than the current ledger timestamp (`ActionError::InvalidResolverDeadline` otherwise).
- `revert_to_admin_resolution` requires the escrow to be `Disputed` (`ActionError::NotDisputed`), a resolver to be assigned (`ActionError::ResolverNotAssigned`), and `now > resolve_by` (`ActionError::ResolverDeadlineNotPassed` otherwise). It removes the resolver and emits `ResolverDeadlineMissed`. The escrow stays `Disputed`, so an admin can then call `resolve_dispute`.
- Both functions return `EscrowError::NotFound` (`200`) for an unknown `escrow_id`. Both fail with `BasicError::ContractPaused` (`103`) while the contract is paused.

### Events

| Event | Topic | Payload fields | Fires when |
| --- | --- | --- | --- |
| `ResolverDeadlineMissed` | `resolver_deadline_missed` | `escrow_id`, `resolver`, `resolve_by` | `revert_to_admin_resolution` succeeds |

---

## Contract Upgrades

| Function | Parameters | Returns | Auth |
|---|---|---|---|
| `upgrade` | `admin: Address`, `new_wasm_hash: BytesN<32>` | `Result<(), Error>` | `admin` (multisig admin; only when `required_signatures == 1`) |

`upgrade` calls `update_current_contract_wasm(new_wasm_hash)`. The contract address and all stored data are kept; the new code runs from the next invocation. When the multisig threshold is above 1, the direct call returns `Unauthorized` — instead propose `ActionType::UpgradeContract` with the 32-byte WASM hash as `data` via `propose_action`, collect approvals with `approve_action`, then `execute_action`.

**Errors:** `Unauthorized` (caller is not a multisig admin, multisig not initialized, threshold > 1, or proposal `data` is not 32 bytes), `MigrationInProgress` (115, a storage migration started with `begin_migration` is still running).

**Event:** `ContractUpgraded { old_schema_version, new_wasm_hash, upgraded_by }`.

**Upgrade sequence:**
1. Upload the new WASM (`stellar contract upload`) and note its hash.
2. Make sure no storage migration is in progress.
3. Call `upgrade` (or execute an `UpgradeContract` proposal). Keep the storage layout compatible.
4. If the new code changes the storage layout, run `begin_migration` and the batch migration functions from the new code.

## Storage TTL

Every state-changing entry point first extends the instance storage TTL, so the contract is not archived after quiet periods. Escrow keeps all its state in instance storage, so this one bump covers every entry.

| Constant | Value | Meaning |
|---|---|---|
| `INSTANCE_BUMP_THRESHOLD` | `30 * 17_280` ledgers (~30 days) | Extend only when the remaining TTL is below this |
| `INSTANCE_BUMP_AMOUNT` | `90 * 17_280` ledgers (~90 days) | TTL the instance is extended to |

17,280 ledgers ≈ one day at ~5s per ledger. If the contract sits idle for more than ~90 days its state must be restored before use.

## Admin Token Allowlist (Issue #881)

By default every token is accepted, preserving existing behaviour. Once an admin adds at least
one token, new escrows may only use tokens on the allowlist. Removing a token never changes an
existing escrow — it only affects future creations.

| Function | Parameters | Returns | Authorization / errors | Event |
|---|---|---|---|---|
| `add_escrow_token` | `env: Env`, `admin: Address`, `token: Address` | `Result<(), Error>` | `admin.require_auth()`, multisig admin required (`BasicError::NotAnAdmin`); `BasicError::ContractPaused` when paused | `EscrowTokenAdded { token, admin }` |
| `remove_escrow_token` | `env: Env`, `admin: Address`, `token: Address` | `Result<(), Error>` | Same as above; removing an unlisted token is a no-op | `EscrowTokenRemoved { token, admin }` |
| `get_escrow_tokens` | `env: Env` | `Vec<Address>` | Read-only; empty vector means unrestricted creation | None |

Creation errors: `EscrowError::TokenNotAllowed` (code `343`) is returned by every creation path —
`create_escrow`, `create_escrow_with_reference`, `create_escrow_with_beneficiaries`,
`create_escrow_with_multisig`, `create_escrow_from_template`, `create_escrow_batch` (per-entry
error code `343`), `create_multi_party_escrow`, `create_multi_token_escrow` (each token) and
recurring/tiered creation helpers — when a non-empty allowlist does not contain the token.

## Per-Merchant Exposure Limit (Issue #879)

Open exposure is tracked per `(merchant, token)` pair. It increases when an escrow is created and
is reduced when the escrow is released, refunded, cancelled, or fully released in stages. If no
limit is configured, creation is unrestricted.

| Function | Parameters | Returns | Authorization / errors | Event |
|---|---|---|---|---|
| `set_merchant_exposure_limit` | `env: Env`, `admin: Address`, `merchant: Address`, `token: Address`, `limit: i128` | `Result<(), Error>` | `admin.require_auth()`, multisig admin required (`BasicError::NotAnAdmin`); `BasicError::ContractPaused` when paused | `MerchantExposureLimitUpdated { merchant, token, limit, admin }` |
| `get_merchant_exposure_limit` | `env: Env`, `merchant: Address`, `token: Address` | `Option<i128>` | Read-only; `None` when no limit is set | None |
| `get_merchant_exposure` | `env: Env`, `merchant: Address`, `token: Address` | `i128` | Read-only; returns `0` when no escrow was ever created | None |

Creation fails with `EscrowError::ExposureLimitExceeded` (code `344`) when `current exposure +
amount` would exceed the configured limit. The check applies to `create_escrow` and its variants,
templates, batch entries (per-entry error code `344`), and child escrows.

## Escrow Status History (Issue #880)

Every transition that publishes `EscrowStatusChanged` also appends an entry to a per-escrow bounded
history. When `MAX_STATUS_HISTORY` (10) is reached, the oldest entry is dropped. History is
read-only through the getter; no additional errors or events are introduced (the existing
`EscrowStatusChanged { escrow_id, old_status, new_status, changed_by, timestamp }` event is emitted
as before).

| Function | Parameters | Returns | Notes |
|---|---|---|---|
| `get_escrow_status_history` | `env: Env`, `escrow_id: u64` | `Vec<EscrowStatusEntry>` | Read-only; empty for unknown ids. Entries are chronological (oldest first). |

`EscrowStatusEntry { status: EscrowStatus, changed_by: Address, timestamp: u64 }` records the new
status, the address that performed the transition, and the ledger timestamp of the change. The
history is written on release (`release_escrow`) and refund (`refund_escrow_to`), mirroring each
`EscrowStatusChanged` event.

## Minimum Escrow Amount Per Token (Issue #882)

An unset minimum means no minimum is enforced, preserving existing behaviour.

| Function | Parameters | Returns | Authorization / errors | Event |
|---|---|---|---|---|
| `set_min_escrow_amount` | `env: Env`, `admin: Address`, `token: Address`, `min_amount: i128` | `Result<(), Error>` | `admin.require_auth()`, multisig admin required (`BasicError::NotAnAdmin`); `BasicError::ContractPaused` when paused | `MinEscrowAmountUpdated { token, min_amount, admin }` |
| `get_min_escrow_amount` | `env: Env`, `token: Address` | `Option<i128>` | Read-only; `None` when unset | None |

Any creation with `amount < min_amount` fails with `EscrowError::AmountBelowMinimum` (code `345`).
The check is applied to every creation path: single escrows and their reference/beneficiary/multisig
variants, templates and recurring schedules, batch entries (per-entry error code `345`),
multi-party escrows, every token of a multi-token escrow, and child escrows.

## Release with Tip (Issue #996)

A customer who is happy with a delivery can release the escrow and tip the merchant in one call.
`release_escrow` is unchanged and still pays exactly the escrowed amount.

| Function | Parameters | Returns | Authorization / errors | Event |
|---|---|---|---|---|
| `release_escrow_with_tip` | `env: Env`, `customer: Address`, `escrow_id: u64`, `tip_amount: i128` | `Result<(), Error>` | `customer.require_auth()`; `BasicError::ContractPaused` when paused; `ActionError::InvalidTipAmount` (code `349`) when `tip_amount <= 0`; `EscrowError::NotFound` when the escrow does not exist; `BasicError::Unauthorized` when `customer` is not the escrow's customer or is an observer | `EscrowReleased` (with `tip_amount`) and the usual release events |

- The tip is transferred from `customer` to the escrow's `merchant` in the escrow's token, before the
  escrow payout. If the customer's balance is insufficient, the transfer fails and the release is
  rolled back.
- Tips are **fee-exempt**: the platform fee is computed on `escrow.amount` only, and no fee is taken
  from `tip_amount`. The merchant receives `escrow.amount - fee + tip_amount`.
- The release is processed as an early release, so the release timestamp and minimum hold period do
  not block it. Multi-signature release approvals, if configured, are still required.
- A tip is paid to the merchant even when the escrow has beneficiary shares. The tip does not count
  toward `escrow.amount` in `EscrowAnalytics` or `get_escrow_analytics`.

`EscrowReleased` now carries a `tip_amount: i128` field. It is `0` for every release that does not
use `release_escrow_with_tip`, including `release_escrow`, batch releases, and timelocked or
delegated releases.

```rust
client.release_escrow_with_tip(&customer, &escrow_id, &50_0000000);
```

## Revocable Vesting (Issue #993)

A vesting schedule can be created as revocable so the funder (customer) can stop it, for example when an employment relationship ends. `create_vesting_escrow` takes a `revocable: bool` argument as its last parameter. Schedules created with `false` cannot be revoked.

| Function | Parameters | Returns | Authorization / errors | Event |
|---|---|---|---|---|
| `create_vesting_escrow` | `customer`, `merchant`, `amount`, `token`, `cliff_timestamp`, `end_timestamp`, `milestones: Vec<VestingMilestone>`, `revocable: bool` | `Result<u64, Error>` | Unchanged, plus `revocable` stored on the schedule | `VestingScheduleCreated` |
| `revoke_vesting` | `env: Env`, `funder: Address`, `escrow_id: u64` | `Result<(), Error>` | `funder.require_auth()`; `BasicError::ContractPaused` when paused; `EscrowError::NotFound` when the vesting schedule does not exist; `BasicError::Unauthorized` when `funder` is not the escrow's customer; `ActionError::VestingNotRevocable` (code `350`) when the schedule is not revocable; `EscrowError::AlreadyProcessed` when the schedule was already revoked | `VestingRevoked` |

- The merchant (beneficiary) receives the vested amount that has not been released yet. The customer (funder) receives the rest of the unreleased total. Together the two payouts equal `total_amount - released_amount` at the time of revocation.
- Revocation is allowed at any time, including before the cliff. Before the cliff nothing has vested, so the whole amount goes back to the customer.
- After revocation, `get_releasable_amount` returns `0` and `release_vested_amount` fails with `EscrowError::AlreadyProcessed`. The schedule cannot be revoked again.
- Revocation does not move the escrow's `EscrowStatus`. Vesting funds are paid out from the contract balance, as they are by `release_vested_amount`.

`VestingRevoked` carries the two amounts:

| Field | Type | Meaning |
|---|---|---|
| `escrow_id` | `u64` | The revoked escrow |
| `paid_to_beneficiary` | `i128` | Vested-but-unreleased amount paid to the merchant |
| `returned_to_funder` | `i128` | Remaining unreleased amount returned to the customer |

```rust
client.revoke_vesting(&customer, &escrow_id);
```

## Per-Token Escrow Analytics (Issue #992)

`get_escrow_analytics` mixes every token into one volume figure. The per-token counters below give
volume, released and refunded amounts for each token separately. They are additional: the totals
returned by `get_escrow_analytics` are unchanged.

| Function | Parameters | Returns | Authorization / errors | Event |
|---|---|---|---|---|
| `get_escrow_analytics_by_token` | `env: Env`, `token: Address` | `TokenEscrowAnalytics` | Read-only; never fails. A token with no recorded activity returns all-zero counters | None |

`TokenEscrowAnalytics` fields, in the token's base units:

| Field | Type | Meaning |
|---|---|---|
| `volume` | `i128` | Sum of amounts locked into escrows in this token |
| `released` | `i128` | Sum of amounts paid out to merchants in this token, from full releases, partial releases and multi-token releases |
| `refunded` | `i128` | Sum of amounts returned to customers in this token, from refunds and multi-token cancellations |

- Multi-token escrows update each token's counters separately: `create_multi_token_escrow` adds
  each entry's amount to that token's `volume`, `release_multi_token_escrow` adds each entry to
  `released`, and `cancel_multi_token_escrow` adds each entry to `refunded`.
- For single-token escrows, `volume` is updated by every creation that goes through the shared
  creation path (`create_escrow` and its variants, child escrows) and by `create_escrow_batch`
  (per entry). `released` is updated by every full release, including `release_escrow_with_tip`,
  batch releases and delegated or approved releases, because they all share one release path.
  It is also updated by `release_partial`. `refunded` is updated by `refund_escrow` and
  `refund_escrow_to`.
- Other cancellation paths (cooling-off cancellation, hashlock refunds, multi-party cancellation) do
  not update the per-token counters.
- The tip paid by `release_escrow_with_tip` is not counted, as with the global totals.

This feature adds no error codes and emits no events.

```rust
let usdc = client.get_escrow_analytics_by_token(&usdc_token);
let released_usdc = usdc.released;
```

## Solvency

### `get_token_liabilities(token) -> i128`

Read-only. Returns what the contract records as owed in `token`: escrow principal still locked (`volume - released - refunded` from `get_escrow_analytics_by_token`, floored at 0), plus escrow fees accumulated in `token` and not yet withdrawn. Used by the admin coordinator's `check_solvency`. No errors, no events.
