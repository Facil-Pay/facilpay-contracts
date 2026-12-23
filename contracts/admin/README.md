# Admin Contract

Part of the [FacilPay smart contracts](../../README.md) suite on Stellar/Soroban.

## Purpose

The admin contract gates privileged operations across the other contracts. It acts as a central authority that can coordinate emergency actions — such as pausing and unpausing the payment, escrow, and refund contracts in a single Soroban call, or pausing one named function on one child contract — and can update the child contract addresses it points at.

## Role & Permission Model

The contract defines several distinct roles:

### Admin Set (multisig)

- Privileged calls are controlled by an **admin set** with a **signature threshold** (see [Multisig Admin](#multisig-admin)).
- `initialize(admin, pauser, payment_contract, escrow_contract, refund_contract)` creates a one-member set `[admin]` with threshold 1.
- Calling `initialize` a second time returns `Error::AlreadyInitialized`.
- The admin address must authorize the `initialize` call via Soroban authentication (`require_auth()`).
- Only admin-set members may update child contract addresses, upgrade the coordinator, or change the admin set.
- `get_admin()` returns the first member of the set.

### Roles (Upgrader, Treasurer, Operator) (#878)

The contract supports three roles that can be granted via multisig proposals:

- **Upgrader**: Can execute contract upgrades via proposals (`AdminAction::Upgrade` and `AdminAction::UpgradeChildren`).
- **Treasurer**: Can perform routine fee withdrawals and financial operations.
- **Operator**: Can pause/unpause the platform in emergencies. Maps to the pauser set.

On initialization, the initial admin receives all three roles. Roles are managed through `grant_role` and `revoke_role`.

### Pauser Set (#820)

- The pauser is now a **set** of addresses (bounded to `MAX_PAUSERS` = 10), managed by proposals.
- Any pauser can call `emergency_pause_all` and `emergency_pause_function`.
- Only an admin-set member can call `emergency_unpause_all` (requires threshold approval).
- The pauser set is managed through the `Operator` role. Use `add_pauser` and `remove_pauser` for convenience.
- The pauser addresses must also be admin/multisig members of each child contract.

### Permission Checks

Every privileged function performs two authorization checks:

1. **Authentication** — the caller must pass Soroban's `require_auth()` for the supplied address.
2. **Authorization** — the caller's address must match the stored role address exactly (admin or pauser, depending on the function). A mismatch returns `Error::Unauthorized`.

### Privileged Operations

| Function | Description | Role Required |
|---|---|---|
| `initialize(admin, pauser, payment_contract, escrow_contract, refund_contract)` | Configures the contract with the admin, pauser, and child contract addresses. Grants all roles to admin. | Admin (sets all roles) |
| `emergency_pause_all(pauser, reason, max_pause_seconds, reason_code)` | Pauses the payment, escrow, and refund contracts in one call, optionally with an expiry. See [Bounded Emergency Pause](#bounded-emergency-pause). | Pauser (Operator role) |
| `emergency_unpause_all(admin, pauser)` | Unpauses all children and clears pause expiry. Requires both admin member and pauser authorization. | Admin member + Pauser |
| `extend_emergency_pause(admin, additional_seconds)` | Pushes back the expiry of a bounded pause before it is reached. | Admin member (any threshold) |
| `expire_emergency_pause()` | Unpauses all children once a bounded pause has reached its expiry. | Anyone (children check pauser) |
| `emergency_pause_function(pauser, target, function_name, reason, reason_code)` | Pauses one function on the targeted child contract only. | Pauser (Operator role) |
| `emergency_unpause_function(pauser, target, function_name)` | Unpauses one function on the targeted child contract only. | Pauser (Operator role) |
| `grant_role(admin, role, account)` | Grants a role (Upgrader, Treasurer, Operator) to an account via proposal. | Admin member |
| `revoke_role(admin, role, account)` | Revokes a role from an account via proposal. | Admin member |
| `add_pauser(admin, pauser)` | Adds a pauser to the pauser set via proposal. | Admin member |
| `remove_pauser(admin, pauser)` | Removes a pauser from the pauser set via proposal. | Admin member |
| `set_proposal_ttl(admin, seconds)` | Sets the proposal TTL (time-to-live) via proposal. | Admin member |
| `queue_admin_change(admin, admins, threshold)` | Queues an admin set change for delayed execution. | Admin member |
| `cancel_admin_change(admin)` | Cancels a pending admin change. | Admin member |
| `apply_admin_change(admin)` | Applies a pending admin change after the delay. | Admin member |
| `set_admin_change_delay(admin, delay_seconds)` | Sets the admin change delay. | Admin member |
| `set_payment_contract(admin, payment_contract)` | Updates the stored payment contract address. | Admin member, threshold 1 only |
| `set_escrow_contract(admin, escrow_contract)` | Updates the stored escrow contract address. | Admin member, threshold 1 only |
| `set_refund_contract(admin, refund_contract)` | Updates the stored refund contract address. | Admin member, threshold 1 only |
| `upgrade(admin, new_wasm_hash)` | Replaces the coordinator WASM. | Admin member, threshold 1 only |
| `upgrade_children(admin, payment_hash, escrow_hash, refund_hash)` | Pauses, upgrades and unpauses all three child contracts in one call. | Admin member, threshold 1 only |
| `set_admins(admin, admins, threshold)` | Replaces the admin set and threshold. | Admin member, threshold 1 only |
| `propose_action(proposer, action, description_hash)` | Proposes a privileged action with an optional hash of its off-chain rationale. | Admin member |
| `approve_action(approver, proposal_id)` | Approves an open proposal. | Admin member |
| `execute_action(executor, proposal_id)` | Runs a proposal that has reached the threshold. | Admin member |

### Read-Only Operations

| Function | Description | Returns |
|---|---|---|
| `get_admins()` | The admin set. `NotInitialized` before `initialize`. | `Vec<Address>` |
| `get_threshold()` | The signature threshold. `NotInitialized` before `initialize`. | `u32` |
| `get_pauser()` | The first pauser address (backwards compatibility). `NotInitialized` before `initialize`. | `Address` |
| `get_pausers()` | The set of all pausers (Operator role holders). | `Vec<Address>` |
| `has_role(role, account)` | Checks if an account has a specific role. | `bool` |
| `get_role_count(role)` | Returns the count of accounts with a role. | `u32` |
| `get_proposal_ttl()` | The current proposal TTL in seconds. | `u64` |
| `get_pending_admin_change()` | The pending admin change, if any. | `Option<PendingAdminChange>` |
| `get_admin_change_delay()` | The current admin change delay in seconds. | `u64` |
| `get_contracts()` | The stored child contract addresses. `NotInitialized` before `initialize`. | `ContractAddresses` containing `payment`, `escrow`, `refund` |
| `get_proposal(proposal_id)` | A proposal by id. `ProposalNotFound` if unknown. | `AdminProposal` |
| `get_emergency_pause_expiry()` | When the current bounded pause may be expired, or `None` if no bounded pause is in effect. | `Option<u64>` |
| `get_incident_log(offset, limit)` | A page of the emergency-action incident log, oldest first. See [Incident Log](#incident-log). | `Vec<IncidentEntry>` |
| `get_incident_count()` | Total number of incident log entries. | `u64` |
| `get_incident_count_by_reason(reason)` | Number of incident log entries with the given reason code. | `u64` |
| `get_schema_version()` | The coordinator's own schema version (`ADMIN_SCHEMA_VERSION`). | `u32` |
| `get_platform_versions()` | The coordinator's version and each child's `get_schema_version`. See [Platform Versions](#platform-versions). | `PlatformVersions` |
| `check_solvency(token)` | Each child's balance of `token` against what it records as owed in `token`. Never panics on a deficit. See [Solvency Check](#solvency-check). | `Vec<ChildSolvency>` |
| `get_platform_status()` | Returns the current pause state of all three child contracts. If a child contract is unreachable, it is reported as `Unknown` rather than causing a panic. | `PlatformStatus` containing the address and pause status of each child. |

### `PlatformStatus` Return Type

The `get_platform_status()` function returns a `PlatformStatus` struct containing:

```
pub struct PlatformStatus {
    pub payment: ChildContractStatus,
    pub escrow: ChildContractStatus,
    pub refund: ChildContractStatus,
}
```

Each field is a `ChildContractStatus` enum that can be:

- `Payment(Address, bool)` — payment contract address and globally_paused flag
- `Escrow(Address, bool)` — escrow contract address and globally_paused flag
- `Refund(Address, bool)` — refund contract address and globally_paused flag
- `Unknown(Address)` — contract address is known but unreachable (no panic)

### Error Codes

| Code | Constant | Description |
|---|---|---|
| 1 | `AlreadyInitialized` | `initialize` was called more than once. |
| 2 | `NotInitialized` | A privileged function was called before `initialize`. |
| 3 | `Unauthorized` | The caller's address does not match the stored admin or pauser. |
| 4 | `InvalidFunctionName` | `emergency_pause_function` / `emergency_unpause_function` was called with an empty `function_name`. |
| 5 | `InvalidAdminSet` | The admin set is empty, has duplicates, or has more than `MAX_ADMINS` (20) members. |
| 6 | `InvalidThreshold` | The threshold is 0 or greater than the number of admins. |
| 7 | `ProposalNotFound` | No proposal has the given id. |
| 8 | `ProposalExpired` | The proposal's `expires_at` has passed. |
| 9 | `ProposalAlreadyExecuted` | The proposal has already been executed. |
| 10 | `AlreadyApproved` | The approver has already approved this proposal. |
| 11 | `ThresholdNotMet` | `execute_action` was called with fewer valid approvals than the threshold. |
| 12 | `MultisigRequired` | A direct privileged call was made while the threshold is above 1; use a proposal instead. |
| 13 | `NoPauseExpiry` | `extend_emergency_pause` / `expire_emergency_pause` was called with no bounded pause in effect. |
| 14 | `PauseNotExpired` | `expire_emergency_pause` was called before the pause expiry. |
| 15 | `PauseExpired` | `extend_emergency_pause` was called at or after the pause expiry. |
| 16 | `InvalidPauseDuration` | `max_pause_seconds` is `Some(0)`, `additional_seconds` is 0, or the new expiry overflows `u64`. |
| 17 | `ProposalCancelled` | The proposal was cancelled by `cancel_proposal`. |
| 18 | `CancellationNotAllowed` | Caller is neither the proposer nor backed by a threshold of current admin approvals. |
| 19 | `ApprovalNotFound` | `revoke_approval` was called by an admin who had not approved the proposal. |
| 20 | `InvalidPagination` | A proposal listing was requested with `limit == 0`. |
| 21 | `NoQueuedUpgrade` | No queued upgrade exists for the child contract. |
| 22 | `UpgradeTooEarly` | `execute_child_upgrade` was called before `execute_after`. |
| 23 | `UpgradeVetoed` | The queued upgrade was cancelled by the required number of vetoes. |
| 24 | `InvalidUpgradeConfig` | Invalid veto threshold, or the queued upgrade timestamp overflowed. |
| 25 | `AlreadyVetoed` | The same admin tried to veto a queued upgrade twice. |
| 26 | `CoordinatorNotChildAdmin` | A `SetPaymentFee` / `SetEscrowFee` action targets a child whose multisig admin list does not include the coordinator's address. |
| 27 | `InvalidFeeSettings` | Fee settings out of range: `fee_bps` above 10000 (or negative for escrow), negative `min_fee` / `max_fee`, or `max_fee < min_fee`. |
| 28 | `InvalidBatch` | An `AdminAction::Batch` is empty or holds more than `MAX_BATCH_ACTIONS` (10) actions. |
| 29 | `NestedBatch` | An `AdminAction::Batch` contains another `Batch`. |

## Multisig Admin

Privileged coordinator calls (child contract setters, `upgrade`, and changing the admin set) are controlled by an admin set with a signature threshold.

### Direct calls vs. proposals

- While the threshold is **1**, any admin member may call `set_payment_contract`, `set_escrow_contract`, `set_refund_contract`, `upgrade`, `upgrade_children` and `set_admins` directly. This is how a freshly initialized coordinator bootstraps a multisig.
- Once the threshold is **above 1**, those direct calls fail with `MultisigRequired`, and the action must go through `propose_action` → `approve_action` → `execute_action`.

### `AdminAction`

| Variant | Effect when executed |
|---|---|
| `SetPaymentContract(Address)` | Updates the stored payment contract. |
| `SetEscrowContract(Address)` | Updates the stored escrow contract. |
| `SetRefundContract(Address)` | Updates the stored refund contract. |
| `Upgrade(BytesN<32>)` | Replaces the coordinator WASM (emits `AdminContractUpgraded` with `upgraded_by` = executor). |
| `SetAdmins(Vec<Address>, u32)` | Replaces the admin set and threshold (emits `AdminSetUpdated`). |
| `UpgradeChildren(BytesN<32>, BytesN<32>, BytesN<32>)` | Upgrades the payment, escrow and refund contracts (in that order of hashes) exactly like `upgrade_children`, with `upgraded_by` = executor. If any child call fails, the whole `execute_action` reverts and the proposal stays unexecuted. |
| `SetPaymentFee(PaymentFeeSettings)` | Replaces the payment contract's `FeeConfig`. See [Child Fee Actions](#child-fee-actions). |
| `SetEscrowFee(EscrowFeeSettings)` | Replaces the escrow contract's global `EscrowFeeConfig`. See [Child Fee Actions](#child-fee-actions). |
| `WithdrawChildFees(Address, Address)` | Withdraws every child's fees in `token` (first field) to `treasury` (second field); a failing child is reported, not fatal. See [Child Fee Withdrawal](#child-fee-withdrawal). |
| `Batch(Vec<AdminAction>)` | Runs 1–10 actions in order, all or none. See [Batched Actions](#batched-actions). |

### `set_admins(admin, admins, threshold)`

| Parameter | Type | Description |
|---|---|---|
| `admin` | `Address` | Current admin member. Must authorize. |
| `admins` | `Vec<Address>` | New admin set: 1–20 unique addresses. |
| `threshold` | `u32` | Approvals needed to execute, `1..=admins.len()`. |

Errors: `NotInitialized`, `Unauthorized`, `MultisigRequired`, `InvalidAdminSet`, `InvalidThreshold`. Event: `AdminSetUpdated`.

### `propose_action(proposer, action, description_hash) -> u64`

Creates a proposal and records the proposer's approval. The proposal expires `PROPOSAL_TTL_SECONDS` (7 days) after creation. `SetAdmins`, `SetPaymentFee`, `SetEscrowFee` and `Batch` proposals (including every action inside a batch) are validated up front.

| Parameter | Type | Description |
|---|---|---|
| `proposer` | `Address` | Admin member creating the proposal; must authorize. |
| `action` | `AdminAction` | Privileged action to execute after approval. |
| `description_hash` | `Option<BytesN<32>>` | Optional SHA-256 hash of the off-chain rationale/review for the proposal. Stored on the proposal and emitted in the event; `None` when no rationale is linked. |

Errors: `NotInitialized`, `Unauthorized`, `InvalidAdminSet`, `InvalidThreshold`, `InvalidFeeSettings`, `InvalidBatch`, `NestedBatch`. Event: `AdminProposalCreated`. Proposals stored before this parameter was added remain readable and report `description_hash: None`.

### `approve_action(approver, proposal_id)`

Adds an approval. Errors: `NotInitialized`, `Unauthorized`, `ProposalNotFound`, `ProposalAlreadyExecuted`, `ProposalExpired`, `AlreadyApproved`. Event: `AdminProposalApproved`.

### `execute_action(executor, proposal_id)`

Runs the action if approvals from **current** admin members reach the threshold. Approvals from addresses removed from the set since they approved do not count. Each proposal runs at most once.

Errors: `NotInitialized`, `Unauthorized`, `ProposalNotFound`, `ProposalAlreadyExecuted`, `ProposalExpired`, `ThresholdNotMet`, `CoordinatorNotChildAdmin`. Any error, from the coordinator or from a child it calls, reverts the whole call and leaves the proposal unexecuted. Event: `AdminProposalExecuted`, plus the action's own event where it has one (`AdminContractUpgraded`, `AdminSetUpdated`, `ChildFeeConfigured`, `ChildFeesWithdrawn`, `AdminBatchExecuted`).

### `AdminProposal`

```rust
pub struct AdminProposal {
    pub id: u64,
    pub action: AdminAction,
    pub proposer: Address,
    pub approvals: Vec<Address>,
    pub created_at: u64,
    pub expires_at: u64, // created_at + PROPOSAL_TTL_SECONDS; open while now <= expires_at
    pub executed: bool,
    pub description_hash: Option<BytesN<32>>, // off-chain rationale hash (#875)
}
```

### Multisig events

| Event | Fields | Emitted by |
|---|---|---|
| `AdminProposalCreated` | `proposal_id: u64`, `proposer: Address`, `action: AdminAction`, `expires_at: u64`, `description_hash: Option<BytesN<32>>` | `propose_action` |
| `AdminProposalApproved` | `proposal_id: u64`, `approver: Address`, `approvals: u32` | `approve_action` |
| `AdminProposalExecuted` | `proposal_id: u64`, `executed_by: Address` | `execute_action` |
| `AdminSetUpdated` | `admins: Vec<Address>`, `threshold: u32` | `set_admins`, executed `SetAdmins` proposals |

### Upgrading from a single-admin deployment

A coordinator initialized before multisig support only stored `Admin`. After upgrading, it is treated as a one-member set with threshold 1 until `set_admins` is called.

## Platform Versions

`get_platform_versions() -> PlatformVersions` returns the coordinator's schema version and each child's `get_schema_version()` in one call, so operators can check a deployment without querying each child.

```rust
pub struct PlatformVersions {
    pub admin: u32,           // ADMIN_SCHEMA_VERSION
    pub payment: Option<u32>,
    pub escrow: Option<u32>,
    pub refund: Option<u32>,
}
```

- No parameters, no auth.
- **Never fails:** a child whose address is not set (for example before `initialize`), or whose call fails, is reported as `None` instead of reverting.
- Errors: none. Events: none.

## Bounded Emergency Pause

A forgotten emergency pause could otherwise freeze the platform indefinitely. `emergency_pause_all` can be given a maximum duration, after which anyone may lift the pause.

### `emergency_pause_all(pauser, reason, max_pause_seconds, reason_code)`

| Parameter | Type | Description |
|---|---|---|
| `pauser` | `Address` | Must authorize the call and match the stored pauser. |
| `reason` | `String` | Human-readable reason, passed to each child's `pause_contract`. |
| `max_pause_seconds` | `Option<u64>` | `Some(n)`: the pause may be expired once the ledger timestamp reaches `now + n`. `None`: no expiry; any expiry left by an earlier pause is cleared. |
| `reason_code` | `IncidentReason` | Structured reason for aggregation/alerts: `SecurityExploit`, `OracleFailure`, `ChildUpgrade`, `Maintenance` or `Other`. Stored on the incident entry and emitted in the pause events. |

Errors: `NotInitialized`, `Unauthorized`, `InvalidPauseDuration` (`Some(0)` or overflow). Calling it again while paused replaces the expiry.

### `extend_emergency_pause(admin, additional_seconds) -> u64`

Moves the expiry forward by `additional_seconds` and returns the new expiry. Allowed only while `now < expiry`. Any single admin-set member may extend, even when the threshold is above 1, because extending only keeps the platform paused, and the pauser can still lift the pause at any time with `emergency_unpause_all`.

| Parameter | Type | Description |
|---|---|---|
| `admin` | `Address` | Admin-set member. Must authorize. |
| `additional_seconds` | `u64` | Seconds to add to the current expiry. Must be non-zero. |

Errors: `NotInitialized`, `Unauthorized`, `NoPauseExpiry`, `PauseExpired`, `InvalidPauseDuration`. Event: `EmergencyPauseExtended`.

### `expire_emergency_pause()`

Once `now >= expiry`, calls `unpause_contract(pauser)` on the payment, escrow and refund contracts, clears the expiry and emits `EmergencyPauseAutoExpired`. The pause is no longer bounded afterwards, so a second call returns `NoPauseExpiry`.

The coordinator does not check who calls it. Each child contract still checks the **pauser's** authorization on its own `unpause_contract` call. The transaction must therefore carry the pauser's authorization entries for those three child calls. Those calls are not the root of the call tree, so the entries are non-root authorizations. The pauser can sign them in advance so that a keeper or any other account can submit the transaction. A signature can only be valid for as long as the network's maximum signature-expiration window allows.

Errors: `NoPauseExpiry`, `PauseNotExpired`, `NotInitialized`. Event: `EmergencyPauseAutoExpired`.

`emergency_unpause_all` also clears the expiry, so a pause the pauser lifts manually cannot be "expired" later.

### Events

| Event | Fields | Emitted by |
|---|---|---|
| `EmergencyPauseExtended` | `extended_by: Address`, `previous_expires_at: u64`, `new_expires_at: u64` | `extend_emergency_pause` |
| `EmergencyPauseAutoExpired` | `expires_at: u64`, `unpaused_at: u64` | `expire_emergency_pause` |

`EmergencyPauseAutoExpired` is distinct from the children's own unpause events, so indexers can tell an automatic expiry from a manual `emergency_unpause_all`.

## Function-Level Emergency Pause

Incident response sometimes needs to disable a single operation (for example refund processing) without halting the whole platform. The admin contract fans a function-level pause out to exactly one child contract.

### `ChildKind`

| Variant | Target |
|---|---|
| `Payment` | The stored payment contract |
| `Escrow` | The stored escrow contract |
| `Refund` | The stored refund contract |

### `emergency_pause_function(pauser, target, function_name, reason, reason_code)`

Calls `pause_function(pauser, function_name, reason)` on the child selected by `target`. Other functions on that child, and all other child contracts, are left untouched; nothing is globally paused.

| Parameter | Type | Description |
|---|---|---|
| `pauser` | `Address` | Must authorize the call and match the stored pauser. |
| `target` | `ChildKind` | Which child contract to act on. |
| `function_name` | `String` | Name of the child function to pause, e.g. `"process_refund"`. Must be non-empty. |
| `reason` | `String` | Human-readable reason, recorded in the child's pause history. The escrow contract rejects an empty reason. |
| `reason_code` | `IncidentReason` | Structured reason code (`SecurityExploit`, `OracleFailure`, `ChildUpgrade`, `Maintenance`, `Other`), stored on the incident entry and included in `EmergencyFunctionPausedEvent` and `IncidentLogged`. |

Errors: `NotInitialized`, `Unauthorized`, `InvalidFunctionName`. If the child contract rejects the call (for example because the pauser is not one of its admins), the whole transaction fails.

### `emergency_unpause_function(pauser, target, function_name)`

Calls `unpause_function(pauser, function_name)` on the child selected by `target`.

| Parameter | Type | Description |
|---|---|---|
| `pauser` | `Address` | Must authorize the call and match the stored pauser. |
| `target` | `ChildKind` | Which child contract to act on. |
| `function_name` | `String` | Name of the child function to unpause. Must be non-empty. |

Errors: `NotInitialized`, `Unauthorized`, `InvalidFunctionName`.

### Events

In addition to the child contract's own `FunctionPausedEvent` / `FunctionUnpausedEvent`, the admin contract emits:

| Event | Fields | Emitted by |
|---|---|---|
| `EmergencyFunctionPausedEvent` | `target: ChildKind`, `function_name: String`, `paused_by: Address`, `reason: String`, `paused_at: u64`, `reason_code: IncidentReason` | `emergency_pause_function` |
| `EmergencyFunctionUnpausedEvent` | `target: ChildKind`, `function_name: String`, `unpaused_by: Address`, `unpaused_at: u64` | `emergency_unpause_function` |

`EmergencyFunctionUnpausedEvent` is published under the topic `emergency_fn_unpaused`.

## Incident Log

`IncidentReason` is the structured reason code introduced with these pause calls (#876):

```rust
pub enum IncidentReason {
    SecurityExploit, // code 0
    OracleFailure,   // code 1
    ChildUpgrade,    // code 2
    Maintenance,     // code 3
    Other,           // code 4
}
```

`emergency_pause_all` and `emergency_pause_function` accept a free-form `reason: String` (still passed to child contracts) plus a `reason_code: IncidentReason`. The code is included in `EmergencyFunctionPausedEvent` and `IncidentLogged`, stored as a numeric code on the incident entry, and counted by `get_incident_count_by_reason`. Other incident-producing functions record `Other`.

Post-incident reviews need a lasting record of every emergency action. The coordinator appends an `IncidentEntry` to a log in **persistent storage** each time one of these succeeds:

| Function | `action` | `target` | `function` | `reason` | `actor` |
|---|---|---|---|---|---|
| `emergency_pause_all` | `PauseAll` | `AllChildren` | `None` | the supplied reason | `Some(pauser)` |
| `emergency_unpause_all` | `UnpauseAll` | `AllChildren` | `None` | empty | `Some(pauser)` |
| `extend_emergency_pause` | `ExtendPause` | `AllChildren` | `None` | empty | `Some(admin)` |
| `expire_emergency_pause` | `PauseAutoExpired` | `AllChildren` | `None` | empty | `None` (anyone may call it) |
| `emergency_pause_function` | `PauseFunction` | `Child(target)` | `Some(function_name)` | the supplied reason | `Some(pauser)` |
| `emergency_unpause_function` | `UnpauseFunction` | `Child(target)` | `Some(function_name)` | empty | `Some(pauser)` |

Calls that fail (wrong caller, invalid arguments, a child rejecting the call) revert and leave no entry. Entries are never edited or removed.

### `IncidentEntry`

| Field | Type | Description |
|---|---|---|
| `id` | `u64` | Sequential ID, starting at 1. |
| `action` | `IncidentAction` | `PauseAll`, `UnpauseAll`, `ExtendPause`, `PauseAutoExpired`, `PauseFunction` or `UnpauseFunction`. |
| `target` | `IncidentTarget` | `AllChildren` for platform-wide actions, or `Child(ChildKind)` for function-level ones. |
| `function` | `Option<String>` | The child function, for function-level actions. |
| `reason` | `String` | The reason supplied with the action, or empty if the action takes none. |
| `actor` | `Option<Address>` | Who performed the action. `None` for a permissionless auto-expiry. |
| `at` | `u64` | Ledger timestamp of the action. |
| `reason_code` | `Option<u32>` | Structured reason code (0–4, see `IncidentReason` above). `None` for entries created before reason codes existed; those entries remain readable. |

### `get_incident_log(offset, limit) -> Vec<IncidentEntry>`

| Parameter | Type | Description |
|---|---|---|
| `offset` | `u64` | Number of entries to skip from the oldest. |
| `limit` | `u32` | Maximum number of entries to return. Capped at `MAX_INCIDENT_PAGE` (50). |

Returns entries in ID order. Returns an empty vector when `offset >= get_incident_count()` or `limit` is 0. Read-only, needs no authorization, and has no errors. To read the whole log, page with `offset += limit` until fewer than `limit` entries come back.

### `get_incident_count() -> u64`

The number of entries in the log. Read-only, no errors.

### `get_incident_count_by_reason(reason: IncidentReason) -> u64`

Returns the number of entries recorded with the given structured reason code. Read-only, no errors.

### Events

| Event | Fields | Emitted by |
|---|---|---|
| `IncidentLogged` | `incident_id: u64`, `action: IncidentAction`, `at: u64`, `reason_code: IncidentReason` | Every function that appends an entry, after its own event |

## Security Considerations

- Use an admin set with a threshold above 1 in production so no single key can rewire or upgrade the platform. The pauser is intentionally a single key; it should still be a multi-sig or governance contract address where possible.
- Because `emergency_pause_all` halts all child contracts, the pauser key should be treated as a high-value credential and stored securely (e.g., in a hardware wallet or threshold-signing scheme).
- The pauser must be an admin/multisig member of each child contract, otherwise the child's `pause_contract` call rejects it.
- The child contract addresses are **mutable**: the admin can point the contract at new payment, escrow, or refund contracts via `set_payment_contract`, `set_escrow_contract`, and `set_refund_contract`. Review these setters carefully, as they redirect all future emergency calls.
- The admin set can be changed through `set_admins` (threshold 1) or a `SetAdmins` proposal. The pauser role is permanent. Review deployment scripts carefully before calling `initialize`.
- There is no recovery path if admin keys are lost. Only admin-set members can change the admin set, and only if enough of them remain to meet the threshold. The contract records no admin activity and has no recovery address or inactivity timeout. If too few admin keys remain, `set_admins`, upgrades, child-address setters, child-upgrade queueing and proposals can never run again. The pauser can still call `emergency_pause_all` / `emergency_unpause_all` and the function-level pauses. Keep admin keys backed up, and use a threshold below the admin-set size so that one lost key does not lock the contract.

---

## See Also

- [Root README](../../README.md) — architecture overview and workspace setup
- [Payment Contract](../payment/README.md)
- [Escrow Contract](../escrow/README.md)
- [Refund Contract](../refund/README.md)

## Contract Upgrades

| Function | Parameters | Returns | Auth |
|---|---|---|---|
| `upgrade` | `admin: Address`, `new_wasm_hash: BytesN<32>` | `Result<(), Error>` | `admin` (admin-set member; threshold 1 only, otherwise propose `AdminAction::Upgrade`) |

Replaces the coordinator's WASM in place via `update_current_contract_wasm`. The stored admin, pauser and child contract addresses survive the upgrade. Upload the new WASM first; the new code runs from the next invocation.

**Errors:** `NotInitialized` (2) if the contract was never initialized, `Unauthorized` (3) if `admin` is not in the admin set, `MultisigRequired` (12) if the threshold is above 1.

**Event:** `AdminContractUpgraded { new_wasm_hash, upgraded_by }`.

## Coordinated Child Upgrades

Upgrading the payment, escrow and refund contracts in three separate transactions leaves the platform half-upgraded in between. `upgrade_children` does all three in one call.

| Function | Parameters | Returns | Auth |
|---|---|---|---|
| `upgrade_children` | `admin: Address`, `payment_hash: BytesN<32>`, `escrow_hash: BytesN<32>`, `refund_hash: BytesN<32>` | `Result<(), Error>` | `admin` (admin-set member; threshold 1 only, otherwise propose `AdminAction::UpgradeChildren`) |

Each hash is the hash of a WASM already uploaded to the network.

What the call does, in order:

1. Pauses each child (`pause_contract`) with reason `"coordinated upgrade"`.
2. Calls `upgrade` on the payment, escrow and refund contracts, emitting one `ChildContractUpgraded` per child.
3. Unpauses each child (`unpause_contract`); the new code handles this call.

A child that was already globally paused before the call (for example, during an emergency pause) is neither paused again nor unpaused, so an emergency pause stays in place.

**Any failure reverts the whole call.** If any child rejects a call (for example, a hash that was never uploaded, escrow's `MigrationInProgress`, or the coordinator not being authorized), the transaction fails with that child's error. No child is upgraded and none is left paused.

**Setup: the coordinator must be authorized on each child.** The coordinator calls the children as itself (`env.current_contract_address()`), so before using `upgrade_children`:

- **Payment and escrow:** add the coordinator's contract address to the child's admin multisig. Their `upgrade` also requires `required_signatures == 1`.
- **Refund:** make the coordinator's contract address the refund contract's admin.

**Errors:** `NotInitialized` (2) if the contract was never initialized, `Unauthorized` (3) if `admin` is not in the admin set, `MultisigRequired` (12) if the threshold is above 1. Child errors abort the call as described above.

**Events:**

| Event | Fields | Emitted by |
|---|---|---|
| `ChildContractUpgraded` | `child_kind: ChildKind`, `contract: Address`, `new_wasm_hash: BytesN<32>`, `upgraded_by: Address`, `upgraded_at: u64` | `upgrade_children` and executed `UpgradeChildren` proposals, once per child |

The children also emit their own pause, `ContractUpgraded` and unpause events.

## Proposal Lifecycle Extensions

### `revoke_approval(admin, proposal_id)` (#871)

| Parameter | Type | Description |
|---|---|---|
| `admin` | `Address` | Current admin member whose approval is removed. Must authorize. |
| `proposal_id` | `u64` | Id of an open, unexecuted, unexpired, uncancelled proposal. |

Removes the caller's approval from the proposal. `execute_action` always
re-counts approvals from the current admin set, so a revoked approval
immediately reduces the count used for the threshold check.

Errors: `NotInitialized`, `Unauthorized`, `ProposalNotFound`, `ProposalCancelled`,
`ProposalAlreadyExecuted`, `ProposalExpired`, `ApprovalNotFound` (19, when the
caller never approved). Event: `ApprovalRevoked { proposal_id, admin, approvals }`,
where `approvals` is the remaining count.

### `cancel_proposal(admin, proposal_id)` (#872)

| Parameter | Type | Description |
|---|---|---|
| `admin` | `Address` | Current admin member. Must authorize. |
| `proposal_id` | `u64` | Id of an open proposal. |

The proposer may cancel at any time. Any other current admin may cancel once
approvals from current admins reach the configured threshold. Cancellation sets
`AdminProposal.cancelled = true`; `approve_action`, `revoke_approval` and
`execute_action` then fail with `ProposalCancelled`. Cancelled proposals remain
readable through `get_proposal`.

Errors: `NotInitialized`, `Unauthorized`, `ProposalNotFound`, `ProposalCancelled`,
`ProposalAlreadyExecuted`, `ProposalExpired`, `CancellationNotAllowed` (18).
Event: `ProposalCancelled { proposal_id, cancelled_by }`.

### Proposal listings (#873)

Both functions return open proposals (not executed, not expired, not cancelled)
newest first. `limit` must be greater than zero and is capped at
`MAX_PROPOSAL_PAGE` (50); `offset` skips that many matching proposals.

| Function | Parameters | Description |
|---|---|---|
| `get_pending_proposals` | `offset: u64`, `limit: u32` | All open proposals. |
| `get_proposals_awaiting` | `admin: Address`, `offset: u64`, `limit: u32` | Open proposals the given admin has not approved. |

Errors: `NotInitialized`, `InvalidPagination` (20). No events are emitted.

### Updated `AdminProposal`

```rust
pub struct AdminProposal {
    pub id: u64,
    pub action: AdminAction,
    pub proposer: Address,
    pub approvals: Vec<Address>,
    pub created_at: u64,
    pub expires_at: u64,
    pub executed: bool,
    pub cancelled: bool, // #872
}
```

### Additional lifecycle events

| Event | Fields | Emitted by |
|---|---|---|
| `ApprovalRevoked` | `proposal_id: u64`, `admin: Address`, `approvals: u32` | `revoke_approval` |
| `ProposalCancelled` | `proposal_id: u64`, `cancelled_by: Address` | `cancel_proposal` |

## Child Upgrade Veto Window

`queue_child_upgrade` / `execute_child_upgrade` replace a single immediate
`upgrade_children` call with a two-step flow for one child at a time. The delay
and number of vetoes needed to cancel are configurable.

| Function | Parameters | Description |
|---|---|---|
| `configure_child_upgrade` | `admin: Address`, `delay_seconds: u64`, `veto_threshold: u32` | Sets the window. `veto_threshold` must be `1..=MAX_ADMINS`. Defaults: 24 h delay, 2 vetoes. |
| `get_child_upgrade_config` | — | Returns `ChildUpgradeConfig { delay_seconds, veto_threshold }`. |
| `queue_child_upgrade` | `admin: Address`, `child_kind: ChildKind`, `wasm_hash: BytesN<32>` | Queues an upgrade, setting `execute_after = now + delay_seconds`. |
| `get_queued_child_upgrade` | `child_kind: ChildKind` | Returns the queued upgrade, if any. |
| `veto_child_upgrade` | `admin: Address`, `child_kind: ChildKind` | Adds the caller's veto; reaching `veto_threshold` marks the upgrade vetoed. |
| `execute_child_upgrade` | `admin: Address`, `child_kind: ChildKind` | Applies the queued upgrade after the delay. |

Errors: `NotInitialized`, `Unauthorized`, `InvalidUpgradeConfig` (24),
`NoQueuedUpgrade` (21), `UpgradeTooEarly` (22), `UpgradeVetoed` (23),
`AlreadyVetoed` (25). Child errors abort the transaction and leave the queue
entry intact.

Events:

| Event | Fields | Emitted by |
|---|---|---|
| `ChildUpgradeQueued` | `child_kind`, `wasm_hash`, `execute_after` | `queue_child_upgrade` |
| `ChildUpgradeVetoed` | `child_kind`, `admin`, `vetoes`, `threshold` | `veto_child_upgrade` |
| `ChildUpgradeExecuted` | `child_kind`, `wasm_hash`, `executed_by` | `execute_child_upgrade` |

A successful execution also emits `ChildContractUpgraded` and the child's own
pause/unpause events. As with `upgrade_children`, the coordinator must be an
authorized admin on the child contract and the WASM must already be uploaded.

## Solvency Check

`check_solvency` checks, without changing anything, that each child holds enough of a token to cover what it owes in that token.

### `check_solvency(token) -> Vec<ChildSolvency>`

| Parameter | Type | Description |
|---|---|---|
| `token` | `Address` | The token contract to check. |

Returns one `ChildSolvency` per child, in the order payment, escrow, refund. No authorization is needed.

- **Read-only:** writes no storage and emits no events.
- **A deficit is reported, not raised:** a child short of funds comes back with `status: Deficit` and a negative `surplus`.
- **Calls that fail are reported:** if the child's `get_token_liabilities` call fails (e.g. a child not yet upgraded) or the token's `balance` call fails (e.g. `token` is not a token contract), that child comes back as `Unknown`.

Errors: `NotInitialized` if a child address is not set.

```rust
pub struct ChildSolvency {
    pub child_kind: ChildKind,
    pub contract: Address,
    pub balance: i128,      // the child's token balance (0 if unreadable)
    pub liabilities: i128,  // what the child records as owed (0 if unreadable)
    pub surplus: i128,      // balance - liabilities; negative = deficit
    pub status: SolvencyStatus, // Solvent | Deficit | Unknown
}
```

### Child liability getters

Each child has a read-only `get_token_liabilities(token) -> i128`, built from totals it already keeps:

| Child | Counted as owed in `token` |
|---|---|
| payment | Rolling reserve held for all merchants (`RollingReserveHeldTotal(token)`), plus accumulated platform fees when `token` is the configured `fee_token`. |
| escrow | Escrow principal still locked (`volume - released - refunded` from `get_escrow_analytics_by_token`, floored at 0), plus escrow fees accumulated in `token` and not withdrawn. |
| refund | The sum of every merchant's refund reserve in `token` (`TotalRefundReserve(token)`), plus slashed arbitrator bonds held for the treasury. |

The payment and refund totals start at zero when this version is deployed. Rolling reserve withheld before then is not counted. Each refund reserve is counted from its next deposit, withdrawal or debit onward. Funds held for other reasons (e.g. arbitrator bonds, voucher backing, payment channel deposits) are not counted, so a `Solvent` result is a lower bound, not a full audit.

## Child Fee Actions

Changing fees on payment and escrow no longer needs a separate admin transaction on each child. Both go through the multisig flow (`propose_action` → `approve_action` → `execute_action`).

| Variant | Child call |
|---|---|
| `SetPaymentFee(PaymentFeeSettings)` | `payment.set_fee_config(coordinator, FeeConfig)` |
| `SetEscrowFee(EscrowFeeSettings)` | `escrow.set_escrow_fee_config(coordinator, EscrowFeeConfig)` |

```rust
pub struct PaymentFeeSettings {
    pub fee_bps: u32,      // 0..=10000
    pub min_fee: i128,     // >= 0
    pub max_fee: i128,     // >= min_fee
    pub treasury: Address,
    pub fee_token: Address,
    pub active: bool,
}

pub struct EscrowFeeSettings {
    pub fee_bps: i128,          // 0..=10000
    pub fee_recipient: Address,
    pub enabled: bool,
    pub max_fee: Option<i128>,  // >= 0 when set
}
```

**Requirement:** the coordinator's own contract address must be in the child's multisig admin list. Before it calls the child, the coordinator reads `get_multisig_config` and fails with `CoordinatorNotChildAdmin` (26) if it is not listed.

Errors: `InvalidFeeSettings` (27) at proposal time (and again at execution); `CoordinatorNotChildAdmin` (26) at execution; a child error (e.g. escrow paused) aborts the call.

Event: `ChildFeeConfigured`:

| Field | Type | Description |
|---|---|---|
| `child_kind` | `ChildKind` | `Payment` or `Escrow`. |
| `fee_bps` | `i128` | New fee rate. |
| `recipient` | `Address` | Payment `treasury` or escrow `fee_recipient`. |
| `enabled` | `bool` | Payment `active` or escrow `enabled`. |
| `configured_by` | `Address` | The executor of the proposal. |
| `configured_at` | `u64` | Ledger timestamp. |

The children also emit their own `FeeConfigUpdated` / `EscrowFeeConfigUpdated`.

## Child Fee Withdrawal

`AdminAction::WithdrawChildFees(token, treasury)` withdraws every child's fees in `token` to `treasury` in one proposal.

| Parameter | Type | Description |
|---|---|---|
| `token` | `Address` | Token to withdraw. |
| `treasury` | `Address` | Recipient of all withdrawn fees. |

| Child | Child call | Notes |
|---|---|---|
| payment | `withdraw_fees_to(coordinator, token, treasury)` (new) | Withdraws all accumulated platform fees; returns 0 if `token` is not the fee token. |
| escrow | `withdraw_escrow_fees(coordinator, token, treasury)` | Withdraws accumulated escrow fees in `token`. |
| refund | `withdraw_slashed_bonds(coordinator, token, treasury)` | Only called when `get_slashed_bond_balance(token) > 0`. Refund and arbitration fees are paid to the treasury when charged, so refund holds no other fee balance. |

**One failure does not block the others:** each child is called with `try_`, so a child that rejects the call (coordinator not its admin, no fee config, paused, …) is rolled back on its own and reported with `succeeded: false`. The remaining children are still withdrawn and the proposal still executes. The coordinator must be an admin of each child (multisig admin on payment and escrow, the stored admin on refund) for that child's withdrawal to succeed.

Event: `ChildFeesWithdrawn` (summary):

| Field | Type | Description |
|---|---|---|
| `token` | `Address` | Token withdrawn. |
| `treasury` | `Address` | Recipient. |
| `withdrawals` | `Vec<ChildFeeWithdrawal>` | One entry per child: `child_kind`, `contract`, `amount`, `succeeded`. |
| `total` | `i128` | Sum of all amounts withdrawn. |
| `failed` | `u32` | Number of children whose call failed. |
| `executed_by` | `Address` | The executor of the proposal. |

No new error codes; `NotInitialized` if a child address is not set.

## Batched Actions

`AdminAction::Batch(Vec<AdminAction>)` lets related changes (e.g. set a new refund contract **and** upgrade payment) be proposed and approved once, and land together.

- **All or none:** the actions run in order inside one `execute_action`. If any of them fails, the whole call reverts, including every earlier action in the batch, and the proposal stays unexecuted.
- **Bounded:** 1 to `MAX_BATCH_ACTIONS` (10) actions, otherwise `InvalidBatch` (28).
- **No nesting:** a batch inside a batch is rejected with `NestedBatch` (29).
- Every inner action is validated at proposal time, the same way it would be on its own (e.g. `SetAdmins` → `InvalidAdminSet`).
- `WithdrawChildFees` inside a batch keeps its own rule: a child that fails is reported in `ChildFeesWithdrawn` and does not fail the batch.
- `Upgrade` inside a batch replaces the coordinator code only after the call ends. Later actions in the same batch still run on the current code.

Event: `AdminBatchExecuted { action_count: u32, executed_by: Address }`, after each inner action's own events.
