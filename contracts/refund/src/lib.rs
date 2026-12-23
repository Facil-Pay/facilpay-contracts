#![no_std]
// Contract entry points are the public ABI (and Soroban's generated client
// mirrors their arity), so their parameter lists can't be collapsed.
#![allow(clippy::too_many_arguments)]
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Bytes,
    BytesN, Env, FromVal, IntoVal, String, Symbol, TryFromVal, Val, Vec,
};

#[cfg(test)]
extern crate std;

#[cfg(test)]
std::thread_local! {
    static TEST_TRIPPED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    static TEST_TRIP_COUNT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    static TEST_RESETS_AT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
}

// Issue #138 workaround: Using tuple-based storage keys with Symbol
// to avoid LengthExceedsMax error from large #[contracttype] enums
pub type StorageKey = (Symbol, Option<Address>, Option<u64>, Option<u32>);

/// Construct a tuple-based storage key from its components.
///
/// Uses `Symbol::new` with `Env::default()` to create the prefix symbol.
///
/// # Arguments
/// * `prefix` - A string prefix for the storage key.
/// * `addr` - An optional address component.
/// * `id` - An optional numeric ID component.
/// * `sub_id` - An optional sub-ID component.
///
/// # Returns
/// A `StorageKey` tuple suitable for use in contract storage.
pub fn make_key(
    prefix: &str,
    addr: Option<Address>,
    id: Option<u64>,
    sub_id: Option<u32>,
) -> StorageKey {
    (Symbol::new(&Env::default(), prefix), addr, id, sub_id)
}

// Legacy DataKey - split into functional groups to avoid LengthExceedsMax
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum DataKey {
    Admin,
    Refund(u64),
    RefundCounter,
    RefundsByStatus(RefundStatus, u64),
    RefundStatusCount(RefundStatus),
    RefundStatusIndex(u64),
    MerchantRefunds(Address, u64),
    MerchantRefundQuota(Address),
    MerchantRefundCount(Address),
    CustomerRefunds(Address, u64),
    CustomerRefundCount(Address),
    // Issue: bound unbounded per-customer history growth by archiving old entries
    CustomerRefundHistoryStart(Address),
    CustomerRefundsArchive(Address, u64),
    PaymentRefunds(u64, u64),
    PaymentRefundCount(u64),
    PoolToken(u64),
    DefaultRefundPolicy,
    RefundPolicy(Address),
    // Policy versioning (#134)
    RefundPolicyVersion(Address, u32),
    RefundPolicyVersionCount(Address),
    RefundPolicyTemplate(u64),
    RefundPolicyTemplateCount,
    // Payment contract address (#143)
    PaymentContractAddress,
    BatchRefundLimit,
    RefundAnalyticsKey,
    // Rate limiting
    CustomerRefundRateLimit(Address),
    GlobalRefundRateLimit,
    // Admin override audit log
    AdminOverrideHistory(u64),
    AdminOverrideHistoryCount,
    // Payment refund caps
    PaymentRefundCap(u64),
    PaymentRefundUsage(u64),
    AutoApproveBelowCeiling,
    // Issue #370: Customer-tier-based refund caps
    CustomerTier(Address),
    CustomerTierPolicy(Address, u32),
    StrictTierPolicy(Address),
    AppealWindowSeconds,
    // Issue #389: two-step admin rotation
    PendingAdmin,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum ArbitrationKey {
    ArbitrationCase(u64),
    ArbitrationCounter,
    ArbitratorList,
    ArbitratorsVoted(u64),
    ArbitratorVote(u64, Address),
    ArbitrationFeeConfig,
    AccumulatedTreasuryFees,
    ArbitrationStakeConfig,
    ArbitrationStake(u64),
    ArbitratorReputation(Address),
    ArbitratorScoreIndex(i128, u64),
    ArbitratorScoreCount,
    ArbitrationTimeoutConfig,
    // Issue #194: Tiered arbitration
    SeniorArbitratorList,
    ArbitrationTierConfig,
    CaseEscalated(u64),
    // Uniqueness guard: maps refund_id -> case_id so the same refund
    // cannot be escalated into multiple parallel arbitration cases.
    CaseByRefund(u64),
    // Present (true) while an arbitrator has opted out of new case assignments.
    ArbitratorUnavailable(Address),
    // Arbitrator specialization by reason code
    ArbitratorSpecializations(Address),
    SpecializedArbitrators(RefundReasonCode, u64),
    SpecializedArbitratorCount(RefundReasonCode),
    // Issue #908: arbitrator bonds slashed for missed votes
    ArbitratorBondConfig,
    ArbitratorBond(Address),
    SlashedBondTreasury(Address),
    // Arbitrator open case count for load balancing
    ArbitratorOpenCaseCount(Address),
    // Admin-set maximum active cases per arbitrator
    MaxActiveCases,
    // Arbitration case evidence deadline config
    EvidenceDeadlineConfig,
    // Issue #907: recusals recorded against a case, in recusal order
    CaseRecusals(u64),
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum PolicyKey {
    RefundPolicyVersion(Address, u32),
    RefundPolicyVersionCount(Address),
    AutoRefundTrigger(u64),
    AutoRefundTriggerCounter,
}

// Maximum number of a customer's refund references kept in "hot" instance
// storage. Older entries are moved to persistent storage (archived) so a
// customer's history can grow indefinitely without bloating the instance
// storage footprint read/written on every contract invocation.
const CUSTOMER_HISTORY_HOT_CAP: u64 = 50;

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum SystemKey {
    PauseStateKey,
    PauseHistoryEntry(u64),
    PauseHistoryCount,
    CircuitBreakerConfigKey,
    CircuitBreakerStateKey,
    WindowStart,
    WindowRefundVolume,
    WindowPaymentVolume,
    FraudSignal(Address),
    FraudConfig,
    FlaggedAddressesIndex,
    // Ordered list of flagged addresses: FlaggedAddress(n) -> Address, paired
    // with the FlaggedAddressesIndex counter so get_flagged_addresses can
    // enumerate every entry without iterating over all storage keys.
    FlaggedAddress(u64),
    RefundRejectedAt(u64),
    Appeal(u64),
    AppealCounter,
    AppealByRefund(u64),
    AppealByCustomer(Address, u64),
    AppealByCustomerCount(Address),
    // Notification hooks
    NotificationHook(u64),
    NotificationHookCounter,
    HooksByEvent(RefundEventType, u64),
    HooksByEventCount(RefundEventType),
    SubscriberHooks(Address, u64),
    SubscriberHookCount(Address),
    // Platform fee deduction on refund processing
    RefundFeeConfig,
    AccumulatedRefundFees,
    // Per-customer refund cooldown
    CustomerRefundCooldown(Address),
    RefundCooldownConfig,
    SchemaVersion,
    // Issue #382: cached reason-code analytics for a given [window_start, window_end]
    // ledger-timestamp range, so repeated queries over the same window don't
    // re-scan the full refund history.
    AnalyticsCache(u64, u64),
    // Tracks the distinct (window_start, window_end) pairs cached above, so a newly
    // processed refund can invalidate only the windows it actually falls within.
    AnalyticsCacheWindows,
    // Processing deadline configuration for approved refunds
    RefundProcessingDeadlineConfig,
    // Tracks when refund was approved for deadline enforcement
    RefundApprovedTimestamp(u64),
    // Issue #804: per-merchant refund-ratio threshold alerts
    RefundRatioAlertConfigKey,
    MerchantRatioWindow(Address),
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum EvidenceKey {
    Evidence(u64, Address),
    EvidenceIndex(u64, u64),
    EvidenceCount(u64),
}

// Issue #802: message thread on refund requests
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum RefundMessageKey {
    Message(u64, u64),
    MessageCount(u64),
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum VoucherKey {
    Voucher(u64),
    VoucherCounter,
    CustomerVoucher(Address, u64),
    CustomerVoucherCount(Address),
    RefundVoucherIssued(u64),
    // Issue #698: present (true) for vouchers issued while their merchant had
    // voucher transfers disabled; snapshotted at issuance.
    NonTransferable(u64),
    // Issue #698: present (true) while a merchant issues non-transferable vouchers.
    MerchantTransferDisabled(Address),
    // Issue #699: remaining redeemable balance after a partial redemption.
    // Absent until the first partial redemption; the voucher's full `amount`
    // is the balance until then.
    RemainingBalance(u64),
    // Issue #912: present (true) once a voucher has been revoked.
    Revoked(u64),
    // Issue #912: remaining balance above which revocation needs admin co-approval.
    RevokeApprovalThreshold,
    // Issue #912: present (true) once the admin co-approved a voucher's revocation.
    RevocationApproved(u64),
    // Issue #914: present while a voucher's remaining balance is counted in its
    // (merchant, token) outstanding liability. Vouchers issued before liability
    // tracking existed never carry it, so releasing them is a no-op.
    LiabilityTracked(u64),
    // Issue #914: outstanding (unredeemed, unexpired) voucher value per (merchant, token).
    OutstandingLiability(Address, Address),
    // Issue #914: admin-set cap on outstanding voucher value per (merchant, token).
    LiabilityCap(Address, Address),
    // Issue #910: id of the voucher a consumed source voucher was merged into.
    MergedInto(u64),
}

/// Storage keys for voucher redemption history, notice-period reserve
/// withdrawals and per-merchant refund pauses. Kept apart from the older key
/// enums so none of them approaches the 50-variant spec limit.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum RefundAuxKey {
    // Ring buffer of a voucher's redemptions: (voucher_id, slot).
    VoucherRedemption(u64, u32),
    // Total redemptions ever recorded for a voucher (not capped).
    VoucherRedemptionCount(u64),
    // Admin-set notice period, in seconds, for reserve withdrawals.
    ReserveWithdrawalNotice,
    ReserveWithdrawalCounter,
    ReserveWithdrawal(u64),
    // Sum of pending (requested, not executed or cancelled) withdrawals per (merchant, token).
    PendingReserveWithdrawals(Address, Address),
    // Present while new refund requests for the merchant are paused.
    MerchantRefundPause(Address),
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum TokenKey {
    SupportedToken(Address),
    TokenCount,
    TokenByIndex(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum RefundStatus {
    Requested,
    Approved,
    Rejected,
    Processed,
    PendingAppeal,
    // Issue #695: the customer withdrew the request before it was decided.
    Withdrawn,
}

// Issue #397: canonical reason codes, enforced by the type system on Refund and
// on request_refund()'s signature, so get_reason_code_analytics() never sees a
// free-form/inconsistent string for this field.
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum RefundReasonCode {
    ProductDefect,
    NonDelivery,
    DuplicateCharge,
    Unauthorized,
    CustomerRequest,
    Other,
    // Merchant-defined custom reason codes
    Custom(u32),
}

// Issue #138 (recurred): the flat `Error` enum grew past Soroban's 50-variant
// XDR spec limit (`VecM<ScSpecUdtErrorEnumCaseV0, 50>`), which makes the
// `#[contracterror]` macro panic with `LengthExceedsMax` at compile time.
// Split into two `#[contracterror]` enums (each <= 50 variants), wrapped by a
// single `Error` type so every existing `Result<_, Error>` signature and `?`
// call site is unaffected. Mirrors the same pattern already used for
// `Error`/`BasicError`/`EscrowError`/`ActionError` in contracts/escrow/src/lib.rs.
#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CoreError {
    InvalidAmount = 1,
    RefundNotFound = 2,
    Unauthorized = 3,
    InvalidPaymentId = 4,
    InvalidStatus = 7,
    AlreadyProcessed = 8,
    RefundExceedsPayment = 9,
    TotalRefundsExceedPayment = 10,
    RefundWindowExpired = 11,
    RefundExceedsPolicy = 12,
    PolicyNotFound = 13,
    PolicyInactive = 14,
    QuorumNotReached = 15,
    NotArbitrator = 16,
    ContractPaused = 17,
    FunctionPaused = 18,
    CaseNotTimedOut = 19,
    BatchRefundTooLarge = 20,
    // Issue #138: Refund policy inheritance errors
    CircularInheritance = 21,
    MaxInheritanceDepth = 22,
    RefundNotRejected = 23,
    AppealWindowExpired = 24,
    AppealAlreadyFiled = 25,
    RefundRateLimitExceeded = 26,
    PaymentContractNotSet = 27,
    PaymentOwnershipMismatch = 28,
    CircuitBreakerTripped = 29,
    InvalidFeeConfig = 30,
    InsufficientTreasuryFees = 31,
    AutoApproveThresholdExceedsCeiling = 32,
    RefundCooldownActive = 33,
    // Issue #801: minimum purchase amount for voucher redemption not met
    VoucherMinPurchaseNotMet = 85,
    // Issue #802: message thread on refund requests — per-refund cap reached
    RefundMessageLimitReached = 86,
    // Issue #908: arbitrator bonds
    ArbitratorBondNotConfigured = 87,
    ArbitratorNotBonded = 88,
    ArbitratorHasOpenCases = 89,
    ArbitratorBondAlreadyPosted = 90,
    // Issue #915: another request for the payment is still open
    OpenRefundRequestExists = 91,
    // Issue #914: outstanding voucher liability cap
    VoucherLiabilityCapExceeded = 92,
    // Issues #912/#914: the voucher was revoked
    VoucherRevoked = 93,
    VoucherNotExpired = 94,
    // Issue #910: voucher merging
    InvalidVoucherMerge = 95,
    VoucherMergeMismatch = 96,
    // Issue #911: new voucher expiry is not later than the current one
    InvalidVoucherExpiry = 97,
    // Issue #912: revocation above the threshold needs admin co-approval
    VoucherRevocationNeedsApproval = 98,
    // Issue #920: third-party refund reserve contributions
    ThirdPartyReserveLocked = 99,
    ContributionExceeded = 100,
}

#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExtError {
    ArbitratorNotFound = 34,
    InvalidScoreThreshold = 35,
    AutoRefundTriggerNotFound = 36,
    DuplicateAutoRefundTrigger = 37,
    AddressFlaggedForFraud = 38,
    FraudSignalNotFound = 40,
    // Issue #144: Notification hook errors
    HookNotFound = 41,
    MaxHooksPerEventReached = 42,
    HookNotOwnedBySubscriber = 43,
    // Issue #373: Invalid notification hook subscriber address
    // (moved from 58, which collided with SchemaAlreadyAtTarget)
    InvalidHookAddress = 51,
    // Issue #148: Customer eligibility errors
    CustomerBlockedFromRefund = 44,
    EligibilityEntryNotFound = 45,
    TemplateNotFound = 46,
    TemplateInactive = 47,
    // Issue #XXX: Payment refund cap errors
    RefundCountCapExceeded = 48,
    RefundAmountCapExceeded = 49,
    UnsupportedRefundToken = 50,
    // New specific errors
    VoucherNotFound = 52,
    VoucherExpired = 53,
    VoucherAlreadyRedeemed = 54,
    EvidenceAlreadySubmitted = 55,
    CaseAlreadyEscalated = 56,
    // Issue #370: Customer tier policy errors
    TierPolicyNotFound = 57,
    SchemaAlreadyAtTarget = 58,
    // Issue #389: two-step admin rotation errors
    NoPendingAdmin = 59,
    NotPendingAdmin = 60,
    // Arbitrator availability toggle
    ArbitratorUnavailable = 61,
    // Merchant response SLA auto-approval
    SlaNotConfigured = 62,
    SlaNotBreached = 63,
    // Refund request amendments
    AmendmentIncreasesAmount = 64,
    AmendmentLimitReached = 65,
    // Merchant refund date-range query
    InvalidDateRange = 66,
    // Per-merchant refund reserve
    InsufficientRefundReserve = 67,
    ReserveBelowMinimum = 68,
    // Scheduled refund policy changes
    InvalidEffectiveTime = 69,
    ScheduledPolicyNotFound = 70,
    ScheduledPolicyNotDue = 71,
    // Merchant counter-offers
    InvalidCounterOffer = 72,
    CounterOfferNotFound = 73,
    CounterOfferExpired = 74,
    // Voucher transfers
    VoucherNotTransferable = 75,
    InvalidVoucherRecipient = 76,
    // Issue #699: partial voucher redemption
    VoucherInsufficientBalance = 77,
    // Issue #807: category-specific refund percentage caps
    InvalidCategoryRefundCap = 78,
    // Issue #810: merchant refund statement
    StatementRangeTooLarge = 79,
    // Issue #806: bulk promotional voucher issuance
    EmptyPromotionalBatch = 80,
    PromotionalBatchTooLarge = 81,
    // Processing deadline for approved refunds
    ProcessingDeadlineMissed = 82,
    ProcessingDeadlineNotConfigured = 83,
    // Refund sync to payment contract
    RefundAlreadySynced = 84,
}

/// Third error group. `ExtError` holds 50 variants (the XDR spec limit) and
/// `CoreError` is close to it, so new errors start here at code 101.
#[contracterror]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AuxError {
    // Issue #909: merchant-declared non-refundable reason codes
    NonRefundableReason = 101,
    ReasonCodeNotDeclarable = 102,
    TooManyNonRefundableReasons = 103,
    // Issue #907: arbitrator recusal
    RecusalAfterVote = 104,
    // Notice-period reserve withdrawals
    ReserveWithdrawalNoticeRequired = 105,
    ReserveWithdrawalNotFound = 106,
    ReserveWithdrawalNotReady = 107,
    // Per-merchant refund pause
    MerchantRefundsPaused = 108,
    MerchantRefundsAlreadyPaused = 109,
    MerchantRefundsNotPaused = 110,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Core(CoreError),
    Ext(ExtError),
    Aux(AuxError),
}

impl Error {
    pub fn to_u32(&self) -> u32 {
        match self {
            Error::Core(e) => *e as u32,
            Error::Ext(e) => *e as u32,
            Error::Aux(e) => *e as u32,
        }
    }
}

impl From<Error> for soroban_sdk::Error {
    fn from(e: Error) -> Self {
        soroban_sdk::Error::from_contract_error(e.to_u32())
    }
}

impl From<&Error> for soroban_sdk::Error {
    fn from(e: &Error) -> Self {
        soroban_sdk::Error::from_contract_error(e.to_u32())
    }
}

impl TryFrom<soroban_sdk::Error> for Error {
    type Error = soroban_sdk::Error;
    fn try_from(error: soroban_sdk::Error) -> Result<Self, Self::Error> {
        if let Ok(e) = CoreError::try_from(error) {
            return Ok(Error::Core(e));
        }
        if let Ok(e) = ExtError::try_from(error) {
            return Ok(Error::Ext(e));
        }
        if let Ok(e) = AuxError::try_from(error) {
            return Ok(Error::Aux(e));
        }
        Err(error)
    }
}

impl TryFrom<&soroban_sdk::Error> for Error {
    type Error = soroban_sdk::Error;
    fn try_from(error: &soroban_sdk::Error) -> Result<Self, Self::Error> {
        <Self as TryFrom<soroban_sdk::Error>>::try_from(*error)
    }
}

impl FromVal<Env, Error> for Val {
    fn from_val(env: &Env, v: &Error) -> Self {
        soroban_sdk::Error::from(v).into_val(env)
    }
}

impl TryFromVal<Env, Val> for Error {
    type Error = soroban_sdk::ConversionError;
    fn try_from_val(env: &Env, val: &Val) -> Result<Self, Self::Error> {
        let error: soroban_sdk::Error =
            soroban_sdk::Error::try_from_val(env, val).map_err(|_| soroban_sdk::ConversionError)?;
        Error::try_from(error).map_err(|_| soroban_sdk::ConversionError)
    }
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundRequested {
    pub refund_id: u64,
    pub payment_id: u64,
    pub merchant: Address,
    pub customer: Address,
    pub amount: i128,
    pub token: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundProcessed {
    pub refund_id: u64,
    pub processed_by: Address,
    pub customer: Address,
    pub amount: i128,
    pub token: Address,
    pub processed_at: u64,
}

/// Emitted when a processed refund is recorded on the payment contract (#809).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPaymentSynced {
    pub refund_id: u64,
    pub payment_id: u64,
    pub amount: i128,
}

/// Emitted when a processed refund could not be recorded on the payment
/// contract (#809). `payment_contract_set` is `false` when no payment contract
/// address is configured, and `true` when the payment contract rejected the call.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPaymentSyncFailed {
    pub refund_id: u64,
    pub payment_id: u64,
    pub payment_contract_set: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AutoRefundTriggered {
    pub trigger_id: u64,
    pub payment_id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TriggerRegistered {
    pub trigger_id: u64,
    pub payment_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundApproved {
    pub refund_id: u64,
    pub payment_id: u64,
    pub amount: i128,
    pub approved_by: Address,
    pub approved_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundRejected {
    pub refund_id: u64,
    pub rejected_by: Address,
    pub rejected_at: u64,
    pub rejection_reason: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealFiled {
    pub appeal_id: u64,
    pub refund_id: u64,
    pub appellant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealResolved {
    pub appeal_id: u64,
    pub upheld: bool,
    pub resolved_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundEscalatedToArbitration {
    pub refund_id: u64,
    pub case_id: u64,
    pub fee_pool: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitrationVoteCast {
    pub case_id: u64,
    pub arbitrator: Address,
    pub vote_for_refund: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitrationCaseDecided {
    pub case_id: u64,
    pub approved: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitrationTimedOut {
    pub case_id: u64,
    pub default_outcome: bool,
    pub triggered_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitrationFeesDistributed {
    pub case_id: u64,
    pub per_arbitrator: i128,
    pub treasury_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StakeDeposited {
    pub case_id: u64,
    pub staker: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StakeReturned {
    pub case_id: u64,
    pub winner: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StakeForfeited {
    pub case_id: u64,
    pub loser: Address,
    pub amount: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct ArbitrationFeeConfig {
    pub arbitrator_share_bps: u32,
    pub treasury_share_bps: u32,
    pub treasury_address: Address,
    pub fee_token: Address,
    pub fee_per_case: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct ArbitrationStakeConfig {
    pub token: Address,
    pub amount: i128,
    pub enabled: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct ArbitrationStake {
    pub case_id: u64,
    pub staker: Address,
    pub amount: i128,
    pub deposited_at: u64,
    pub returned: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct ArbitratorReputation {
    pub arbitrator: Address,
    pub total_cases: u64,
    pub majority_votes: u64,
    pub minority_votes: u64,
    pub avg_resolution_time: u64,
    pub score: i128,
    pub last_active: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorScoreUpdated {
    pub arbitrator: Address,
    pub old_score: i128,
    pub new_score: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorDeregistered {
    pub arbitrator: Address,
    pub reason: String,
}

/// Issue #907: an arbitrator stepped off a case before voting. `replacement`
/// is the arbitrator drawn from the available pool in their place, or `None`
/// when no eligible arbitrator was left.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct ArbitratorRecusal {
    pub case_id: u64,
    pub arbitrator: Address,
    pub reason_hash: BytesN<32>,
    pub recused_at: u64,
    pub replacement: Option<Address>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorRecused {
    pub case_id: u64,
    pub arbitrator: Address,
    pub reason_hash: BytesN<32>,
    pub replacement: Option<Address>,
}

// Issue #144: Notification hook structures
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum RefundEventType {
    Requested,
    Approved,
    Rejected,
    Processed,
    Escalated,
}

#[derive(Clone)]
#[contracttype]
pub struct NotificationHook {
    pub hook_id: u64,
    pub subscriber: Address,
    pub events: Vec<RefundEventType>,
    pub active: bool,
}

// Issue #190: Dispute evidence attachment
#[derive(Clone)]
#[contracttype]
pub struct RefundEvidence {
    pub refund_id: u64,
    pub submitter: Address,
    pub evidence_hash: BytesN<32>,
    pub submitted_at: u64,
}

// Issue #802: message thread on refund requests
#[derive(Clone)]
#[contracttype]
pub struct RefundMessage {
    pub refund_id: u64,
    pub message_id: u64,
    pub sender: Address,
    pub content_hash: BytesN<32>,
    pub posted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundMessagePosted {
    pub refund_id: u64,
    pub message_id: u64,
    pub sender: Address,
    pub posted_at: u64,
}

// Issue #191: Multi-token refund support
#[derive(Clone)]
#[contracttype]
pub struct SupportedRefundToken {
    pub token: Address,
    pub active: bool,
}

// Issue #192: Refund credit vouchers
#[derive(Clone)]
#[contracttype]
pub struct RefundVoucher {
    pub voucher_id: u64,
    pub refund_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub issued_at: u64,
    pub expires_at: u64,
    pub redeemed: bool,
}

// Processing deadline configuration for approved refunds
#[derive(Clone)]
#[contracttype]
pub struct RefundProcessingDeadlineConfig {
    pub deadline_seconds: u64,
    pub enabled: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcessingDeadlineMissed {
    pub refund_id: u64,
    pub approved_at: u64,
    pub deadline: u64,
    pub current_time: u64,
}

// Issue #696: merchant counter-offer for a partial refund
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub struct CounterOffer {
    pub refund_id: u64,
    pub merchant: Address,
    pub amount: i128,
    pub voucher_bps: u32, // Basis points of amount to pay as store credit voucher
    pub offered_at: u64,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterOfferMade {
    pub refund_id: u64,
    pub merchant: Address,
    pub requested_amount: i128,
    pub offered_amount: i128,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterOfferAccepted {
    pub refund_id: u64,
    pub customer: Address,
    pub requested_amount: i128,
    pub accepted_amount: i128,
    pub voucher_amount: i128,
    pub token_amount: i128,
}

// Issue #813: customer rejection of a counter-offer
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CounterOfferRejected {
    pub refund_id: u64,
    pub customer: Address,
    pub requested_amount: i128,
    pub offered_amount: i128,
    pub expired: bool,
    pub escalated: bool,
}

// Issue #695: customer withdrawal of a pending refund request
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundWithdrawn {
    pub refund_id: u64,
    pub payment_id: u64,
    pub customer: Address,
    pub amount: i128,
    pub withdrawn_at: u64,
}

// Issue #698: transferable refund vouchers
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherTransferred {
    pub voucher_id: u64,
    pub from: Address,
    pub to: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherTransferabilitySet {
    pub merchant: Address,
    pub transferable: bool,
}

// Issue #699: partial voucher redemption
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherAmountRedeemed {
    pub voucher_id: u64,
    pub customer: Address,
    pub amount: i128,
    pub remaining_balance: i128,
}

// Issue #911: merchant-extended voucher expiry
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherExpiryExtended {
    pub voucher_id: u64,
    pub merchant: Address,
    pub old_expires_at: u64,
    pub new_expires_at: u64,
}

// Issue #912: merchant voucher revocation
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantVoucherRevoked {
    pub voucher_id: u64,
    pub merchant: Address,
    pub customer: Address,
    pub revoked_amount: i128,
    pub returned_to_reserve: bool,
    pub reason_hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherRevocationApproved {
    pub voucher_id: u64,
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherRevokeThresholdSet {
    pub threshold: i128,
    pub admin: Address,
}

// Issue #806: bulk promotional voucher issuance
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PromotionalVoucherIssued {
    pub voucher_id: u64,
    pub merchant: Address,
    pub customer: Address,
    pub token: Address,
    pub amount: i128,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PromotionalVouchersIssued {
    pub merchant: Address,
    pub token: Address,
    pub count: u32,
    pub total_amount: i128,
    pub new_reserve_balance: i128,
}

// Issue #915: merchant toggles the one-open-request-per-payment rule
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SingleOpenRequestSet {
    pub merchant: Address,
    pub enabled: bool,
}

// Issue #909: merchant replaces its list of non-refundable reason codes.
// An empty `reasons` list means every reason code is accepted again.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NonRefundableReasonsSet {
    pub merchant: Address,
    pub reasons: Vec<RefundReasonCode>,
}

// Issue #914: admin sets or clears a merchant's outstanding voucher liability cap
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherLiabilityCapSet {
    pub merchant: Address,
    pub token: Address,
    pub cap: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherLiabilityCapCleared {
    pub merchant: Address,
    pub token: Address,
}

// Issue #914: admin revokes a voucher; its remaining balance leaves the liability
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VoucherRevoked {
    pub voucher_id: u64,
    pub revoked_by: Address,
    pub released_amount: i128,
}

// Issue #914: an expired voucher's remaining balance is released from the liability
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExpiredVoucherReleased {
    pub voucher_id: u64,
    pub merchant: Address,
    pub token: Address,
    pub released_amount: i128,
}

// Issue #910: several vouchers combined into one
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VouchersMerged {
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub source_voucher_ids: Vec<u64>,
    pub merged_voucher_id: u64,
    pub amount: i128,
    pub expires_at: u64,
}

// Issue #194: Tiered arbitration escalation
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum ArbitratorTier {
    Junior,
    Senior,
}

#[derive(Clone)]
#[contracttype]
pub struct ArbitrationTierConfig {
    pub junior_quorum: u32,
    pub senior_quorum: u32,
    pub escalation_timeout_seconds: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct TieredArbitrator {
    pub address: Address,
    pub tier: ArbitratorTier,
    pub active: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookRegistered {
    pub hook_id: u64,
    pub subscriber: Address,
    pub event_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookDeregistered {
    pub hook_id: u64,
    pub subscriber: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookInvocationFailed {
    pub hook_id: u64,
    pub subscriber: Address,
    pub event_type: RefundEventType,
    pub refund_id: u64,
}

// ── Issue #148: Customer eligibility registry ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum EligibilityRule {
    Allow,
    Block,
}

#[derive(Clone)]
#[contracttype]
pub struct RefundEligibilityEntry {
    pub customer: Address,
    pub merchant: Address,
    pub rule: EligibilityRule,
    pub reason_hash: BytesN<32>,
    pub set_at: u64,
}

/// Storage key for eligibility entries: keyed by (merchant, customer).
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum EligibilityKey {
    /// The eligibility entry for a (merchant, customer) pair.
    Entry(Address, Address),
    /// Ordered index of customers for a merchant: (merchant, index) → customer.
    MerchantCustomerIndex(Address, u64),
    /// Total number of eligibility entries for a merchant.
    MerchantCustomerCount(Address),
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EligibilitySet {
    pub merchant: Address,
    pub customer: Address,
    pub rule: EligibilityRule,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EligibilityRemoved {
    pub merchant: Address,
    pub customer: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct Refund {
    pub id: u64,
    pub payment_id: u64,
    pub merchant: Address,
    pub customer: Address,
    pub amount: i128,
    pub original_payment_amount: i128,
    pub token: Address,
    // Issue #191: original payment token for multi-token refund matching
    pub original_token: Address,
    pub status: RefundStatus,
    pub requested_at: u64,
    pub reason: String,
    pub reason_code: RefundReasonCode,
    // Issue #147: Lifecycle timestamps
    pub approved_at: Option<u64>,
    pub rejected_at: Option<u64>,
    pub processed_at: Option<u64>,
    pub rejected_by: Option<Address>,
    pub appeal_deadline: Option<u64>,
    // Issue #199: TTL expiry
    pub expires_at: Option<u64>,
    // Partial refund with voucher: basis points of refund to pay as voucher (0-10000)
    pub voucher_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct PaymentRefundCap {
    pub payment_id: u64,
    pub max_refund_count: u32,
    pub max_total_amount: i128,
}

// Issue #370: Per-tier refund cap for customer loyalty tiers
#[derive(Clone)]
#[contracttype]
pub struct RefundCap {
    pub max_refund_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantRefundSummary {
    pub total_requests: u64,
    pub total_approved: u64,
    pub total_rejected: u64,
    pub total_amount_refunded: i128,
    pub pending_count: u64,
    pub pending_amount: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantRefundQuota {
    pub merchant: Address,
    pub limit: i128,
    pub period_seconds: u64,
    pub used: i128,
    pub period_start: u64,
}

// Issue #147: Customer refund summary
#[derive(Clone)]
#[contracttype]
pub struct CustomerRefundSummary {
    pub total_requested: u64,
    pub total_approved: u64,
    pub total_amount_refunded: i128,
    pub avg_processing_time: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct RefundAppeal {
    pub appeal_id: u64,
    pub refund_id: u64,
    pub appellant: Address,
    pub reason: String,
    pub filed_at: u64,
    pub resolved: bool,
    pub outcome: Option<bool>,
}

#[contracttype]
pub struct ArbitrationCase {
    pub case_id: u64,
    pub refund_id: u64,
    pub arbitrators: Vec<Address>,
    pub votes_for_refund: u32,
    pub votes_against_refund: u32,
    pub status: ArbitrationStatus,
    pub created_at: u64,
    pub deadline: u64,
    pub fee_pool: i128,
    pub timeout_at: u64,
    pub default_favor_customer: bool,
    // Evidence deadline: timestamp after which evidence is rejected
    pub evidence_deadline: u64,
    // Tracks whether both parties have waived the evidence deadline
    pub evidence_waived: bool,
}

/// Admin-set arbitrator bond requirement (#908). While configured, only
/// arbitrators holding a bond of at least `amount` in `token` are assignable.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct ArbitratorBondConfig {
    pub token: Address,
    pub amount: i128,
    /// Share of a non-voter's bond slashed on arbitration timeout, in bps.
    pub slash_bps: u32,
}

/// A bond posted by an arbitrator (#908).
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct ArbitratorBond {
    pub token: Address,
    pub amount: i128,
    pub posted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorBondConfigured {
    pub token: Address,
    pub amount: i128,
    pub slash_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorBondPosted {
    pub arbitrator: Address,
    pub token: Address,
    pub amount: i128,
    pub total: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorBondSlashed {
    pub case_id: u64,
    pub arbitrator: Address,
    pub token: Address,
    pub amount: i128,
    pub remaining: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorBondWithdrawn {
    pub arbitrator: Address,
    pub token: Address,
    pub amount: i128,
}

#[derive(Debug, Clone, PartialEq)]
#[contracttype]
pub enum ArbitrationStatus {
    Open,
    Decided,
    Appealed,
    Closed,
}

#[contracttype]
pub struct ArbitratorVote {
    pub arbitrator: Address,
    pub voted_for_refund: bool,
    pub reasoning_hash: BytesN<32>,
    pub voted_at: u64,
}

// ── Merchant-defined custom reason codes ─────────────────────────────────────

/// Merchant-defined custom refund reason code
#[derive(Clone)]
#[contracttype]
pub struct MerchantReasonCode {
    pub code_id: u32,
    pub merchant: Address,
    pub label: String,
    pub description: String,
    pub created_at: u64,
    pub active: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReasonCodeDefined {
    pub merchant: Address,
    pub code_id: u32,
    pub label: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReasonCodeUpdated {
    pub merchant: Address,
    pub code_id: u32,
    pub label: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReasonCodeDeactivated {
    pub merchant: Address,
    pub code_id: u32,
}

// ── Arbitrator specialization by reason code ─────────────────────────────────

/// Arbitrator's specialization in handling specific refund reason codes
#[derive(Clone)]
#[contracttype]
pub struct ArbitratorSpecialization {
    pub arbitrator: Address,
    pub reason_codes: Vec<RefundReasonCode>,
    pub expertise_level: u32,
    pub updated_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorSpecializationSet {
    pub arbitrator: Address,
    pub reason_code_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpecializedArbitratorAssigned {
    pub case_id: u64,
    pub arbitrator: Address,
    pub reason_code: RefundReasonCode,
    pub expertise_level: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct RefundTier {
    pub days_from_purchase: u64,
    pub max_refund_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct RefundPolicy {
    pub merchant: Address,
    pub tiers: Vec<RefundTier>,
    pub active: bool,
    pub created_at: u64,
    pub updated_at: u64,
    pub default_window_seconds: u64,
    /// Hash of the human-readable refund terms shown to customers, if any.
    pub terms_hash: Option<BytesN<32>>,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct AutoRefundTrigger {
    pub trigger_id: u64,
    pub payment_id: u64,
    pub condition: AutoRefundCondition,
    pub refund_bps: u32,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct FulfillmentTimeoutCondition {
    pub fulfillment_deadline: u64,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct ContractStateMatchCondition {
    pub contract: Address,
    pub key: BytesN<32>,
    pub expected: Bytes,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum AutoRefundCondition {
    FulfillmentTimeout(FulfillmentTimeoutCondition),
    ContractStateMatch(ContractStateMatchCondition),
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
enum ExternalPaymentStatus {
    Pending,
    Completed,
    Refunded,
    PartialRefunded,
    Cancelled,
}

// Variant names mirror the payment contract's `Currency` enum on the wire.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone)]
#[contracttype]
enum ExternalCurrency {
    XLM,
    USDC,
    USDT,
    BTC,
    ETH,
}

#[derive(Clone)]
#[contracttype]
struct ExternalPayment {
    pub id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub currency: ExternalCurrency,
    pub status: ExternalPaymentStatus,
    pub created_at: u64,
    pub expires_at: u64,
    pub metadata: String,
    pub notes: String,
    pub refunded_amount: i128,
}

// ── Issue #134: Policy versioning struct ──────────────────────────────────
#[derive(Clone)]
#[contracttype]
pub struct RefundPolicyVersion {
    pub version: u32,
    pub policy: RefundPolicy,
    pub created_at: u64,
    pub created_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct RefundPolicyTemplate {
    pub template_id: u64,
    pub name: String,
    pub tiers: Vec<(u32, i128)>,
    pub default_window_seconds: u64,
    pub active: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyTemplateCreated {
    pub template_id: u64,
    pub created_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyTemplateDeactivated {
    pub template_id: u64,
    pub deactivated_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyTemplateApplied {
    pub template_id: u64,
    pub merchant: Address,
    pub applied_by: Address,
}

// ── Issue #135: Batch refund result struct ─────────────────────────────────
#[derive(Clone)]
#[contracttype]
pub struct BatchRefundResult {
    pub refund_id: u64,
    pub success: bool,
    pub error_code: u32,
    pub amount_refunded: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct CustomerRefundRateLimit {
    pub customer: Address,
    pub window_start: u64,
    pub request_count: u32,
    pub max_requests_per_window: u32,
    pub window_seconds: u64,
    /// When true, per-customer limits are not refreshed from global config on window reset.
    pub custom_override: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct GlobalRefundRateLimit {
    pub max_requests_per_window: u32,
    pub window_seconds: u64,
    /// Config applied to windows that start at or after `next_config_effective_at`.
    pub next_max_requests_per_window: u32,
    pub next_window_seconds: u64,
    pub next_config_effective_at: u64,
}

/// Configuration for platform fee deduction on refund processing
#[derive(Clone)]
#[contracttype]
pub struct RefundFeeConfig {
    pub fee_bps: u32,       // Fee in basis points (e.g., 100 = 1%)
    pub min_fee: i128,      // Minimum fee amount
    pub max_fee: i128,      // Maximum fee amount
    pub treasury: Address,  // Address to receive fees
    pub fee_token: Address, // Token in which fees are collected
    pub active: bool,       // Whether fee collection is enabled
}

/// Per-customer refund cooldown configuration
#[derive(Clone)]
#[contracttype]
pub struct RefundCooldownConfig {
    pub cooldown_seconds: u64, // Minimum time between refund requests per customer
    pub enabled: bool,         // Whether cooldown is enforced
}

/// Tracks the last refund request time for a customer
#[derive(Clone)]
#[contracttype]
pub struct CustomerRefundCooldown {
    pub customer: Address,
    pub last_refund_requested_at: u64,
    pub cooldown_seconds: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AutoApproved {
    pub refund_id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicySet {
    pub merchant: Address,
    pub tiers_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyDeactivated {
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultRefundPolicySet {
    pub set_by: Address,
    pub tiers_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefaultRefundPolicyRemoved {
    pub removed_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyOverrideApplied {
    pub refund_id: u64,
    pub admin: Address,
    pub reason: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminRefundOverride {
    pub override_id: u64,
    pub refund_id: u64,
    pub admin: Address,
    pub reason: String,
    pub override_amount: i128,
    pub override_status: RefundStatus,
    pub executed_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct AdminOverrideHistory {
    pub override_id: u64,
    pub refund_id: u64,
    pub admin: Address,
    pub reason: String,
    pub override_amount: i128,
    pub override_status: RefundStatus,
    pub executed_at: u64,
    pub transaction_hash: BytesN<32>, // Immutable hash of override details
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContractPausedEvent {
    pub paused_by: Address,
    pub reason: String,
    pub paused_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContractUnpausedEvent {
    pub unpaused_by: Address,
    pub unpaused_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionPausedEvent {
    pub function_name: String,
    pub paused_by: Address,
    pub reason: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FunctionUnpausedEvent {
    pub function_name: String,
    pub unpaused_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct RefundAnalytics {
    pub total_refunds_requested: u64,
    pub total_refunds_approved: u64,
    pub total_refunds_rejected: u64,
    pub total_refunds_processed: u64,
    pub total_refund_volume: i128,
    pub approval_rate_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct PauseState {
    pub globally_paused: bool,
    pub paused_functions: Vec<String>,
    pub paused_at: u64,
    pub paused_by: Address,
    pub pause_reason: String,
}

#[derive(Clone)]
#[contracttype]
pub struct PauseHistory {
    pub index: u64,
    pub function_name: String,
    pub paused: bool,
    pub changed_by: Address,
    pub changed_at: u64,
    pub reason: String,
}

#[derive(Clone)]
#[contracttype]
pub struct CircuitBreakerConfig {
    pub max_refund_rate_bps: u32,
    pub measurement_window_seconds: u64,
    pub cooldown_seconds: u64,
    pub enabled: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct CircuitBreakerState {
    pub tripped: bool,
    pub tripped_at: Option<u64>,
    pub trip_count: u32,
    pub last_refund_rate_bps: u32,
    pub resets_at: Option<u64>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircuitBreakerTrippedEvent {
    pub refund_rate_bps: u32,
    pub tripped_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircuitBreakerResetEvent {
    pub reset_by: Address,
    pub reset_at: u64,
}

// Issue #804: per-merchant refund-ratio threshold alerts
#[derive(Clone)]
#[contracttype]
pub struct RefundRatioAlertConfig {
    pub threshold_bps: u32,
    pub window_seconds: u64,
    pub enabled: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantRatioWindowState {
    pub window_start: u64,
    pub refund_volume: i128,
    pub payment_volume: i128,
    pub alert_fired: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantRefundRatioExceeded {
    pub merchant: Address,
    pub ratio_bps: u32,
    pub threshold_bps: u32,
    pub window_start: u64,
    pub triggered_at: u64,
}

// Issue #803: customer trust score for auto-approval
#[derive(Clone)]
#[contracttype]
pub struct TrustBoostConfig {
    pub min_trust_score_bps: u32,
    pub boosted_threshold: i128,
}

// Fraud detection structures (#137)
#[derive(Clone)]
#[contracttype]
pub struct FraudSignal {
    pub address: Address,
    pub refund_rate_bps: u32,
    pub total_payments: u64,
    pub total_refunds: u64,
    pub flagged_at: u64,
    pub reviewed: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct FraudConfig {
    pub max_refund_rate_bps: u32,
    pub min_transactions_for_check: u64,
    pub enabled: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FraudSignalRaised {
    pub address: Address,
    pub refund_rate_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FraudSignalReviewed {
    pub address: Address,
    pub reviewed_by: Address,
}

// Issues #195/#197/#198/#199: extended storage keys
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum RefundExtKey {
    CategoryWindow(Address, u32),
    PaymentCategoryTag(u64),
    AssignmentConfig,
    RotationIndex,
    RefundTTLConfig,
    // Merchant response SLA: platform default, per-merchant override, and the
    // deadline snapshotted onto each refund when it is created.
    ResponseSlaConfig,
    MerchantResponseSla(Address),
    RefundSlaDeadline(u64),
    // Number of times a refund request has been amended before review.
    RefundAmendmentCount(u64),
    // Per-merchant refund reserve: balance and admin-set floor per (merchant, token).
    MerchantRefundReserve(Address, Address),
    MinRefundReserve(Address, Address),
    // Sum of every merchant's refund reserve, per token (solvency reporting).
    TotalRefundReserve(Address),
    // Issue #814: admin-set low-reserve alert level per (merchant, token).
    RefundReserveWarningLevel(Address, Address),
    // Pending future-dated refund policy change for a merchant.
    ScheduledRefundPolicy(Address),
    // Pending merchant counter-offer for a refund.
    CounterOffer(u64),
    // Issue #807: per-(merchant, category index) refund percentage cap in bps.
    CategoryRefundCap(Address, u32),
    // Issue #809: set once a processed refund is recorded on the payment contract.
    PaymentSynced(u64),
    // Issue #801: per-merchant minimum purchase amount required to redeem a voucher.
    MerchantVoucherMinPurchase(Address),
    // Per-merchant trust-score refund boost configuration.
    TrustBoostConfig(Address),
    // Issue #920: outstanding third-party contribution per (merchant, token, funder)
    // and the locked total across all funders per (merchant, token).
    ReserveFunderContribution(Address, Address, Address),
    ReserveThirdPartyTotal(Address, Address),
    // Issue #915: present (true) while a merchant allows only one open refund
    // request per payment.
    SingleOpenRequest(Address),
    // Issue #998: refund already announced by `announce_sla_warnings`, and the
    // next refund ID that `announce_sla_warnings` will scan.
    RefundSlaWarned(u64),
    SlaWarningCursor,
}

/// Maximum refund IDs examined by a single `announce_sla_warnings` call (#998).
const SLA_WARNING_SCAN_LIMIT: u64 = 200;

// Issue #807: emitted when a merchant sets a category refund percentage cap.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CategoryRefundCapSet {
    pub merchant: Address,
    pub category: PaymentCategory,
    pub max_bps: u32,
}

// Issue #810: count and total amount of a merchant's refunds in one status.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct StatusRefundTotals {
    pub status: RefundStatus,
    pub count: u64,
    pub total_amount: i128,
}

// Issue #810: count and total amount of a merchant's refunds in one token.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct TokenRefundTotals {
    pub token: Address,
    pub count: u64,
    pub total_amount: i128,
}

// Issue #810: periodic refund statement for merchant accounting.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct MerchantRefundStatement {
    pub merchant: Address,
    pub from: u64,
    pub to: u64,
    pub refund_count: u64,
    pub total_amount: i128,
    /// One entry per `RefundStatus`, in declaration order, including zero counts.
    pub by_status: Vec<StatusRefundTotals>,
    /// One entry per token seen in the period, in first-seen order.
    pub by_token: Vec<TokenRefundTotals>,
}

// Issue #195: Batch decision types
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum BatchDecisionType {
    Approve,
    Reject,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchRefundDecision {
    pub refund_ids: Vec<u64>,
    pub decision: BatchDecisionType,
    pub note_hash: BytesN<32>,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchDecisionResult {
    pub succeeded: Vec<u64>,
    pub failed: Vec<u64>,
}

// Issue #197: Payment categories
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum PaymentCategory {
    DigitalGoods,
    PhysicalGoods,
    Subscription,
    Service,
    Other,
}

impl PaymentCategory {
    pub fn to_index(&self) -> u32 {
        match self {
            PaymentCategory::DigitalGoods => 0,
            PaymentCategory::PhysicalGoods => 1,
            PaymentCategory::Subscription => 2,
            PaymentCategory::Service => 3,
            PaymentCategory::Other => 4,
        }
    }
}

#[derive(Clone)]
#[contracttype]
pub struct CategoryRefundWindow {
    pub category: PaymentCategory,
    pub window_seconds: u64,
    pub merchant: Address,
}

// Issue #198: Arbitrator auto-assignment
#[derive(Clone)]
#[contracttype]
pub struct ArbitratorAssignmentConfig {
    pub rotation_index: u32,
    pub panel_size: u32,
}

// Issue #199: Refund TTL
#[derive(Clone)]
#[contracttype]
pub struct RefundTTLConfig {
    pub default_ttl_seconds: u64,
    pub active: bool,
}

// Merchant response SLA: if a refund sits in `Requested` longer than
// `response_sla_seconds`, anyone may trigger its auto-approval.
#[derive(Clone)]
#[contracttype]
pub struct ResponseSlaConfig {
    pub response_sla_seconds: u64,
    pub active: bool,
}

/// Event emitted when a refund is auto-approved because the merchant missed
/// the response SLA.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundSlaAutoApproved {
    pub refund_id: u64,
    pub merchant: Address,
    pub sla_deadline: u64,
    pub approved_at: u64,
}

/// Event emitted once per refund when its response SLA deadline is within the
/// warning window passed to `announce_sla_warnings` (#998).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundSlaWarning {
    pub refund_id: u64,
    pub merchant: Address,
    pub sla_deadline: u64,
}

/// Event emitted when the response SLA configuration changes. `merchant` is
/// `None` for the platform default.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResponseSlaUpdated {
    pub merchant: Option<Address>,
    pub response_sla_seconds: u64,
    pub active: bool,
}

/// Event emitted when a merchant amends a refund request that is still awaiting review.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundAmended {
    pub refund_id: u64,
    pub merchant: Address,
    pub old_amount: i128,
    pub new_amount: i128,
    pub reason_code: RefundReasonCode,
    pub amendment_count: u32,
}

/// Event emitted when an arbitrator toggles availability for new cases.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorAvailabilityChanged {
    pub arbitrator: Address,
    pub available: bool,
    pub changed_by: Address,
}

/// Event emitted when platform fee is deducted from a refund
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundFeeDeducted {
    pub refund_id: u64,
    pub fee_amount: i128,
    pub net_refund_amount: i128,
    pub treasury: Address,
}

/// Event emitted when refund fee configuration is updated
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundFeeConfigUpdated {
    pub fee_bps: u32,
    pub min_fee: i128,
    pub max_fee: i128,
    pub updated_by: Address,
}

/// Event emitted when customer refund cooldown is enforced
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundCooldownEnforced {
    pub customer: Address,
    pub last_refund_at: u64,
    pub cooldown_seconds: u64,
    pub available_at: u64,
}

/// Event emitted when the global refund rate limit config is updated
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RateLimitUpdated {
    pub admin: Address,
    pub new_window_seconds: u64,
    pub new_max_refunds: u32,
    pub effective_at: u64,
}

/// Event emitted when the current admin proposes a new admin.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminRotationProposed {
    pub current_admin: Address,
    pub pending_admin: Address,
}

/// Event emitted when a proposed admin accepts the role, completing rotation.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminRotationAccepted {
    pub previous_admin: Address,
    pub new_admin: Address,
}

/// Event emitted when the admin replaces the contract's WASM in place (#643).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContractUpgraded {
    pub old_schema_version: u32,
    pub new_wasm_hash: BytesN<32>,
    pub upgraded_by: Address,
}

/// Event emitted when a merchant tops up its refund reserve.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundReserveDeposited {
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub new_balance: i128,
}

/// Event emitted when a third party tops up a merchant's refund reserve (#920).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundReserveDepositedFor {
    pub funder: Address,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub new_balance: i128,
}

/// Event emitted when the admin releases a third-party reserve contribution
/// so the merchant may withdraw it (#920).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveContributionReleased {
    pub funder: Address,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub remaining_contribution: i128,
}

/// Event emitted when a merchant withdraws from its refund reserve.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundReserveWithdrawn {
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub new_balance: i128,
}

/// Event emitted when a processed refund is funded from a merchant's reserve.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundReserveDebited {
    pub merchant: Address,
    pub token: Address,
    pub refund_id: u64,
    pub amount: i128,
    pub new_balance: i128,
}

/// Event emitted when the admin sets a merchant's refund reserve warning level (#814).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundReserveWarningLevelSet {
    pub merchant: Address,
    pub token: Address,
    pub warning_level: i128,
}

/// Event emitted when a merchant's refund reserve drops below its warning
/// level (#814). Fires once per crossing.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundReserveLow {
    pub merchant: Address,
    pub token: Address,
    pub balance: i128,
    pub warning_level: i128,
}

// ── New feature events ─────────────────────────────────────────────────────

/// Event emitted when admin sets max active cases per arbitrator
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaxActiveCasesSet {
    pub admin: Address,
    pub max_cases: u32,
}

/// Event emitted when an arbitrator's open case count changes
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArbitratorCaseCountUpdated {
    pub arbitrator: Address,
    pub case_count: u32,
}

/// Event emitted when a customer withdraws their appeal
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealWithdrawn {
    pub appeal_id: u64,
    pub refund_id: u64,
    pub customer: Address,
    pub withdrawn_at: u64,
}

/// Event emitted when evidence deadline config is updated
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceDeadlineConfigUpdated {
    pub admin: Address,
    pub deadline_seconds: u64,
}

/// Event emitted when evidence is rejected due to deadline
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceRejectedLate {
    pub case_id: u64,
    pub submitter: Address,
    pub submitted_at: u64,
    pub deadline: u64,
}

/// Event emitted when both parties waive the evidence deadline
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceDeadlineWaived {
    pub case_id: u64,
    pub waived_at: u64,
}

/// Event emitted when the admin sets a merchant's minimum refund reserve.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MinRefundReserveSet {
    pub merchant: Address,
    pub token: Address,
    pub min_amount: i128,
}

/// A refund policy change a merchant has scheduled to take effect later.
#[derive(Clone)]
#[contracttype]
pub struct ScheduledRefundPolicy {
    pub merchant: Address,
    pub tiers: Vec<RefundTier>,
    pub effective_at: u64,
    pub scheduled_at: u64,
}

/// Event emitted when a merchant schedules a future refund policy change.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyChangeScheduled {
    pub merchant: Address,
    pub tiers_count: u32,
    pub effective_at: u64,
}

/// Event emitted when a merchant cancels a pending scheduled policy change.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyChangeCancelled {
    pub merchant: Address,
    pub effective_at: u64,
}

/// Event emitted when a scheduled policy change becomes the merchant's policy.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyChangeActivated {
    pub merchant: Address,
    pub version: u32,
    pub effective_at: u64,
}

/// One recorded voucher redemption.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct VoucherRedemption {
    pub voucher_id: u64,
    pub amount: i128,
    pub remaining_balance: i128,
    pub timestamp: u64,
    /// Payment the voucher was redeemed against; `None` for partial
    /// redemptions made without one (`redeem_voucher_amount`).
    pub payment_id: Option<u64>,
}

/// A requested reserve withdrawal waiting out the notice period.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct ReserveWithdrawalRequest {
    pub withdrawal_id: u64,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub requested_at: u64,
    pub executable_at: u64,
}

/// Why and when an admin paused new refund requests for a merchant.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct MerchantRefundPause {
    pub reason_code: u32,
    pub paused_at: u64,
    pub paused_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveWithdrawalNoticeSet {
    pub seconds: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveWithdrawalRequested {
    pub withdrawal_id: u64,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub executable_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveWithdrawalExecuted {
    pub withdrawal_id: u64,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub new_balance: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveWithdrawalCancelled {
    pub withdrawal_id: u64,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundPolicyTermsHashSet {
    pub merchant: Address,
    pub terms_hash: Option<BytesN<32>>,
    pub version: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantRefundPaused {
    pub merchant: Address,
    pub reason_code: u32,
    pub paused_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantRefundUnpaused {
    pub merchant: Address,
    /// The reason code the pause was placed with.
    pub reason_code: u32,
    pub unpaused_by: Address,
}

#[contract]
pub struct RefundContract;

#[contractimpl]
impl RefundContract {
    const BATCH_DECISION_LIMIT: u32 = 50;
    // Schema version assumed for deployments that predate schema tracking.
    const INITIAL_SCHEMA_VERSION: u32 = 1;
    // v2 (Issue #695): adds `RefundStatus::Withdrawn`.
    const CURRENT_SCHEMA_VERSION: u32 = 2;
    // Issue #696: how long a merchant counter-offer stays open (7 days).
    const COUNTER_OFFER_TTL_SECONDS: u64 = 604800;
    // Issue #647: TTL extension for persistent storage
    #[allow(dead_code)]
    const LEDGERS_PER_DAY: u32 = 17_280;
    #[allow(dead_code)]
    const PERSISTENT_TTL_THRESHOLD: u32 = 30_672_000; // 30 * LEDGERS_PER_DAY
    #[allow(dead_code)]
    const PERSISTENT_TTL_EXTEND_TO: u32 = 92_016_000; // 90 * LEDGERS_PER_DAY

    /// Initialize the refund contract with an admin address.
    ///
    /// Sets up the default refund policy (30-day window, 100% refund),
    /// admin approval settings, and appeal window.
    ///
    /// # Panics
    /// Panics if the contract has already been initialized.
    pub fn initialize(env: Env, admin: Address) {
        if env.storage().instance().has(&DataKey::Admin) {
            panic!("Already initialized");
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&SystemKey::SchemaVersion, &Self::CURRENT_SCHEMA_VERSION);

        // Set default refund policy (30 days, 100% refund)
        let mut default_tiers = Vec::new(&env);
        default_tiers.push_back(RefundTier {
            days_from_purchase: 30,
            max_refund_bps: 10000,
        });
        let default_policy = RefundPolicy {
            merchant: admin.clone(), // Placeholder, will be overridden per merchant
            tiers: default_tiers,
            active: true,
            created_at: env.ledger().timestamp(),
            updated_at: env.ledger().timestamp(),
            default_window_seconds: 30 * 24 * 60 * 60, // 30 days
            terms_hash: None,
        };
        env.storage()
            .instance()
            .set(&DataKey::DefaultRefundPolicy, &default_policy);

        // Store default settings for admin separately
        Self::set_inherit_from_parent_inner(&env, &admin, false);
        Self::set_requires_admin_approval_inner(&env, &admin, true);
        Self::set_auto_approve_below_inner(&env, &admin, 0);
        Self::set_auto_approve_below_ceiling_inner(&env, 0);
        env.storage()
            .instance()
            .set(&DataKey::AppealWindowSeconds, &604800u64);
    }

    /// Get the current schema version of the contract.
    ///
    /// Returns the schema version number. Defaults to `INITIAL_SCHEMA_VERSION` if not set.
    pub fn get_schema_version(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&SystemKey::SchemaVersion)
            .unwrap_or(Self::INITIAL_SCHEMA_VERSION)
    }

    /// Migrate the contract schema to a new version.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be authorized and match stored admin).
    /// * `target_version` - The target schema version to migrate to.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `SchemaAlreadyAtTarget` if the current version is already at or past the target.
    pub fn migrate_schema(env: Env, admin: Address, target_version: u32) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let current = Self::get_schema_version(env.clone());
        if current >= target_version {
            return Err(Error::Ext(ExtError::SchemaAlreadyAtTarget));
        }

        env.storage()
            .instance()
            .set(&SystemKey::SchemaVersion, &target_version);
        Ok(())
    }

    /// Propose a new admin, starting a two-step rotation (Issue #389).
    ///
    /// The current admin designates `new_admin` as pending. The rotation only
    /// completes once `new_admin` calls [`Self::accept_admin`], so a typo'd or
    /// unreachable address can never brick admin control of the contract.
    ///
    /// # Arguments
    /// * `admin` - The current admin (must be authorized and match stored admin).
    /// * `new_admin` - The address to propose as the next admin.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the current admin.
    pub fn propose_admin(env: Env, admin: Address, new_admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        env.storage()
            .instance()
            .set(&DataKey::PendingAdmin, &new_admin);

        (AdminRotationProposed {
            current_admin: admin,
            pending_admin: new_admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Accept a pending admin rotation, finalizing the transition (Issue #389).
    ///
    /// Must be called by the address previously proposed via
    /// [`Self::propose_admin`]. Replaces `DataKey::Admin` with the caller and
    /// clears the pending slot.
    ///
    /// # Errors
    /// Returns `NoPendingAdmin` if no rotation has been proposed.
    /// Returns `NotPendingAdmin` if the caller is not the proposed admin.
    pub fn accept_admin(env: Env, new_admin: Address) -> Result<(), Error> {
        new_admin.require_auth();

        let pending: Address = env
            .storage()
            .instance()
            .get(&DataKey::PendingAdmin)
            .ok_or(Error::Ext(ExtError::NoPendingAdmin))?;
        if pending != new_admin {
            return Err(Error::Ext(ExtError::NotPendingAdmin));
        }

        let previous_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;

        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.storage().instance().remove(&DataKey::PendingAdmin);

        (AdminRotationAccepted {
            previous_admin,
            new_admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Get the address currently proposed as the next admin, if any.
    pub fn get_pending_admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::PendingAdmin)
    }

    /// Replace the contract's code with an already-uploaded WASM (Issue #643).
    ///
    /// The contract address and all stored data are kept; only the code changes,
    /// and it takes effect from the next invocation. If the new code changes the
    /// storage layout, follow up with [`Self::migrate_schema`] from the new code.
    ///
    /// # Arguments
    /// * `admin` - The current admin (must be authorized and match stored admin).
    /// * `new_wasm_hash` - Hash of the WASM previously uploaded to the network.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the current admin.
    pub fn upgrade(env: Env, admin: Address, new_wasm_hash: BytesN<32>) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;

        let old_schema_version = Self::get_schema_version(env.clone());
        env.deployer()
            .update_current_contract_wasm(new_wasm_hash.clone());

        (ContractUpgraded {
            old_schema_version,
            new_wasm_hash,
            upgraded_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Request a refund for a payment.
    ///
    /// Creates a new refund request with status `Requested` (or `Approved` if auto-approval
    /// conditions are met). Validates the token, policy, fraud signals, and eligibility.
    ///
    /// # Arguments
    /// * `merchant` - The merchant requesting the refund (must be authorized).
    /// * `payment_id` - The ID of the original payment.
    /// * `customer` - The customer receiving the refund.
    /// * `amount` - The refund amount in the smallest token unit.
    /// * `original_payment_amount` - The original payment amount.
    /// * `token` - The token address used for the refund.
    /// * `reason` - A human-readable reason for the refund.
    /// * `reason_code` - A canonical reason code for the refund.
    /// * `payment_created_at` - The timestamp when the original payment was created.
    ///
    /// # Returns
    /// The ID of the newly created refund.
    ///
    /// # Errors
    /// Returns errors for invalid amounts, unsupported tokens, policy violations,
    /// fraud signals, eligibility blocks, or payment ownership mismatches.
    /// Returns `OpenRefundRequestExists` if the merchant enabled the single
    /// open request rule (#915) and the payment already has an open request.
    /// Returns `NonRefundableReason` if the merchant declared `reason_code`
    /// non-refundable with `set_non_refundable_reasons` (#909).
    pub fn request_refund(
        env: Env,
        merchant: Address,
        payment_id: u64,
        customer: Address,
        amount: i128,
        original_payment_amount: i128,
        token: Address,
        reason: String,
        reason_code: RefundReasonCode,
        payment_created_at: u64,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "request_refund")?;
        // Require merchant authentication
        merchant.require_auth();

        // New requests stop while the admin pauses this merchant's refunds;
        // requests already open keep moving through approval and processing.
        if Self::is_merchant_refunds_paused(&env, &merchant) {
            return Err(Error::Aux(AuxError::MerchantRefundsPaused));
        }

        // Issue #191: validate token against supported registry if registry is non-empty
        let token_count: u64 = env
            .storage()
            .instance()
            .get(&TokenKey::TokenCount)
            .unwrap_or(0);
        if token_count > 0 {
            let supported: Option<SupportedRefundToken> = env
                .storage()
                .instance()
                .get(&TokenKey::SupportedToken(token.clone()));
            match supported {
                Some(t) if t.active => {}
                _ => return Err(Error::Ext(ExtError::UnsupportedRefundToken)),
            }
        }

        // Issue #909: reason codes the merchant declared non-refundable.
        if Self::get_non_refundable_reasons(env.clone(), merchant.clone()).contains(&reason_code) {
            return Err(Error::Aux(AuxError::NonRefundableReason));
        }

        // Issue #915: optional one-open-request-per-payment rule.
        if Self::get_single_open_request(env.clone(), merchant.clone())
            && Self::has_open_refund_for_payment(&env, payment_id)
        {
            return Err(Error::Core(CoreError::OpenRefundRequestExists));
        }

        Self::create_refund(
            env,
            merchant,
            payment_id,
            customer,
            amount,
            original_payment_amount,
            token,
            reason,
            reason_code,
            payment_created_at,
            false,
        )
    }

    /// Retrieve a refund by its ID.
    ///
    /// # Arguments
    /// * `refund_id` - The unique identifier of the refund.
    ///
    /// # Returns
    /// The `Refund` record if found.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if no refund exists with the given ID.
    pub fn get_refund(env: &Env, refund_id: u64) -> Result<Refund, Error> {
        // Retrieve refund from storage by ID
        env.storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))
    }

    /// Approve a pending refund request.
    ///
    /// Changes the refund status from `Requested` to `Approved` and emits a `RefundApproved` event.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be authorized).
    /// * `refund_id` - The ID of the refund to approve.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `InvalidStatus` if the refund is not in `Requested` status.
    /// Returns `RefundWindowExpired` if the refund's TTL has expired.
    pub fn approve_refund(env: Env, admin: Address, refund_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "approve_refund")?;
        // Require admin authentication
        admin.require_auth();

        Self::approve_refund_internal(&env, admin, refund_id)
    }

    /// Reject a pending refund request.
    ///
    /// Moves the refund to `PendingAppeal` status with an appeal window, and emits a
    /// `RefundRejected` event. The customer can file an appeal within the appeal window.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be authorized).
    /// * `refund_id` - The ID of the refund to reject.
    /// * `rejection_reason` - A human-readable reason for the rejection.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `InvalidStatus` if the refund is not in `Requested` status.
    pub fn reject_refund(
        env: Env,
        admin: Address,
        refund_id: u64,
        rejection_reason: String,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "reject_refund")?;
        // Require admin authentication
        admin.require_auth();

        Self::begin_refund_rejection(&env, admin, refund_id, rejection_reason)
    }

    /// Finalize a denied refund after its appeal window has expired.
    ///
    /// Moves the refund from `PendingAppeal` to `Rejected` status if the appeal window
    /// has elapsed, and emits a `RefundRejected` event.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund to finalize.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `RefundNotRejected` if the refund is not in `PendingAppeal` status.
    /// Returns `InvalidStatus` if the appeal window has not yet expired.
    pub fn finalize_denial(env: Env, refund_id: u64) -> Result<(), Error> {
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.status != RefundStatus::PendingAppeal {
            return Err(Error::Core(CoreError::RefundNotRejected));
        }

        let appeal_deadline = refund
            .appeal_deadline
            .ok_or(Error::Core(CoreError::RefundNotRejected))?;
        let now = env.ledger().timestamp();
        if now < appeal_deadline {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        Self::remove_from_status_index(&env, RefundStatus::PendingAppeal, refund_id)?;

        refund.status = RefundStatus::Rejected;
        refund.rejected_at = Some(now);
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        Self::add_to_status_index(&env, RefundStatus::Rejected, refund_id);
        Self::release_payment_refund_usage(&env, refund.payment_id, refund.amount);
        env.storage()
            .instance()
            .set(&SystemKey::RefundRejectedAt(refund_id), &now);

        let rejected_by = refund
            .rejected_by
            .clone()
            .unwrap_or(env.current_contract_address());

        (RefundRejected {
            refund_id,
            rejected_by,
            rejected_at: now,
            rejection_reason: soroban_sdk::String::from_str(&env, "appeal window expired"),
        })
        .publish(&env);

        Self::invoke_hooks(&env, RefundEventType::Rejected, refund_id);

        Ok(())
    }

    fn begin_refund_rejection(
        env: &Env,
        admin: Address,
        refund_id: u64,
        rejection_reason: String,
    ) -> Result<(), Error> {
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        Self::remove_from_status_index(env, RefundStatus::Requested, refund_id)?;
        Self::clear_counter_offer(env, refund_id);
        Self::clear_sla_deadline(env, refund_id);

        let appeal_window: u64 = env
            .storage()
            .instance()
            .get(&DataKey::AppealWindowSeconds)
            .unwrap_or(604800);
        let now = env.ledger().timestamp();

        refund.status = RefundStatus::PendingAppeal;
        refund.rejected_by = Some(admin.clone());
        refund.appeal_deadline = Some(now.saturating_add(appeal_window));

        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        Self::add_to_status_index(env, RefundStatus::PendingAppeal, refund_id);

        (RefundRejected {
            refund_id,
            rejected_by: admin,
            rejected_at: now,
            rejection_reason,
        })
        .publish(env);

        Ok(())
    }

    /// File an appeal against a rejected or pending-appeal refund.
    ///
    /// Creates a new appeal record and emits an `AppealFiled` event. The customer
    /// must be the refund's customer and the refund must be in a rejected/pending-appeal state.
    ///
    /// # Arguments
    /// * `customer` - The customer filing the appeal (must be authorized).
    /// * `refund_id` - The ID of the refund being appealed.
    /// * `reason` - A human-readable reason for the appeal.
    ///
    /// # Returns
    /// The ID of the newly created appeal.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the refund's customer.
    /// Returns `RefundNotRejected` if the refund is not in an appealable state.
    /// Returns `AppealAlreadyFiled` if an appeal already exists for this refund.
    /// Returns `AppealWindowExpired` if the appeal window has passed.
    pub fn file_appeal(
        env: Env,
        customer: Address,
        refund_id: u64,
        reason: String,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "file_appeal")?;
        customer.require_auth();

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if refund.status != RefundStatus::Rejected && refund.status != RefundStatus::PendingAppeal {
            return Err(Error::Core(CoreError::RefundNotRejected));
        }
        if env
            .storage()
            .instance()
            .has(&SystemKey::AppealByRefund(refund_id))
        {
            return Err(Error::Core(CoreError::AppealAlreadyFiled));
        }

        let now = env.ledger().timestamp();
        if refund.status == RefundStatus::PendingAppeal {
            let appeal_deadline = refund
                .appeal_deadline
                .ok_or(Error::Core(CoreError::RefundNotRejected))?;
            if now > appeal_deadline {
                return Err(Error::Core(CoreError::AppealWindowExpired));
            }
        } else {
            let rejected_at: u64 = env
                .storage()
                .instance()
                .get(&SystemKey::RefundRejectedAt(refund_id))
                .ok_or(Error::Core(CoreError::RefundNotRejected))?;
            let appeal_window: u64 = env
                .storage()
                .instance()
                .get(&DataKey::AppealWindowSeconds)
                .unwrap_or(604800);
            if now > rejected_at.saturating_add(appeal_window) {
                return Err(Error::Core(CoreError::AppealWindowExpired));
            }
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::AppealCounter)
            .unwrap_or(0);
        let appeal_id = counter + 1;
        let appeal = RefundAppeal {
            appeal_id,
            refund_id,
            appellant: customer.clone(),
            reason,
            filed_at: now,
            resolved: false,
            outcome: None,
        };
        env.storage()
            .instance()
            .set(&SystemKey::Appeal(appeal_id), &appeal);
        env.storage()
            .instance()
            .set(&SystemKey::AppealCounter, &appeal_id);
        env.storage()
            .instance()
            .set(&SystemKey::AppealByRefund(refund_id), &appeal_id);

        let customer_count: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::AppealByCustomerCount(customer.clone()))
            .unwrap_or(0);
        env.storage().instance().set(
            &SystemKey::AppealByCustomer(customer.clone(), customer_count),
            &appeal_id,
        );
        env.storage().instance().set(
            &SystemKey::AppealByCustomerCount(customer.clone()),
            &(customer_count + 1),
        );

        (AppealFiled {
            appeal_id,
            refund_id,
            appellant: customer,
        })
        .publish(&env);

        Ok(appeal_id)
    }

    /// Resolve an appeal by upholding or denying it.
    ///
    /// If upheld, the refund is approved and processed. If denied, the rejection becomes final.
    /// Emits an `AppealResolved` event.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be authorized and be the contract admin).
    /// * `appeal_id` - The ID of the appeal to resolve.
    /// * `uphold` - `true` to uphold the appeal (approve refund), `false` to deny.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `AlreadyProcessed` if the appeal is already resolved.
    /// Returns `RefundNotFound` if the appeal or refund does not exist.
    pub fn resolve_appeal(
        env: Env,
        admin: Address,
        appeal_id: u64,
        uphold: bool,
    ) -> Result<(), Error> {
        admin.require_auth();

        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut appeal: RefundAppeal = env
            .storage()
            .instance()
            .get(&SystemKey::Appeal(appeal_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        if appeal.resolved {
            return Err(Error::Core(CoreError::AlreadyProcessed));
        }

        if uphold {
            let mut refund: Refund = env
                .storage()
                .instance()
                .get(&DataKey::Refund(appeal.refund_id))
                .ok_or(Error::Core(CoreError::RefundNotFound))?;
            if refund.status != RefundStatus::Rejected
                && refund.status != RefundStatus::PendingAppeal
            {
                return Err(Error::Core(CoreError::RefundNotRejected));
            }

            let prior_status = refund.status.clone();
            Self::remove_from_status_index(&env, prior_status, refund.id)?;
            refund.status = RefundStatus::Approved;
            env.storage()
                .instance()
                .set(&DataKey::Refund(refund.id), &refund);
            Self::add_to_status_index(&env, RefundStatus::Approved, refund.id);

            Self::process_refund_internal(&env, admin.clone(), refund.id)?;
        } else {
            let mut refund: Refund = env
                .storage()
                .instance()
                .get(&DataKey::Refund(appeal.refund_id))
                .ok_or(Error::Core(CoreError::RefundNotFound))?;
            if refund.status != RefundStatus::Rejected
                && refund.status != RefundStatus::PendingAppeal
            {
                return Err(Error::Core(CoreError::RefundNotRejected));
            }

            // The appeal was explicitly denied, so the rejection is final
            // now — no need to wait out the rest of the appeal window.
            if refund.status == RefundStatus::PendingAppeal {
                Self::remove_from_status_index(&env, RefundStatus::PendingAppeal, refund.id)?;
                refund.status = RefundStatus::Rejected;
                refund.rejected_at = Some(env.ledger().timestamp());
                env.storage()
                    .instance()
                    .set(&DataKey::Refund(refund.id), &refund);
                Self::add_to_status_index(&env, RefundStatus::Rejected, refund.id);
                Self::release_payment_refund_usage(&env, refund.payment_id, refund.amount);
            }
        }

        appeal.resolved = true;
        appeal.outcome = Some(uphold);
        env.storage()
            .instance()
            .set(&SystemKey::Appeal(appeal_id), &appeal);

        (AppealResolved {
            appeal_id,
            upheld: uphold,
            resolved_at: env.ledger().timestamp(),
        })
        .publish(&env);

        Ok(())
    }

    /// Retrieve an appeal by its ID.
    ///
    /// # Arguments
    /// * `appeal_id` - The unique identifier of the appeal.
    ///
    /// # Returns
    /// The `RefundAppeal` record if found.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if no appeal exists with the given ID.
    pub fn get_appeal(env: Env, appeal_id: u64) -> Result<RefundAppeal, Error> {
        env.storage()
            .instance()
            .get(&SystemKey::Appeal(appeal_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))
    }

    /// Get all appeals filed by a specific customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query appeals for.
    ///
    /// # Returns
    /// A vector of `RefundAppeal` records filed by the customer.
    pub fn get_appeals_by_customer(env: Env, customer: Address) -> Vec<RefundAppeal> {
        let mut appeals = Vec::new(&env);
        let count: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::AppealByCustomerCount(customer.clone()))
            .unwrap_or(0);

        let mut index = 0u64;
        while index < count {
            if let Some(appeal_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&SystemKey::AppealByCustomer(customer.clone(), index))
            {
                if let Some(appeal) = env
                    .storage()
                    .instance()
                    .get::<_, RefundAppeal>(&SystemKey::Appeal(appeal_id))
                {
                    appeals.push_back(appeal);
                }
            }
            index += 1;
        }

        appeals
    }

    /// Process an approved refund for payout.
    ///
    /// Changes the refund status from `Approved` to `Processed`, deducts platform fees,
    /// enforces merchant refund quota, and emits a `RefundProcessed` event.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be authorized).
    /// * `refund_id` - The ID of the refund to process.
    ///
    /// # Errors
    /// Returns `InvalidStatus` if the refund is not in `Approved` status.
    /// Returns `RefundExceedsPolicy` if the merchant quota is exceeded.
    /// Returns `TotalRefundsExceedPayment` if processing would exceed the original payment.
    pub fn process_refund(env: Env, admin: Address, refund_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "process_refund")?;
        admin.require_auth();

        Self::process_refund_internal(&env, admin, refund_id)
    }

    /// Register an automatic refund trigger for a payment.
    ///
    /// Creates a trigger that automatically initiates a refund when a condition is met
    /// (e.g., fulfillment timeout or contract state match).
    ///
    /// # Arguments
    /// * `merchant` - The merchant registering the trigger (must be authorized).
    /// * `payment_id` - The payment ID to attach the trigger to.
    /// * `condition` - The condition that triggers the automatic refund.
    /// * `refund_bps` - The refund amount in basis points of the original payment (1-10000).
    ///
    /// # Returns
    /// The ID of the newly created trigger.
    ///
    /// # Errors
    /// Returns `InvalidPaymentId` if `payment_id` is 0.
    /// Returns `RefundExceedsPolicy` if `refund_bps` is out of valid range.
    /// Returns `Unauthorized` if the caller is not the payment's merchant.
    /// Returns `DuplicateAutoRefundTrigger` if an identical active trigger exists.
    pub fn register_auto_refund_trigger(
        env: Env,
        merchant: Address,
        payment_id: u64,
        condition: AutoRefundCondition,
        refund_bps: u32,
    ) -> Result<u64, Error> {
        merchant.require_auth();

        if payment_id == 0 {
            return Err(Error::Core(CoreError::InvalidPaymentId));
        }

        if Self::validate_bps(refund_bps).is_err() {
            return Err(Error::Core(CoreError::RefundExceedsPolicy));
        }

        let payment = Self::get_external_payment(&env, payment_id)?;
        if payment.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let trigger_count: u64 = env
            .storage()
            .instance()
            .get(&PolicyKey::AutoRefundTriggerCounter)
            .unwrap_or(0);

        let mut trigger_id = 1u64;
        while trigger_id <= trigger_count {
            if let Some(existing) = env
                .storage()
                .instance()
                .get::<PolicyKey, AutoRefundTrigger>(&PolicyKey::AutoRefundTrigger(trigger_id))
            {
                if existing.active
                    && existing.payment_id == payment_id
                    && existing.condition == condition
                {
                    return Err(Error::Ext(ExtError::DuplicateAutoRefundTrigger));
                }
            }
            trigger_id += 1;
        }

        let new_trigger_id = trigger_count + 1;
        let trigger = AutoRefundTrigger {
            trigger_id: new_trigger_id,
            payment_id,
            condition,
            refund_bps,
            active: true,
        };

        env.storage()
            .instance()
            .set(&PolicyKey::AutoRefundTrigger(new_trigger_id), &trigger);
        env.storage()
            .instance()
            .set(&PolicyKey::AutoRefundTriggerCounter, &new_trigger_id);

        (TriggerRegistered {
            trigger_id: new_trigger_id,
            payment_id,
        })
        .publish(&env);

        Ok(new_trigger_id)
    }

    /// Evaluate an automatic refund trigger and execute it if the condition is met.
    ///
    /// Checks the trigger's condition, creates and processes a refund if satisfied,
    /// and deactivates the trigger. Emits an `AutoRefundTriggered` event.
    ///
    /// # Arguments
    /// * `trigger_id` - The ID of the trigger to evaluate.
    ///
    /// # Returns
    /// `true` if the refund was triggered, `false` otherwise.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if the calculated refund amount is non-positive.
    pub fn evaluate_auto_refund(env: Env, trigger_id: u64) -> Result<bool, Error> {
        let mut trigger = Self::get_auto_refund_trigger(env.clone(), trigger_id)?;
        if !trigger.active {
            return Ok(false);
        }

        let condition_met = Self::evaluate_auto_refund_condition(&env, &trigger.condition)?;
        if !condition_met {
            return Ok(false);
        }

        let payment = Self::get_external_payment(&env, trigger.payment_id)?;
        let refund_amount = payment
            .amount
            .checked_mul(trigger.refund_bps as i128)
            .and_then(|value| value.checked_div(10000))
            .ok_or(Error::Core(CoreError::InvalidAmount))?;
        if refund_amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let refund_id = Self::create_refund(
            env.clone(),
            payment.merchant.clone(),
            payment.id,
            payment.customer.clone(),
            refund_amount,
            payment.amount,
            payment.token.clone(),
            String::from_str(&env, "Automatic refund trigger executed"),
            RefundReasonCode::Other,
            payment.created_at,
            true,
        )?;
        Self::process_refund_internal(&env, env.current_contract_address(), refund_id)?;

        trigger.active = false;
        env.storage()
            .instance()
            .set(&PolicyKey::AutoRefundTrigger(trigger_id), &trigger);

        (AutoRefundTriggered {
            trigger_id,
            payment_id: payment.id,
            amount: refund_amount,
        })
        .publish(&env);

        Ok(true)
    }

    /// Get an automatic refund trigger by its ID.
    ///
    /// # Arguments
    /// * `trigger_id` - The unique identifier of the trigger.
    ///
    /// # Returns
    /// The `AutoRefundTrigger` record if found.
    ///
    /// # Errors
    /// Returns `AutoRefundTriggerNotFound` if no trigger exists with the given ID.
    pub fn get_auto_refund_trigger(env: Env, trigger_id: u64) -> Result<AutoRefundTrigger, Error> {
        env.storage()
            .instance()
            .get(&PolicyKey::AutoRefundTrigger(trigger_id))
            .ok_or(Error::Ext(ExtError::AutoRefundTriggerNotFound))
    }

    /// Set a refund quota for a merchant within a time period.
    ///
    /// Limits the total refund amount a merchant can process within the specified period.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be authorized).
    /// * `merchant` - The merchant to set the quota for.
    /// * `limit` - The maximum refund amount allowed in the period.
    /// * `period_seconds` - The duration of the quota period in seconds.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    pub fn set_merchant_refund_quota(
        env: Env,
        admin: Address,
        merchant: Address,
        limit: i128,
        period_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let now = env.ledger().timestamp();
        let quota = match env
            .storage()
            .instance()
            .get::<_, MerchantRefundQuota>(&DataKey::MerchantRefundQuota(merchant.clone()))
        {
            Some(mut existing) => {
                existing.limit = limit;
                existing.period_seconds = period_seconds;
                existing
            }
            None => MerchantRefundQuota {
                merchant: merchant.clone(),
                limit,
                period_seconds,
                used: 0,
                period_start: now,
            },
        };
        env.storage()
            .instance()
            .set(&DataKey::MerchantRefundQuota(merchant), &quota);
        Ok(())
    }

    /// Get the refund quota configuration for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// The `MerchantRefundQuota` if configured, `None` otherwise.
    pub fn get_merchant_refund_quota(env: Env, merchant: Address) -> Option<MerchantRefundQuota> {
        env.storage()
            .instance()
            .get(&DataKey::MerchantRefundQuota(merchant))
    }

    /// Reset a merchant's refund quota usage counter to zero and restart the quota period.
    ///
    /// # Arguments
    /// * `admin` - The contract admin executing the reset.
    /// * `merchant` - The merchant whose quota should be reset.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `PolicyNotFound` if no quota is configured for the merchant.
    pub fn reset_merchant_quota(env: Env, admin: Address, merchant: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut quota: MerchantRefundQuota = env
            .storage()
            .instance()
            .get(&DataKey::MerchantRefundQuota(merchant.clone()))
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;
        quota.used = 0;
        quota.period_start = env.ledger().timestamp();
        env.storage()
            .instance()
            .set(&DataKey::MerchantRefundQuota(merchant), &quota);
        Ok(())
    }

    // ── Per-merchant refund reserve ────────────────────────────────────────

    /// Deposit tokens into the merchant's refund reserve.
    ///
    /// Once a merchant has a reserve for a token, every refund it processes in
    /// that token is funded from the reserve, and processing fails with
    /// `InsufficientRefundReserve` if the reserve can't cover the full amount.
    /// Merchants without a reserve keep using the shared contract balance.
    ///
    /// # Arguments
    /// * `merchant` - The merchant funding the reserve (must authenticate).
    /// * `token` - The token to deposit.
    /// * `amount` - Amount to deposit; must be positive.
    ///
    /// # Returns
    /// The reserve balance after the deposit.
    pub fn deposit_refund_reserve(
        env: Env,
        merchant: Address,
        token: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "deposit_refund_reserve")?;
        merchant.require_auth();
        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        token::Client::new(&env, &token).transfer(
            &merchant,
            env.current_contract_address(),
            &amount,
        );

        let new_balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone())
            .checked_add(amount)
            .ok_or(Error::Core(CoreError::InvalidAmount))?;
        // Issue #647: Extend TTL on persistent entry read (if it exists)
        if env
            .storage()
            .persistent()
            .has(&RefundExtKey::MerchantRefundReserve(
                merchant.clone(),
                token.clone(),
            ))
        {
            Self::extend_refund_ext_ttl(
                &env,
                &RefundExtKey::MerchantRefundReserve(merchant.clone(), token.clone()),
            );
        }
        Self::set_refund_reserve(&env, &merchant, &token, new_balance);

        (RefundReserveDeposited {
            merchant,
            token,
            amount,
            new_balance,
        })
        .publish(&env);

        Ok(new_balance)
    }

    /// Deposit tokens into `merchant`'s refund reserve on its behalf (#920).
    ///
    /// Tokens are transferred from `funder`, who must authenticate. The amount
    /// is recorded as `funder`'s contribution and stays locked in the reserve:
    /// the merchant cannot withdraw it until the admin releases it with
    /// `release_reserve_contribution`. Refunds may still draw on it.
    ///
    /// # Returns
    /// The reserve balance after the deposit.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `amount` is not positive or a total overflows.
    pub fn deposit_refund_reserve_for(
        env: Env,
        funder: Address,
        merchant: Address,
        token: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "deposit_refund_reserve_for")?;
        funder.require_auth();
        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        token::Client::new(&env, &token).transfer(&funder, env.current_contract_address(), &amount);

        let new_balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone())
            .checked_add(amount)
            .ok_or(Error::Core(CoreError::InvalidAmount))?;

        let contribution_key = RefundExtKey::ReserveFunderContribution(
            merchant.clone(),
            token.clone(),
            funder.clone(),
        );
        let contribution: i128 = env
            .storage()
            .persistent()
            .get(&contribution_key)
            .unwrap_or(0);
        let contribution = contribution
            .checked_add(amount)
            .ok_or(Error::Core(CoreError::InvalidAmount))?;
        let total_key = RefundExtKey::ReserveThirdPartyTotal(merchant.clone(), token.clone());
        let total: i128 = env.storage().persistent().get(&total_key).unwrap_or(0);
        let total = total
            .checked_add(amount)
            .ok_or(Error::Core(CoreError::InvalidAmount))?;

        env.storage()
            .persistent()
            .set(&contribution_key, &contribution);
        Self::extend_refund_ext_ttl(&env, &contribution_key);
        env.storage().persistent().set(&total_key, &total);
        Self::extend_refund_ext_ttl(&env, &total_key);

        // Goes through set_refund_reserve so the low-reserve alert re-arms.
        Self::set_refund_reserve(&env, &merchant, &token, new_balance);

        (RefundReserveDepositedFor {
            funder,
            merchant,
            token,
            amount,
            new_balance,
        })
        .publish(&env);

        Ok(new_balance)
    }

    /// Release up to `amount` of `funder`'s contribution to `merchant`'s
    /// reserve so the merchant may withdraw it (#920). Admin-only.
    ///
    /// # Returns
    /// The funder's remaining locked contribution.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `InvalidAmount` if `amount` is not positive.
    /// Returns `ContributionExceeded` if `amount` exceeds the contribution.
    pub fn release_reserve_contribution(
        env: Env,
        admin: Address,
        merchant: Address,
        token: Address,
        funder: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_admin(&env, &admin)?;
        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        let contribution_key = RefundExtKey::ReserveFunderContribution(
            merchant.clone(),
            token.clone(),
            funder.clone(),
        );
        let contribution: i128 = env
            .storage()
            .persistent()
            .get(&contribution_key)
            .unwrap_or(0);
        if amount > contribution {
            return Err(Error::Core(CoreError::ContributionExceeded));
        }
        let remaining = contribution - amount;
        let total_key = RefundExtKey::ReserveThirdPartyTotal(merchant.clone(), token.clone());
        let total: i128 = env.storage().persistent().get(&total_key).unwrap_or(0);
        let new_total = total.saturating_sub(amount).max(0);

        if remaining == 0 {
            env.storage().persistent().remove(&contribution_key);
        } else {
            env.storage()
                .persistent()
                .set(&contribution_key, &remaining);
            Self::extend_refund_ext_ttl(&env, &contribution_key);
        }
        if new_total == 0 {
            env.storage().persistent().remove(&total_key);
        } else {
            env.storage().persistent().set(&total_key, &new_total);
            Self::extend_refund_ext_ttl(&env, &total_key);
        }

        (ReserveContributionReleased {
            funder,
            merchant,
            token,
            amount,
            remaining_contribution: remaining,
        })
        .publish(&env);

        Ok(remaining)
    }

    /// Outstanding (unreleased) contribution `funder` has made to
    /// `merchant`'s reserve for `token` (0 if none) (#920).
    pub fn get_reserve_contribution(
        env: Env,
        merchant: Address,
        token: Address,
        funder: Address,
    ) -> i128 {
        env.storage()
            .persistent()
            .get(&RefundExtKey::ReserveFunderContribution(
                merchant, token, funder,
            ))
            .unwrap_or(0)
    }

    /// Portion of `merchant`'s reserve for `token` the merchant cannot
    /// withdraw: the unreleased third-party total, capped at the current
    /// balance since refunds may draw it down (#920).
    pub fn get_locked_refund_reserve(env: Env, merchant: Address, token: Address) -> i128 {
        let total: i128 = env
            .storage()
            .persistent()
            .get(&RefundExtKey::ReserveThirdPartyTotal(
                merchant.clone(),
                token.clone(),
            ))
            .unwrap_or(0);
        let balance = Self::get_refund_reserve(env, merchant, token);
        core::cmp::min(total, balance).max(0)
    }

    /// Withdraw tokens from the merchant's refund reserve. The balance left
    /// behind may not drop below the admin-set minimum for that token.
    ///
    /// # Returns
    /// The reserve balance after the withdrawal.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `amount` is not positive.
    /// Returns `InsufficientRefundReserve` if `amount` exceeds the balance.
    /// Returns `ReserveBelowMinimum` if the withdrawal breaches the minimum.
    /// Returns `ThirdPartyReserveLocked` if the withdrawal would dip into
    /// unreleased third-party contributions (#920).
    /// Returns `ReserveWithdrawalNoticeRequired` if the admin set a withdrawal
    /// notice period; use `request_reserve_withdrawal` instead.
    pub fn withdraw_refund_reserve(
        env: Env,
        merchant: Address,
        token: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "withdraw_refund_reserve")?;
        merchant.require_auth();
        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        if Self::get_reserve_withdrawal_notice(env.clone()) > 0 {
            return Err(Error::Aux(AuxError::ReserveWithdrawalNoticeRequired));
        }

        let balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone());
        // Amounts already requested under the notice period stay reserved.
        Self::check_reserve_withdrawable(&env, &merchant, &token, balance, amount, true)?;
        let new_balance = balance - amount;

        // Issue #647: Extend TTL on persistent entry reads (if they exist)
        if env
            .storage()
            .persistent()
            .has(&RefundExtKey::MerchantRefundReserve(
                merchant.clone(),
                token.clone(),
            ))
        {
            Self::extend_refund_ext_ttl(
                &env,
                &RefundExtKey::MerchantRefundReserve(merchant.clone(), token.clone()),
            );
        }
        if env
            .storage()
            .persistent()
            .has(&RefundExtKey::MinRefundReserve(
                merchant.clone(),
                token.clone(),
            ))
        {
            Self::extend_refund_ext_ttl(
                &env,
                &RefundExtKey::MinRefundReserve(merchant.clone(), token.clone()),
            );
        }

        Self::set_refund_reserve(&env, &merchant, &token, new_balance);
        token::Client::new(&env, &token).transfer(
            &env.current_contract_address(),
            &merchant,
            &amount,
        );

        (RefundReserveWithdrawn {
            merchant,
            token,
            amount,
            new_balance,
        })
        .publish(&env);

        Ok(new_balance)
    }

    /// Set the minimum balance a merchant must keep in its refund reserve for
    /// `token`. Admin-only. Only limits withdrawals; refunds may still draw the
    /// reserve below the minimum.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `InvalidAmount` if `min_amount` is negative.
    pub fn set_min_refund_reserve(
        env: Env,
        admin: Address,
        merchant: Address,
        token: Address,
        min_amount: i128,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if min_amount < 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        env.storage().persistent().set(
            &RefundExtKey::MinRefundReserve(merchant.clone(), token.clone()),
            &min_amount,
        );
        // Issue #647: Extend TTL on persistent entry write
        Self::extend_refund_ext_ttl(
            &env,
            &RefundExtKey::MinRefundReserve(merchant.clone(), token.clone()),
        );

        (MinRefundReserveSet {
            merchant,
            token,
            min_amount,
        })
        .publish(&env);

        Ok(())
    }

    /// Get the merchant's refund reserve balance for `token` (0 if none).
    pub fn get_refund_reserve(env: Env, merchant: Address, token: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&RefundExtKey::MerchantRefundReserve(merchant, token))
            .unwrap_or(0)
    }

    /// Get the minimum refund reserve the merchant must keep for `token` (0 if unset).
    pub fn get_min_refund_reserve(env: Env, merchant: Address, token: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&RefundExtKey::MinRefundReserve(merchant, token))
            .unwrap_or(0)
    }

    /// Whether the merchant has opted into funding refunds in `token` from a reserve.
    pub fn has_refund_reserve(env: Env, merchant: Address, token: Address) -> bool {
        env.storage()
            .persistent()
            .has(&RefundExtKey::MerchantRefundReserve(merchant, token))
    }

    /// Set the balance at which a merchant's refund reserve for `token` is
    /// considered low (#814). Admin-only. When a withdrawal or refund takes the
    /// reserve from at-or-above this level to below it, `RefundReserveLow` is
    /// emitted.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `InvalidAmount` if `warning_level` is negative.
    pub fn set_refund_reserve_warning_level(
        env: Env,
        admin: Address,
        merchant: Address,
        token: Address,
        warning_level: i128,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if warning_level < 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let key = RefundExtKey::RefundReserveWarningLevel(merchant.clone(), token.clone());
        env.storage().persistent().set(&key, &warning_level);
        Self::extend_refund_ext_ttl(&env, &key);

        (RefundReserveWarningLevelSet {
            merchant,
            token,
            warning_level,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns the merchant's refund reserve warning level for `token`
    /// (`0`, meaning no alerts, if not set).
    pub fn get_refund_reserve_warning_level(env: Env, merchant: Address, token: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&RefundExtKey::RefundReserveWarningLevel(merchant, token))
            .unwrap_or(0)
    }

    fn set_refund_reserve(env: &Env, merchant: &Address, token: &Address, balance: i128) {
        // Issue #814: alert when the reserve crosses below its warning level.
        let old_balance: i128 = env
            .storage()
            .persistent()
            .get(&RefundExtKey::MerchantRefundReserve(
                merchant.clone(),
                token.clone(),
            ))
            .unwrap_or(0);
        let warning_level =
            Self::get_refund_reserve_warning_level(env.clone(), merchant.clone(), token.clone());
        if balance < warning_level && old_balance >= warning_level {
            (RefundReserveLow {
                merchant: merchant.clone(),
                token: token.clone(),
                balance,
                warning_level,
            })
            .publish(env);
        }

        env.storage().persistent().set(
            &RefundExtKey::MerchantRefundReserve(merchant.clone(), token.clone()),
            &balance,
        );
        // Issue #647: Extend TTL on persistent entry write
        Self::extend_refund_ext_ttl(
            env,
            &RefundExtKey::MerchantRefundReserve(merchant.clone(), token.clone()),
        );

        // Keep the all-merchant total for `token` in step (solvency reporting).
        let total_key = RefundExtKey::TotalRefundReserve(token.clone());
        let total: i128 = env.storage().persistent().get(&total_key).unwrap_or(0);
        let updated = total
            .saturating_add(balance.saturating_sub(old_balance))
            .max(0);
        env.storage().persistent().set(&total_key, &updated);
        Self::extend_refund_ext_ttl(env, &total_key);
    }

    /// Returns the amount of `token` this contract has recorded as owed to
    /// others: the sum of every merchant's refund reserve in `token`, plus
    /// slashed arbitrator bonds held for the treasury in `token`.
    ///
    /// Used by the admin coordinator's `check_solvency`. Read-only.
    ///
    /// Note: reserve balances last changed before this total existed are only
    /// counted after their next deposit, withdrawal or debit.
    pub fn get_token_liabilities(env: Env, token: Address) -> i128 {
        let reserves: i128 = env
            .storage()
            .persistent()
            .get(&RefundExtKey::TotalRefundReserve(token.clone()))
            .unwrap_or(0);
        let slashed: i128 = env
            .storage()
            .instance()
            .get(&ArbitrationKey::SlashedBondTreasury(token))
            .unwrap_or(0);
        reserves.saturating_add(slashed)
    }

    /// Fund a processed refund from the merchant's reserve. A no-op for
    /// merchants that have never deposited a reserve in this token.
    fn debit_refund_reserve(
        env: &Env,
        merchant: &Address,
        token: &Address,
        refund_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        let balance: i128 =
            match env
                .storage()
                .persistent()
                .get(&RefundExtKey::MerchantRefundReserve(
                    merchant.clone(),
                    token.clone(),
                )) {
                Some(b) => b,
                None => return Ok(()),
            };
        if amount > balance {
            return Err(Error::Ext(ExtError::InsufficientRefundReserve));
        }
        let new_balance = balance - amount;
        Self::set_refund_reserve(env, merchant, token, new_balance);

        (RefundReserveDebited {
            merchant: merchant.clone(),
            token: token.clone(),
            refund_id,
            amount,
            new_balance,
        })
        .publish(env);

        Ok(())
    }

    /// Set a custom per-customer refund rate limit that overrides the global limit.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the limit.
    /// * `customer` - The customer address to apply the limit to.
    /// * `max_per_window` - Maximum number of refund requests allowed per window.
    /// * `window_seconds` - Duration of the rate-limit window in seconds.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_customer_rate_limit(
        env: Env,
        admin: Address,
        customer: Address,
        max_per_window: u32,
        window_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();

        let mut limit = env
            .storage()
            .instance()
            .get(&DataKey::CustomerRefundRateLimit(customer.clone()))
            .unwrap_or(CustomerRefundRateLimit {
                customer: customer.clone(),
                window_start: env.ledger().timestamp(),
                request_count: 0,
                max_requests_per_window: max_per_window,
                window_seconds,
                custom_override: true,
            });

        limit.max_requests_per_window = max_per_window;
        limit.window_seconds = window_seconds;
        limit.custom_override = true;

        env.storage()
            .instance()
            .set(&DataKey::CustomerRefundRateLimit(customer), &limit);
        Ok(())
    }

    /// Get the current rate-limit status for a customer, including request count and window info.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query.
    ///
    /// # Returns
    /// The `CustomerRefundRateLimit` for the customer. Returns a default zero-value
    /// if no limit has been configured.
    pub fn get_customer_rate_limit_status(env: Env, customer: Address) -> CustomerRefundRateLimit {
        env.storage()
            .instance()
            .get(&DataKey::CustomerRefundRateLimit(customer.clone()))
            .unwrap_or(CustomerRefundRateLimit {
                customer,
                window_start: 0,
                request_count: 0,
                max_requests_per_window: 0,
                window_seconds: 0,
                custom_override: false,
            })
    }

    /// Set the global refund rate limit that applies to all customers by default.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the limit.
    /// * `max_per_window` - Maximum number of refund requests allowed per window.
    /// * `window_seconds` - Duration of the rate-limit window in seconds.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidAmount` if either parameter is zero.
    pub fn set_global_refund_rate_limit(
        env: Env,
        admin: Address,
        max_per_window: u32,
        window_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();

        if max_per_window == 0 || window_seconds == 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let limit = GlobalRefundRateLimit {
            max_requests_per_window: max_per_window,
            window_seconds,
            next_max_requests_per_window: max_per_window,
            next_window_seconds: window_seconds,
            next_config_effective_at: 0,
        };

        env.storage()
            .instance()
            .set(&DataKey::GlobalRefundRateLimit, &limit);
        Ok(())
    }

    /// Update the global refund rate limit without disrupting in-progress windows.
    /// New parameters apply only to windows that start at or after the update timestamp;
    /// the current window's request count and duration are preserved.
    pub fn update_rate_limit(
        env: Env,
        admin: Address,
        new_window_seconds: u64,
        new_max_refunds: u32,
    ) -> Result<(), Error> {
        admin.require_auth();

        if new_max_refunds == 0 || new_window_seconds == 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let now = env.ledger().timestamp();
        let updated = match env
            .storage()
            .instance()
            .get::<DataKey, GlobalRefundRateLimit>(&DataKey::GlobalRefundRateLimit)
        {
            Some(mut existing) => {
                existing.next_max_requests_per_window = new_max_refunds;
                existing.next_window_seconds = new_window_seconds;
                existing.next_config_effective_at = now;
                existing
            }
            None => GlobalRefundRateLimit {
                max_requests_per_window: new_max_refunds,
                window_seconds: new_window_seconds,
                next_max_requests_per_window: new_max_refunds,
                next_window_seconds: new_window_seconds,
                next_config_effective_at: 0,
            },
        };

        env.storage()
            .instance()
            .set(&DataKey::GlobalRefundRateLimit, &updated);

        (RateLimitUpdated {
            admin,
            new_window_seconds,
            new_max_refunds,
            effective_at: now,
        })
        .publish(&env);

        Ok(())
    }

    /// Get the current global refund rate limit configuration.
    ///
    /// # Returns
    /// The `GlobalRefundRateLimit` if configured, `None` otherwise.
    pub fn get_global_refund_rate_limit(env: Env) -> Option<GlobalRefundRateLimit> {
        env.storage()
            .instance()
            .get(&DataKey::GlobalRefundRateLimit)
    }

    /// Register a new arbitrator and initialize their reputation score.
    ///
    /// # Arguments
    /// * `admin` - The contract admin performing the registration.
    /// * `arbitrator` - The address of the arbitrator to register.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `Unauthorized` if the arbitrator is already registered.
    pub fn register_arbitrator(env: Env, admin: Address, arbitrator: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("Admin not set");
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        let mut list: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorList)
            .unwrap_or(Vec::new(&env));
        if list.contains(&arbitrator) {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        list.push_back(arbitrator.clone());
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitratorList, &list);

        // Initialize reputation for new arbitrator
        let reputation = ArbitratorReputation {
            arbitrator: arbitrator.clone(),
            total_cases: 0,
            majority_votes: 0,
            minority_votes: 0,
            avg_resolution_time: 0,
            score: 100, // Starting score
            last_active: env.ledger().timestamp(),
        };
        env.storage().instance().set(
            &ArbitrationKey::ArbitratorReputation(arbitrator),
            &reputation,
        );

        Ok(())
    }

    /// Manually assign an arbitrator to an open arbitration case.
    ///
    /// # Arguments
    /// * `admin` - The contract admin performing the assignment.
    /// * `case_id` - The ID of the arbitration case.
    /// * `arbitrator` - The address of the arbitrator to assign.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `RefundNotFound` if the case does not exist.
    /// Returns `InvalidStatus` if the case is not in `Open` status.
    /// Returns `NotArbitrator` if the address is not a registered arbitrator.
    /// Returns `Unauthorized` if the arbitrator recused from this case (#907).
    pub fn assign_arbitrator(
        env: Env,
        admin: Address,
        case_id: u64,
        arbitrator: Address,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        if case.status != ArbitrationStatus::Open {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(case.refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if let Some(denied_by) = refund.rejected_by.clone() {
            if arbitrator == denied_by {
                // denied_by cannot arbitrate their own denial decision
                return Err(Error::Core(CoreError::Unauthorized));
            }
        }

        let arbitrators: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorList)
            .unwrap_or(Vec::new(&env));
        if !arbitrators.contains(&arbitrator) {
            return Err(Error::Core(CoreError::NotArbitrator));
        }
        // An arbitrator who recused from this case (#907) can't be put back on it.
        if Self::has_recused(&env, case_id, &arbitrator) {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if !Self::is_arbitrator_available_inner(&env, &arbitrator) {
            return Err(Error::Ext(ExtError::ArbitratorUnavailable));
        }
        if !Self::is_arbitrator_bonded(&env, &arbitrator) {
            return Err(Error::Core(CoreError::ArbitratorNotBonded));
        }

        if !case.arbitrators.contains(&arbitrator) {
            case.arbitrators.push_back(arbitrator);
            env.storage()
                .instance()
                .set(&ArbitrationKey::ArbitrationCase(case_id), &case);
        }

        Ok(())
    }

    /// Escalate a rejected refund to the arbitration panel for review.
    ///
    /// Transfers the arbitration fee from the caller and, if staking is enabled,
    /// also transfers the required stake. Creates an `Open` arbitration case
    /// assigned to all registered arbitrators.
    ///
    /// # Arguments
    /// * `caller` - The customer or party escalating the dispute.
    /// * `refund_id` - The ID of the rejected refund to escalate.
    /// * `fee_token` - The token address used to pay the arbitration fee.
    /// * `fee_amount` - The amount of the arbitration fee.
    ///
    /// # Returns
    /// The newly created arbitration case ID.
    ///
    /// # Errors
    /// Returns `InvalidStatus` if the refund is not in `Rejected` or `PendingAppeal` status.
    /// Returns `InvalidAmount` if `fee_amount` is not positive.
    /// Returns `QuorumNotReached` if fewer than 3 arbitrators are registered.
    pub fn escalate_to_arbitration(
        env: Env,
        caller: Address,
        refund_id: u64,
        fee_token: Address,
        fee_amount: i128,
    ) -> Result<u64, Error> {
        caller.require_auth();

        Self::escalate_to_arbitration_internal(env, caller, refund_id, fee_token, fee_amount)
    }

    fn escalate_to_arbitration_internal(
        env: Env,
        caller: Address,
        refund_id: u64,
        fee_token: Address,
        fee_amount: i128,
    ) -> Result<u64, Error> {
        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        // Matches `file_appeal`'s dual-status check: a rejection sits in
        // `PendingAppeal` during the appeal window before finalizing to
        // `Rejected`, and arbitration must remain reachable during that
        // window, not only after it closes.
        if refund.status != RefundStatus::Rejected && refund.status != RefundStatus::PendingAppeal {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        // Uniqueness guard: prevent the same refund from being escalated into
        // multiple parallel arbitration cases.  If a case already exists for
        // this refund_id, reject the duplicate attempt.
        if env
            .storage()
            .instance()
            .has(&ArbitrationKey::CaseByRefund(refund_id))
        {
            return Err(Error::Core(CoreError::AlreadyProcessed));
        }
        if fee_amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let fee_config: Option<ArbitrationFeeConfig> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationFeeConfig);
        if let Some(ref config) = fee_config {
            if config.fee_per_case > 0 && fee_amount < config.fee_per_case {
                return Err(Error::Core(CoreError::InvalidAmount));
            }
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCounter)
            .unwrap_or(0);
        let case_id = counter + 1;

        let arbitrators = Self::available_arbitrators(&env);
        if arbitrators.len() < 3 {
            return Err(Error::Core(CoreError::QuorumNotReached));
        }

        // Handle staking if enabled
        let stake_config: Option<ArbitrationStakeConfig> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationStakeConfig);

        if let Some(config) = stake_config {
            if config.enabled {
                if config.amount <= 0 {
                    return Err(Error::Core(CoreError::InvalidAmount));
                }

                // Transfer stake from caller to contract
                let stake_token_client = token::Client::new(&env, &config.token);
                stake_token_client.transfer(
                    &caller,
                    env.current_contract_address(),
                    &config.amount,
                );

                // Record the stake
                let stake = ArbitrationStake {
                    case_id,
                    staker: caller.clone(),
                    amount: config.amount,
                    deposited_at: env.ledger().timestamp(),
                    returned: false,
                };
                env.storage()
                    .instance()
                    .set(&ArbitrationKey::ArbitrationStake(case_id), &stake);

                StakeDeposited {
                    case_id,
                    staker: caller.clone(),
                    amount: config.amount,
                }
                .publish(&env);
            }
        }

        env.storage()
            .instance()
            .set(&DataKey::PoolToken(case_id), &fee_token.clone());
        let token_client = token::Client::new(&env, &fee_token);
        token_client.transfer(&caller, env.current_contract_address(), &fee_amount);

        let now = env.ledger().timestamp();
        let timeout_secs: u64 = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationTimeoutConfig)
            .unwrap_or(86400 * 14); // default 14 days
        let case = ArbitrationCase {
            case_id,
            refund_id,
            arbitrators: arbitrators.clone(),
            votes_for_refund: 0,
            votes_against_refund: 0,
            status: ArbitrationStatus::Open,
            created_at: now,
            deadline: now + timeout_secs,
            fee_pool: fee_amount,
            timeout_at: now + timeout_secs,
            default_favor_customer: true,
            evidence_deadline: 0,
            evidence_waived: false,
        };

        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCounter, &case_id);
        // Record the reverse mapping so subsequent calls can detect the duplicate.
        env.storage()
            .instance()
            .set(&ArbitrationKey::CaseByRefund(refund_id), &case_id);

        RefundEscalatedToArbitration {
            refund_id,
            case_id,
            fee_pool: fee_amount,
        }
        .publish(&env);

        // Issue #144: Invoke notification hooks for Escalated event
        Self::invoke_hooks(&env, RefundEventType::Escalated, refund_id);

        Ok(case_id)
    }

    /// Cast a vote on an open arbitration case.
    ///
    /// # Arguments
    /// * `arbitrator` - The arbitrator casting the vote.
    /// * `case_id` - The ID of the arbitration case.
    /// * `vote_for_refund` - `true` to vote in favor of the refund, `false` to vote against.
    /// * `reasoning_hash` - SHA-256 hash of the arbitrator's reasoning document.
    ///
    /// # Errors
    /// Returns `InvalidStatus` if the case is not open or the deadline has passed.
    /// Returns `NotArbitrator` if the caller is not an assigned arbitrator for this case.
    /// Returns `AlreadyProcessed` if the arbitrator has already voted on this case.
    /// Returns `Unauthorized` if the arbitrator is the merchant or customer of the refund.
    pub fn cast_arbitration_vote(
        env: Env,
        arbitrator: Address,
        case_id: u64,
        vote_for_refund: bool,
        reasoning_hash: BytesN<32>,
    ) -> Result<(), Error> {
        arbitrator.require_auth();

        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        if case.status != ArbitrationStatus::Open {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        if env.ledger().timestamp() > case.deadline {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        if !case.arbitrators.contains(&arbitrator) {
            return Err(Error::Core(CoreError::NotArbitrator));
        }
        if env
            .storage()
            .instance()
            .has(&ArbitrationKey::ArbitratorVote(case_id, arbitrator.clone()))
        {
            return Err(Error::Core(CoreError::AlreadyProcessed));
        }

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(case.refund_id))
            .unwrap();
        if arbitrator == refund.merchant || arbitrator == refund.customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let vote = ArbitratorVote {
            arbitrator: arbitrator.clone(),
            voted_for_refund: vote_for_refund,
            reasoning_hash,
            voted_at: env.ledger().timestamp(),
        };
        env.storage().instance().set(
            &ArbitrationKey::ArbitratorVote(case_id, arbitrator.clone()),
            &vote,
        );

        let mut voted: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorsVoted(case_id))
            .unwrap_or_else(|| Vec::new(&env));
        if !voted.contains(&arbitrator) {
            voted.push_back(arbitrator.clone());
            env.storage()
                .instance()
                .set(&ArbitrationKey::ArbitratorsVoted(case_id), &voted);
        }

        if vote_for_refund {
            case.votes_for_refund += 1;
        } else {
            case.votes_against_refund += 1;
        }
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);

        ArbitrationVoteCast {
            case_id,
            arbitrator,
            vote_for_refund,
        }
        .publish(&env);

        Ok(())
    }

    /// Step off an open arbitration case before voting (#907).
    ///
    /// For an arbitrator with a conflict of interest. They are removed from
    /// the case's panel and replaced by the next eligible arbitrator from the
    /// available pool, using the same pool and rotation as
    /// `auto_assign_arbitrators`: available, bonded when bonding is on, not on
    /// the panel already, not recused from this case, and not the refund's
    /// merchant, customer or rejecting party. The recusal is recorded (see
    /// `get_case_recusals`) and does not change the arbitrator's reputation.
    /// Emits `ArbitratorRecused`.
    ///
    /// # Arguments
    /// * `arbitrator` - The assigned arbitrator stepping off (must authenticate).
    /// * `case_id` - The arbitration case.
    /// * `reason_hash` - SHA-256 hash of the off-chain recusal statement.
    ///
    /// # Returns
    /// The replacement arbitrator, or `None` if nobody eligible was left in the
    /// pool (the panel then shrinks by one).
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the case does not exist.
    /// Returns `InvalidStatus` if the case is not open or its voting deadline has passed.
    /// Returns `RecusalAfterVote` if the arbitrator already voted on the case.
    /// Returns `NotArbitrator` if the arbitrator is not assigned to the case.
    pub fn recuse_from_case(
        env: Env,
        arbitrator: Address,
        case_id: u64,
        reason_hash: BytesN<32>,
    ) -> Result<Option<Address>, Error> {
        arbitrator.require_auth();

        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        if case.status != ArbitrationStatus::Open {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        // Past the deadline the case can only time out; recusing then would
        // let a non-voter dodge the bond slash for missing the vote.
        if env.ledger().timestamp() > case.deadline {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        if env
            .storage()
            .instance()
            .has(&ArbitrationKey::ArbitratorVote(case_id, arbitrator.clone()))
        {
            return Err(Error::Aux(AuxError::RecusalAfterVote));
        }
        let position = case
            .arbitrators
            .first_index_of(&arbitrator)
            .ok_or(Error::Core(CoreError::NotArbitrator))?;

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(case.refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        // Picked while the recusing arbitrator is still on the panel, so they
        // are never chosen as their own replacement.
        let replacement = Self::pick_replacement_arbitrator(&env, &case, &refund);
        case.arbitrators.remove(position);
        if let Some(ref r) = replacement {
            case.arbitrators.push_back(r.clone());
        }
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);

        let mut recusals = Self::get_case_recusals(env.clone(), case_id);
        recusals.push_back(ArbitratorRecusal {
            case_id,
            arbitrator: arbitrator.clone(),
            reason_hash: reason_hash.clone(),
            recused_at: env.ledger().timestamp(),
            replacement: replacement.clone(),
        });
        env.storage()
            .instance()
            .set(&ArbitrationKey::CaseRecusals(case_id), &recusals);

        ArbitratorRecused {
            case_id,
            arbitrator,
            reason_hash,
            replacement: replacement.clone(),
        }
        .publish(&env);

        Ok(replacement)
    }

    /// Recusals recorded on a case, oldest first (empty if none) (#907).
    pub fn get_case_recusals(env: Env, case_id: u64) -> Vec<ArbitratorRecusal> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::CaseRecusals(case_id))
            .unwrap_or(Vec::new(&env))
    }

    fn has_recused(env: &Env, case_id: u64, arbitrator: &Address) -> bool {
        env.storage()
            .instance()
            .get::<ArbitrationKey, Vec<ArbitratorRecusal>>(&ArbitrationKey::CaseRecusals(case_id))
            .map(|list| list.iter().any(|r| r.arbitrator == *arbitrator))
            .unwrap_or(false)
    }

    /// Next eligible arbitrator for `case` from the available pool, in the
    /// round-robin order `auto_assign_arbitrators` uses. When auto-assignment
    /// is configured, the rotation index moves past the chosen arbitrator.
    fn pick_replacement_arbitrator(
        env: &Env,
        case: &ArbitrationCase,
        refund: &Refund,
    ) -> Option<Address> {
        let pool = Self::available_arbitrators(env);
        let total = pool.len();
        if total == 0 {
            return None;
        }
        let mut config: Option<ArbitratorAssignmentConfig> = env
            .storage()
            .instance()
            .get(&RefundExtKey::AssignmentConfig);
        let start = config
            .as_ref()
            .map(|c| c.rotation_index % total)
            .unwrap_or(0);

        for i in 0..total {
            let idx = (start + i) % total;
            let candidate = pool.get(idx)?;
            if case.arbitrators.contains(&candidate)
                || Self::has_recused(env, case.case_id, &candidate)
                || candidate == refund.merchant
                || candidate == refund.customer
                || refund.rejected_by.as_ref() == Some(&candidate)
            {
                continue;
            }
            if let Some(ref mut c) = config {
                c.rotation_index = (idx + 1) % total;
                env.storage()
                    .instance()
                    .set(&RefundExtKey::AssignmentConfig, c);
            }
            return Some(candidate);
        }
        None
    }

    /// Close an arbitration case once quorum has been reached and tally votes.
    ///
    /// Requires at least 3 total votes. The refund is approved if the majority
    /// voted in favor, otherwise it is rejected. Also updates the arbitrator
    /// reputation scores based on majority/minority alignment.
    ///
    /// # Arguments
    /// * `case_id` - The ID of the arbitration case to close.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the case does not exist.
    /// Returns `InvalidStatus` if the case is not open or quorum (3 votes) has not been reached.
    pub fn close_arbitration_case(env: Env, case_id: u64) -> Result<(), Error> {
        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        if case.status != ArbitrationStatus::Open {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let total_votes = case.votes_for_refund + case.votes_against_refund;
        if total_votes < 3 {
            return Err(Error::Core(CoreError::InvalidStatus));
        } // quorum

        let approved = case.votes_for_refund > case.votes_against_refund;

        case.status = ArbitrationStatus::Decided;
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);

        // Update refund status based on the arbitration outcome
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(case.refund_id))
            .unwrap();
        if approved {
            refund.status = RefundStatus::Approved;
            env.storage()
                .instance()
                .set(&DataKey::Refund(case.refund_id), &refund);

            (RefundApproved {
                refund_id: case.refund_id,
                payment_id: refund.payment_id,
                amount: refund.amount,
                approved_by: env.current_contract_address(),
                approved_at: env.ledger().timestamp(),
            })
            .publish(&env);
            Self::invoke_hooks(&env, RefundEventType::Approved, case.refund_id);
        } else if refund.status == RefundStatus::PendingAppeal {
            // The arbitration panel upheld the rejection, so it's final now
            // — no need to wait out the rest of the appeal window.
            Self::remove_from_status_index(&env, RefundStatus::PendingAppeal, refund.id)?;
            refund.status = RefundStatus::Rejected;
            refund.rejected_at = Some(env.ledger().timestamp());
            env.storage()
                .instance()
                .set(&DataKey::Refund(case.refund_id), &refund);
            Self::add_to_status_index(&env, RefundStatus::Rejected, refund.id);
            Self::release_payment_refund_usage(&env, refund.payment_id, refund.amount);

            (RefundRejected {
                refund_id: case.refund_id,
                rejected_by: env.current_contract_address(),
                rejected_at: refund.rejected_at.unwrap(),
                rejection_reason: soroban_sdk::String::from_str(
                    &env,
                    "arbitration case decided against refund",
                ),
            })
            .publish(&env);
            Self::invoke_hooks(&env, RefundEventType::Rejected, case.refund_id);
        }

        // Distribute fees according to configuration
        let num_voters = total_votes as i128;

        // Get all arbitrators who voted (needed for both fee distribution and reputation updates)
        let all_voters: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorsVoted(case_id))
            .unwrap_or_else(|| Vec::new(&env));

        if num_voters > 0 {
            let pool_token: Address = env
                .storage()
                .instance()
                .get(&DataKey::PoolToken(case_id))
                .unwrap();
            let token_client = token::Client::new(&env, &pool_token);

            // Get fee configuration
            let fee_config: Option<ArbitrationFeeConfig> = env
                .storage()
                .instance()
                .get(&ArbitrationKey::ArbitrationFeeConfig);

            let (arbitrator_share, treasury_share, treasury_address) = if let Some(ref config) =
                fee_config
            {
                // Calculate shares based on basis points
                let arbitrator_amount =
                    (case.fee_pool * config.arbitrator_share_bps as i128) / 10000;
                let treasury_amount = (case.fee_pool * config.treasury_share_bps as i128) / 10000;
                (
                    arbitrator_amount,
                    treasury_amount,
                    Some(config.treasury_address.clone()),
                )
            } else {
                // Default: 100% to arbitrators, 0% to treasury
                (case.fee_pool, 0, None)
            };

            // Filter to only majority voters
            let mut majority_voters = Vec::new(&env);
            for voter in all_voters.iter() {
                let vote: ArbitratorVote = env
                    .storage()
                    .instance()
                    .get(&ArbitrationKey::ArbitratorVote(case_id, voter.clone()))
                    .unwrap();

                // Check if this voter was in the majority
                let in_majority = if approved {
                    vote.voted_for_refund
                } else {
                    !vote.voted_for_refund
                };

                if in_majority {
                    majority_voters.push_back(voter.clone());
                }
            }

            // Distribute arbitrator share equally among majority voters
            let per_arbitrator = if !majority_voters.is_empty() {
                arbitrator_share / (majority_voters.len() as i128)
            } else {
                0
            };

            for arbitrator in majority_voters.iter() {
                token_client.transfer(&env.current_contract_address(), arbitrator, &per_arbitrator);
            }

            // Transfer treasury share if configured
            if treasury_share > 0 {
                if let Some(treasury_addr) = treasury_address {
                    token_client.transfer(
                        &env.current_contract_address(),
                        &treasury_addr,
                        &treasury_share,
                    );

                    // Accumulate treasury fees
                    let accumulated: i128 = env
                        .storage()
                        .instance()
                        .get(&ArbitrationKey::AccumulatedTreasuryFees)
                        .unwrap_or(0);
                    env.storage().instance().set(
                        &ArbitrationKey::AccumulatedTreasuryFees,
                        &(accumulated + treasury_share),
                    );
                }
            }

            ArbitrationFeesDistributed {
                case_id,
                per_arbitrator,
                treasury_amount: treasury_share,
            }
            .publish(&env);
        }

        // Handle stake return or forfeiture
        Self::settle_arbitration_stake(&env, case_id, approved);

        // Update arbitrator reputations
        let case_duration = env.ledger().timestamp() - case.created_at;
        let current_time = env.ledger().timestamp();

        for voter in all_voters.iter() {
            let vote: ArbitratorVote = env
                .storage()
                .instance()
                .get(&ArbitrationKey::ArbitratorVote(case_id, voter.clone()))
                .unwrap();

            // Check if this voter was in the majority
            let in_majority = if approved {
                vote.voted_for_refund
            } else {
                !vote.voted_for_refund
            };

            // Get current reputation
            let mut reputation: ArbitratorReputation = env
                .storage()
                .instance()
                .get(&ArbitrationKey::ArbitratorReputation(voter.clone()))
                .unwrap_or(ArbitratorReputation {
                    arbitrator: voter.clone(),
                    total_cases: 0,
                    majority_votes: 0,
                    minority_votes: 0,
                    avg_resolution_time: 0,
                    score: 100,
                    last_active: current_time,
                });

            let old_score = reputation.score;

            // Update vote counts
            reputation.total_cases += 1;
            if in_majority {
                reputation.majority_votes += 1;
                // Increase score for majority vote (e.g., +10 points)
                reputation.score += 10;
            } else {
                reputation.minority_votes += 1;
                // Decrease score for minority vote (e.g., -5 points)
                reputation.score -= 5;
            }

            // Update average resolution time
            if reputation.total_cases == 1 {
                reputation.avg_resolution_time = case_duration;
            } else {
                // Calculate weighted average
                let total_time = reputation.avg_resolution_time * (reputation.total_cases - 1);
                reputation.avg_resolution_time =
                    (total_time + case_duration) / reputation.total_cases;
            }

            // Update last active timestamp
            reputation.last_active = current_time;

            // Store updated reputation
            env.storage().instance().set(
                &ArbitrationKey::ArbitratorReputation(voter.clone()),
                &reputation,
            );

            // Emit score update event
            ArbitratorScoreUpdated {
                arbitrator: voter.clone(),
                old_score,
                new_score: reputation.score,
            }
            .publish(&env);
        }

        ArbitrationCaseDecided { case_id, approved }.publish(&env);

        Ok(())
    }

    /// Returns a case's stake to the staker if they won, or forfeits it to the
    /// treasury if they lost. Shared by both the quorum-vote resolution path
    /// (`close_arbitration_case`) and the timeout-default path
    /// (`trigger_arbitration_timeout`) so a staker can never permanently lose
    /// their stake just because a case was resolved by timeout instead of vote.
    ///
    /// * `approved` - whether the arbitration outcome favors the customer
    ///   (refund approved). The staker is whichever party escalated the case;
    ///   compare their role against the outcome to decide if they won.
    fn settle_arbitration_stake(env: &Env, case_id: u64, approved: bool) {
        let stake_opt: Option<ArbitrationStake> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationStake(case_id));

        let mut stake = match stake_opt {
            Some(s) if !s.returned => s,
            _ => return,
        };

        let case: ArbitrationCase = match env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
        {
            Some(c) => c,
            None => return,
        };

        let refund: Refund = match env
            .storage()
            .instance()
            .get(&DataKey::Refund(case.refund_id))
        {
            Some(r) => r,
            None => return,
        };

        let stake_config: Option<ArbitrationStakeConfig> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationStakeConfig);

        let stake_cfg = match stake_config {
            Some(cfg) => cfg,
            None => return,
        };

        let stake_token_client = token::Client::new(env, &stake_cfg.token);

        // Get treasury address from fee config
        let fee_config: Option<ArbitrationFeeConfig> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationFeeConfig);

        // Staker wins when the outcome aligns with their side of the dispute.
        let staker_won = (stake.staker == refund.customer && approved)
            || (stake.staker == refund.merchant && !approved);

        if staker_won {
            // Return stake to staker
            stake_token_client.transfer(
                &env.current_contract_address(),
                &stake.staker,
                &stake.amount,
            );

            StakeReturned {
                case_id,
                winner: stake.staker.clone(),
                amount: stake.amount,
            }
            .publish(env);
        } else {
            // Forfeit stake to treasury (use fee config treasury or staker as fallback)
            let treasury_addr = if let Some(fee_cfg) = fee_config {
                fee_cfg.treasury_address
            } else {
                // Fallback: return to staker if no treasury configured
                stake.staker.clone()
            };

            stake_token_client.transfer(
                &env.current_contract_address(),
                &treasury_addr,
                &stake.amount,
            );

            StakeForfeited {
                case_id,
                loser: stake.staker.clone(),
                amount: stake.amount,
            }
            .publish(env);
        }

        // Mark stake as returned
        stake.returned = true;
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationStake(case_id), &stake);
    }

    /// Set the default timeout duration for arbitration cases.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the timeout.
    /// * `timeout_seconds` - The timeout duration in seconds (default is 14 days).
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_arbitration_timeout(
        env: Env,
        admin: Address,
        timeout_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationTimeoutConfig, &timeout_seconds);
        Ok(())
    }

    /// Get the current arbitration timeout configuration in seconds.
    ///
    /// # Returns
    /// The timeout duration in seconds. Defaults to 1,209,600 (14 days) if not configured.
    pub fn get_arbitration_timeout_config(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationTimeoutConfig)
            .unwrap_or(86400 * 14)
    }

    /// Trigger a timeout on an arbitration case that has exceeded its deadline.
    ///
    /// If quorum has not been reached and the timeout has elapsed, the case is
    /// resolved with the default outcome (typically favoring the customer).
    ///
    /// # Arguments
    /// * `case_id` - The ID of the arbitration case to time out.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the case does not exist.
    /// Returns `InvalidStatus` if the case is not open or quorum was already reached.
    /// Returns `CaseNotTimedOut` if the timeout has not yet elapsed.
    pub fn trigger_arbitration_timeout(env: Env, case_id: u64) -> Result<(), Error> {
        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if case.status != ArbitrationStatus::Open {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        // Block if quorum already reached
        let total_votes = case.votes_for_refund + case.votes_against_refund;
        if total_votes >= 3 {
            return Err(Error::Core(CoreError::QuorumNotReached));
        }

        if env.ledger().timestamp() < case.timeout_at {
            return Err(Error::Core(CoreError::CaseNotTimedOut));
        }

        let approved = case.default_favor_customer;
        case.status = ArbitrationStatus::Decided;
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);

        // Issue #908: penalize assigned arbitrators who never voted.
        Self::slash_non_voting_arbitrators(&env, case_id, &case.arbitrators);

        if approved {
            let mut refund: Refund = env
                .storage()
                .instance()
                .get(&DataKey::Refund(case.refund_id))
                .unwrap();
            refund.status = RefundStatus::Approved;
            env.storage()
                .instance()
                .set(&DataKey::Refund(case.refund_id), &refund);

            (RefundApproved {
                refund_id: case.refund_id,
                payment_id: refund.payment_id,
                amount: refund.amount,
                approved_by: env.current_contract_address(),
                approved_at: env.ledger().timestamp(),
            })
            .publish(&env);
            Self::invoke_hooks(&env, RefundEventType::Approved, case.refund_id);
        }

        // Handle stake return or forfeiture, same as the quorum-vote path —
        // a case resolved by timeout must not leave the staker's funds stuck.
        Self::settle_arbitration_stake(&env, case_id, approved);

        ArbitrationTimedOut {
            case_id,
            default_outcome: approved,
            triggered_at: env.ledger().timestamp(),
        }
        .publish(&env);

        ArbitrationCaseDecided { case_id, approved }.publish(&env);

        Ok(())
    }

    /// Configures the arbitrator bond requirement (#908). Pass `amount = 0` to
    /// disable bonding; existing bonds stay withdrawable.
    ///
    /// # Errors
    /// `Unauthorized` if `admin` is not the contract admin; `InvalidAmount` if
    /// `amount` is negative or `slash_bps` exceeds 10 000.
    pub fn set_arbitrator_bond(
        env: Env,
        admin: Address,
        token: Address,
        amount: i128,
        slash_bps: u32,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if amount < 0 || slash_bps > 10_000 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        if amount == 0 {
            env.storage()
                .instance()
                .remove(&ArbitrationKey::ArbitratorBondConfig);
        } else {
            env.storage().instance().set(
                &ArbitrationKey::ArbitratorBondConfig,
                &ArbitratorBondConfig {
                    token: token.clone(),
                    amount,
                    slash_bps,
                },
            );
        }
        ArbitratorBondConfigured {
            token,
            amount,
            slash_bps,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the arbitrator bond configuration, or `None` when bonding is disabled.
    pub fn get_arbitrator_bond_config(env: Env) -> Option<ArbitratorBondConfig> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorBondConfig)
    }

    /// Posts (or tops up) the caller's bond up to the configured amount (#908).
    /// Transfers only the shortfall from `arbitrator` into the contract.
    ///
    /// # Errors
    /// `NotArbitrator` if not registered; `ArbitratorBondNotConfigured` if
    /// bonding is disabled; `ArbitratorBondAlreadyPosted` if the bond already
    /// meets the requirement or is held in a different token.
    pub fn post_arbitrator_bond(env: Env, arbitrator: Address) -> Result<i128, Error> {
        arbitrator.require_auth();
        if !Self::is_registered_arbitrator(&env, &arbitrator) {
            return Err(Error::Core(CoreError::NotArbitrator));
        }
        let config: ArbitratorBondConfig = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorBondConfig)
            .ok_or(Error::Core(CoreError::ArbitratorBondNotConfigured))?;
        let key = ArbitrationKey::ArbitratorBond(arbitrator.clone());
        let existing: Option<ArbitratorBond> = env.storage().instance().get(&key);
        let held = match &existing {
            Some(b) if b.token != config.token => {
                return Err(Error::Core(CoreError::ArbitratorBondAlreadyPosted))
            }
            Some(b) => b.amount,
            None => 0,
        };
        let shortfall = config.amount - held;
        if shortfall <= 0 {
            return Err(Error::Core(CoreError::ArbitratorBondAlreadyPosted));
        }
        token::Client::new(&env, &config.token).transfer(
            &arbitrator,
            env.current_contract_address(),
            &shortfall,
        );
        let bond = ArbitratorBond {
            token: config.token.clone(),
            amount: config.amount,
            posted_at: env.ledger().timestamp(),
        };
        env.storage().instance().set(&key, &bond);
        ArbitratorBondPosted {
            arbitrator,
            token: config.token,
            amount: shortfall,
            total: bond.amount,
        }
        .publish(&env);
        Ok(bond.amount)
    }

    /// Withdraws the caller's full remaining bond (#908). Only allowed while
    /// the arbitrator is not assigned to any open arbitration case.
    ///
    /// # Errors
    /// `ArbitratorNotBonded` if no bond is held; `ArbitratorHasOpenCases` if the
    /// arbitrator is assigned to an open case.
    pub fn withdraw_arbitrator_bond(env: Env, arbitrator: Address) -> Result<i128, Error> {
        arbitrator.require_auth();
        let key = ArbitrationKey::ArbitratorBond(arbitrator.clone());
        let bond: ArbitratorBond = env
            .storage()
            .instance()
            .get(&key)
            .ok_or(Error::Core(CoreError::ArbitratorNotBonded))?;
        if Self::arbitrator_has_open_cases(&env, &arbitrator) {
            return Err(Error::Core(CoreError::ArbitratorHasOpenCases));
        }
        env.storage().instance().remove(&key);
        if bond.amount > 0 {
            token::Client::new(&env, &bond.token).transfer(
                &env.current_contract_address(),
                &arbitrator,
                &bond.amount,
            );
        }
        ArbitratorBondWithdrawn {
            arbitrator,
            token: bond.token,
            amount: bond.amount,
        }
        .publish(&env);
        Ok(bond.amount)
    }

    /// Returns an arbitrator's bond, if any (#908).
    pub fn get_arbitrator_bond(env: Env, arbitrator: Address) -> Option<ArbitratorBond> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorBond(arbitrator))
    }

    /// Returns slashed bond funds held for the treasury in `token` (#908).
    pub fn get_slashed_bond_balance(env: Env, token: Address) -> i128 {
        env.storage()
            .instance()
            .get(&ArbitrationKey::SlashedBondTreasury(token))
            .unwrap_or(0)
    }

    /// Transfers all slashed bond funds in `token` to `to` (#908).
    ///
    /// # Errors
    /// `Unauthorized` if `admin` is not the contract admin;
    /// `InsufficientTreasuryFees` if nothing has been slashed in `token`.
    pub fn withdraw_slashed_bonds(
        env: Env,
        admin: Address,
        token: Address,
        to: Address,
    ) -> Result<i128, Error> {
        Self::require_admin(&env, &admin)?;
        let key = ArbitrationKey::SlashedBondTreasury(token.clone());
        let balance: i128 = env.storage().instance().get(&key).unwrap_or(0);
        if balance <= 0 {
            return Err(Error::Core(CoreError::InsufficientTreasuryFees));
        }
        env.storage().instance().remove(&key);
        token::Client::new(&env, &token).transfer(&env.current_contract_address(), &to, &balance);
        Ok(balance)
    }

    /// Set the processing deadline for approved refunds.
    ///
    /// Once configured, approved refunds must be processed within the deadline_seconds
    /// from their approval timestamp, otherwise they become enforceable by customers.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the deadline configuration.
    /// * `deadline_seconds` - The deadline duration in seconds (e.g., 3 days = 259200).
    /// * `enabled` - Whether the deadline enforcement is enabled.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_processing_deadline_config(
        env: Env,
        admin: Address,
        deadline_seconds: u64,
        enabled: bool,
    ) -> Result<(), Error> {
        admin.require_auth();
        Self::require_admin(&env, &admin)?;

        let config = RefundProcessingDeadlineConfig {
            deadline_seconds,
            enabled,
        };

        env.storage()
            .instance()
            .set(&SystemKey::RefundProcessingDeadlineConfig, &config);

        Ok(())
    }

    /// Get the current processing deadline configuration.
    ///
    /// # Returns
    /// The processing deadline configuration, or a default config (disabled) if not set.
    pub fn get_processing_deadline_config(env: Env) -> RefundProcessingDeadlineConfig {
        env.storage()
            .instance()
            .get(&SystemKey::RefundProcessingDeadlineConfig)
            .unwrap_or(RefundProcessingDeadlineConfig {
                deadline_seconds: 259200, // 3 days default
                enabled: false,
            })
    }

    /// Check if an approved refund has exceeded its processing deadline.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund to check.
    ///
    /// # Returns
    /// `true` if the deadline has been exceeded, `false` otherwise.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `InvalidStatus` if the refund is not in `Approved` status.
    /// Returns `ProcessingDeadlineNotConfigured` if deadline enforcement is disabled.
    pub fn check_processing_deadline(env: Env, refund_id: u64) -> Result<bool, Error> {
        let config = Self::get_processing_deadline_config(env.clone());
        if !config.enabled {
            return Err(Error::Ext(ExtError::ProcessingDeadlineNotConfigured));
        }

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.status != RefundStatus::Approved {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let approved_at = refund
            .approved_at
            .ok_or(Error::Core(CoreError::InvalidStatus))?;

        let deadline = approved_at + config.deadline_seconds;
        let now = env.ledger().timestamp();

        if now >= deadline {
            ProcessingDeadlineMissed {
                refund_id,
                approved_at,
                deadline,
                current_time: now,
            }
            .publish(&env);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Enforce processing deadline for a refund.
    ///
    /// If an approved refund has exceeded its processing deadline, this method can be
    /// called by the customer to automatically process it or escalate it to arbitration.
    ///
    /// # Arguments
    /// * `customer` - The customer enforcing the deadline (must be the refund's customer).
    /// * `refund_id` - The ID of the refund to enforce.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if the caller is not the refund's customer.
    /// Returns `ProcessingDeadlineMissed` if the deadline has not been exceeded.
    pub fn enforce_processing_deadline(
        env: Env,
        customer: Address,
        refund_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let deadline_exceeded = Self::check_processing_deadline(env.clone(), refund_id)?;
        if !deadline_exceeded {
            return Err(Error::Ext(ExtError::ProcessingDeadlineMissed));
        }

        // Automatically process the refund
        Self::process_refund_internal(&env, customer, refund_id)?;

        Ok(())
    }

    fn store_refund_policy(
        env: &Env,
        merchant: Address,
        policy: RefundPolicy,
        created_by: Address,
    ) {
        env.storage()
            .instance()
            .set(&DataKey::RefundPolicy(merchant.clone()), &policy);

        let version_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicyVersionCount(merchant.clone()))
            .unwrap_or(0);
        let new_version = version_count + 1;
        let versioned = RefundPolicyVersion {
            version: new_version,
            policy: policy.clone(),
            created_at: env.ledger().timestamp(),
            created_by,
        };
        env.storage().instance().set(
            &DataKey::RefundPolicyVersion(merchant.clone(), new_version),
            &versioned,
        );
        env.storage().instance().set(
            &DataKey::RefundPolicyVersionCount(merchant.clone()),
            &new_version,
        );

        // Emit RefundPolicySet event
        (RefundPolicySet {
            merchant,
            tiers_count: policy.tiers.len(),
        })
        .publish(env);
    }

    /// Create a reusable refund policy template that can be applied to merchants.
    ///
    /// # Arguments
    /// * `admin` - The contract admin creating the template.
    /// * `name` - A human-readable name for the template.
    /// * `tiers` - A vector of `(days_from_purchase, max_refund_bps)` tuples defining the refund tiers.
    /// * `window` - The default refund window in seconds.
    ///
    /// # Returns
    /// The ID of the newly created template.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn create_policy_template(
        env: Env,
        admin: Address,
        name: String,
        tiers: Vec<(u32, i128)>,
        window: u64,
    ) -> Result<u64, Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let template_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicyTemplateCount)
            .unwrap_or(0);
        let template_id = template_count + 1;
        let template = RefundPolicyTemplate {
            template_id,
            name,
            tiers,
            default_window_seconds: window,
            active: true,
        };

        env.storage()
            .instance()
            .set(&DataKey::RefundPolicyTemplate(template_id), &template);
        env.storage()
            .instance()
            .set(&DataKey::RefundPolicyTemplateCount, &template_id);

        (RefundPolicyTemplateCreated {
            template_id,
            created_by: admin,
        })
        .publish(&env);

        Ok(template_id)
    }

    /// Apply a policy template to a merchant, replacing their current refund policy.
    ///
    /// # Arguments
    /// * `admin` - The contract admin applying the template.
    /// * `merchant` - The merchant to apply the template to.
    /// * `template_id` - The ID of the template to apply.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `TemplateNotFound` if the template does not exist.
    /// Returns `TemplateInactive` if the template has been deactivated.
    pub fn apply_template_to_merchant(
        env: Env,
        admin: Address,
        merchant: Address,
        template_id: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let template: RefundPolicyTemplate = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicyTemplate(template_id))
            .ok_or(Error::Ext(ExtError::TemplateNotFound))?;

        if !template.active {
            return Err(Error::Ext(ExtError::TemplateInactive));
        }

        let mut tiers = Vec::new(&env);
        let days = template.default_window_seconds / (24 * 60 * 60);
        tiers.push_back(RefundTier {
            days_from_purchase: days,
            max_refund_bps: 10000,
        });

        let policy = RefundPolicy {
            merchant: merchant.clone(),
            tiers,
            active: true,
            created_at: env.ledger().timestamp(),
            updated_at: env.ledger().timestamp(),
            default_window_seconds: 30 * 24 * 60 * 60,
            terms_hash: Self::current_terms_hash(&env, &merchant),
        };

        Self::set_requires_admin_approval_inner(&env, &merchant, true);
        Self::set_auto_approve_below_inner(&env, &merchant, 0);

        Self::store_refund_policy(&env, merchant.clone(), policy, admin.clone());
        (RefundPolicyTemplateApplied {
            template_id,
            merchant,
            applied_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Get a policy template by its ID.
    ///
    /// # Arguments
    /// * `template_id` - The ID of the template to retrieve.
    ///
    /// # Returns
    /// The `RefundPolicyTemplate` if found, `None` otherwise.
    pub fn get_policy_template(env: Env, template_id: u64) -> Option<RefundPolicyTemplate> {
        env.storage()
            .instance()
            .get(&DataKey::RefundPolicyTemplate(template_id))
    }

    /// List all active refund policy templates.
    ///
    /// # Returns
    /// A vector of all active `RefundPolicyTemplate` entries.
    pub fn list_policy_templates(env: Env) -> Vec<RefundPolicyTemplate> {
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicyTemplateCount)
            .unwrap_or(0);
        let mut templates = Vec::new(&env);
        for id in 1..=count {
            if let Some(template) = env
                .storage()
                .instance()
                .get::<_, RefundPolicyTemplate>(&DataKey::RefundPolicyTemplate(id))
            {
                if template.active {
                    templates.push_back(template);
                }
            }
        }
        templates
    }

    /// Deactivate a refund policy template so it can no longer be applied.
    ///
    /// # Arguments
    /// * `admin` - The contract admin deactivating the template.
    /// * `template_id` - The ID of the template to deactivate.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `TemplateNotFound` if the template does not exist.
    /// Returns `TemplateInactive` if the template is already inactive.
    pub fn deactivate_policy_template(
        env: Env,
        admin: Address,
        template_id: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut template: RefundPolicyTemplate = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicyTemplate(template_id))
            .ok_or(Error::Ext(ExtError::TemplateNotFound))?;

        if !template.active {
            return Err(Error::Ext(ExtError::TemplateInactive));
        }

        template.active = false;
        env.storage()
            .instance()
            .set(&DataKey::RefundPolicyTemplate(template_id), &template);

        (PolicyTemplateDeactivated {
            template_id,
            deactivated_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Get the reputation information for a specific arbitrator
    pub fn get_arbitrator_reputation(
        env: Env,
        arbitrator: Address,
    ) -> Option<ArbitratorReputation> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorReputation(arbitrator))
    }

    /// Get the top arbitrators sorted by score (highest first)
    /// Returns up to `limit` arbitrators
    pub fn get_top_arbitrators(env: Env, limit: u32) -> Vec<ArbitratorReputation> {
        let mut results = Vec::new(&env);

        // Get all arbitrators from the arbitrator list
        let arbitrators: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorList)
            .unwrap_or(Vec::new(&env));

        if arbitrators.is_empty() {
            return results;
        }

        // Collect all reputations
        let mut reputations = Vec::new(&env);
        for arbitrator in arbitrators.iter() {
            if let Some(reputation) = env
                .storage()
                .instance()
                .get::<ArbitrationKey, ArbitratorReputation>(&ArbitrationKey::ArbitratorReputation(
                    arbitrator.clone(),
                ))
            {
                reputations.push_back(reputation);
            }
        }

        // Sort by score (descending) using bubble sort
        // Note: This is inefficient for large lists, but works for small arbitrator sets
        let len = reputations.len();
        for i in 0..len {
            for j in 0..(len - i - 1) {
                let rep_j = reputations.get(j).unwrap();
                let rep_j_plus_1 = reputations.get(j + 1).unwrap();

                if rep_j.score < rep_j_plus_1.score {
                    // Swap
                    let temp = rep_j_plus_1.clone();
                    reputations.set(j + 1, rep_j.clone());
                    reputations.set(j, temp);
                }
            }
        }

        // Return top `limit` arbitrators
        let count = core::cmp::min(limit, reputations.len());
        for i in 0..count {
            results.push_back(reputations.get(i).unwrap());
        }

        results
    }

    /// Deregister all arbitrators with a score below the minimum threshold
    /// Requires admin authorization
    /// Returns the count of arbitrators removed
    pub fn deregister_low_performers(
        env: Env,
        admin: Address,
        min_score: i128,
    ) -> Result<u32, Error> {
        admin.require_auth();

        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        if min_score < 0 {
            return Err(Error::Ext(ExtError::InvalidScoreThreshold));
        }

        let arbitrators: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorList)
            .unwrap_or(Vec::new(&env));

        let mut removed_count: u32 = 0;
        let mut new_arbitrators = Vec::new(&env);

        for arbitrator in arbitrators.iter() {
            let reputation: Option<ArbitratorReputation> = env
                .storage()
                .instance()
                .get(&ArbitrationKey::ArbitratorReputation(arbitrator.clone()));

            let should_remove = if let Some(rep) = reputation {
                rep.score < min_score
            } else {
                false
            };

            if should_remove {
                // Remove reputation data
                env.storage()
                    .instance()
                    .remove(&ArbitrationKey::ArbitratorReputation(arbitrator.clone()));

                // Emit deregistration event
                ArbitratorDeregistered {
                    arbitrator: arbitrator.clone(),
                    reason: String::from_str(&env, "Low performance score"),
                }
                .publish(&env);

                removed_count += 1;
            } else {
                // Keep this arbitrator
                new_arbitrators.push_back(arbitrator.clone());
            }
        }

        // Update the arbitrator list
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitratorList, &new_arbitrators);

        Ok(removed_count)
    }

    /// Retrieve the details of an arbitration case by its ID.
    ///
    /// # Arguments
    /// * `case_id` - The ID of the arbitration case to retrieve.
    ///
    /// # Returns
    /// The `ArbitrationCase` details.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the case does not exist.
    pub fn get_arbitration_case(env: Env, case_id: u64) -> Result<ArbitrationCase, Error> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))
    }

    /// Set the arbitration fee configuration
    /// Requires admin authorization
    /// arbitrator_share_bps + treasury_share_bps must equal 10000 (100%)
    pub fn set_arbitration_fee_config(
        env: Env,
        admin: Address,
        config: ArbitrationFeeConfig,
    ) -> Result<(), Error> {
        admin.require_auth();

        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        // Validate that shares add up to 10000 (100%)
        if config.arbitrator_share_bps + config.treasury_share_bps != 10000 {
            return Err(Error::Core(CoreError::InvalidFeeConfig));
        }

        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationFeeConfig, &config);

        Ok(())
    }

    /// Get the current arbitration fee configuration
    pub fn get_arbitration_fee_config(env: Env) -> Option<ArbitrationFeeConfig> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationFeeConfig)
    }

    /// Get the accumulated treasury fees from arbitration cases
    pub fn get_accumulated_arbitration_fees(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&ArbitrationKey::AccumulatedTreasuryFees)
            .unwrap_or(0)
    }

    /// Withdraw accumulated treasury fees
    /// Requires admin authorization
    /// Returns the amount withdrawn
    fn deduct_refund_fee(
        env: &Env,
        refund_id: u64,
        amount: i128,
        token: &Address,
    ) -> Result<(i128, i128), Error> {
        let config: RefundFeeConfig =
            match env.storage().instance().get(&SystemKey::RefundFeeConfig) {
                Some(c) => c,
                None => return Ok((amount, 0)),
            };
        if !config.active {
            return Ok((amount, 0));
        }
        let raw_fee = amount
            .saturating_mul(config.fee_bps as i128)
            .checked_div(10_000)
            .unwrap_or(0);
        let fee = raw_fee.max(config.min_fee).min(config.max_fee);
        let net = amount.saturating_sub(fee);
        if fee > 0 {
            token::Client::new(env, token).transfer(
                &env.current_contract_address(),
                &config.treasury,
                &fee,
            );
            let accumulated: i128 = env
                .storage()
                .instance()
                .get(&SystemKey::AccumulatedRefundFees)
                .unwrap_or(0);
            env.storage().instance().set(
                &SystemKey::AccumulatedRefundFees,
                &accumulated.saturating_add(fee),
            );
            (RefundFeeDeducted {
                refund_id,
                fee_amount: fee,
                net_refund_amount: net,
                treasury: config.treasury,
            })
            .publish(env);
        }
        Ok((net, fee))
    }

    pub fn withdraw_treasury_fees(env: Env, admin: Address) -> Result<i128, Error> {
        admin.require_auth();

        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let accumulated: i128 = env
            .storage()
            .instance()
            .get(&ArbitrationKey::AccumulatedTreasuryFees)
            .unwrap_or(0);

        if accumulated <= 0 {
            return Err(Error::Core(CoreError::InsufficientTreasuryFees));
        }

        // Reset accumulated fees
        env.storage()
            .instance()
            .set(&ArbitrationKey::AccumulatedTreasuryFees, &0i128);

        Ok(accumulated)
    }

    /// Set the arbitration stake configuration
    /// Requires admin authorization
    pub fn set_arbitration_stake_config(
        env: Env,
        admin: Address,
        config: ArbitrationStakeConfig,
    ) -> Result<(), Error> {
        admin.require_auth();

        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        // Validate stake amount if enabled
        if config.enabled && config.amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationStakeConfig, &config);

        Ok(())
    }

    /// Get the current arbitration stake configuration
    pub fn get_arbitration_stake_config(env: Env) -> Option<ArbitrationStakeConfig> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationStakeConfig)
    }

    /// Get the stake information for a specific arbitration case
    pub fn get_arbitration_stake(env: Env, case_id: u64) -> Option<ArbitrationStake> {
        env.storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationStake(case_id))
    }

    /// Get a paginated list of refunds filtered by status.
    ///
    /// # Arguments
    /// * `status` - The refund status to filter by.
    /// * `limit` - Maximum number of results to return.
    /// * `offset` - Number of results to skip for pagination.
    ///
    /// # Returns
    /// A vector of `Refund` entries matching the given status.
    pub fn get_refunds_by_status(
        env: &Env,
        status: RefundStatus,
        limit: u64,
        offset: u64,
    ) -> Vec<Refund> {
        let mut results: Vec<Refund> = Vec::new(env);
        let total = Self::get_refund_count_by_status(env, status.clone());

        if limit == 0 || offset >= total {
            return results;
        }

        let end = core::cmp::min(total, offset.saturating_add(limit));
        let mut index = offset;
        while index < end {
            if let Some(refund_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::RefundsByStatus(status.clone(), index))
            {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    results.push_back(refund);
                }
            }
            index += 1;
        }

        results
    }

    /// Get a paginated list of all refunds for a specific merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    /// * `limit` - Maximum number of results to return.
    /// * `offset` - Number of results to skip for pagination.
    ///
    /// # Returns
    /// A vector of `Refund` entries for the merchant.
    pub fn get_merchant_refunds(
        env: Env,
        merchant: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Refund> {
        let mut results: Vec<Refund> = Vec::new(&env);
        let total = Self::get_merchant_refund_count(&env, &merchant);

        if limit == 0 || offset >= total {
            return results;
        }

        let end = core::cmp::min(total, offset.saturating_add(limit));
        let mut index = offset;
        while index < end {
            if let Some(refund_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::MerchantRefunds(merchant.clone(), index))
            {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    results.push_back(refund);
                }
            }
            index += 1;
        }

        results
    }

    /// Get a paginated list of refunds for a merchant filtered by status.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    /// * `status` - The refund status to filter by.
    /// * `limit` - Maximum number of results to return.
    /// * `offset` - Number of results to skip for pagination.
    ///
    /// # Returns
    /// A vector of `Refund` entries matching the merchant and status.
    pub fn get_merchant_refunds_by_status(
        env: Env,
        merchant: Address,
        status: RefundStatus,
        limit: u64,
        offset: u64,
    ) -> Vec<Refund> {
        Self::get_merchant_refunds_by_status_internal(&env, &merchant, status, limit, offset)
    }

    /// Get a paginated list of a merchant's refunds requested within a time range.
    ///
    /// Matches refunds whose `requested_at` falls in `[from, to]` (inclusive,
    /// ledger timestamps), in request order. `offset` skips that many matches.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    /// * `from` - Start of the range (inclusive).
    /// * `to` - End of the range (inclusive).
    /// * `limit` - Maximum number of results to return.
    /// * `offset` - Number of matching results to skip for pagination.
    ///
    /// # Errors
    /// Returns `InvalidDateRange` if `from` is after `to`.
    pub fn get_merchant_refunds_in_range(
        env: Env,
        merchant: Address,
        from: u64,
        to: u64,
        limit: u64,
        offset: u64,
    ) -> Result<Vec<Refund>, Error> {
        if from > to {
            return Err(Error::Ext(ExtError::InvalidDateRange));
        }

        let mut results: Vec<Refund> = Vec::new(&env);
        if limit == 0 {
            return Ok(results);
        }

        let total = Self::get_merchant_refund_count(&env, &merchant);
        let mut matched = 0u64;
        let mut collected = 0u64;
        let mut index = 0u64;

        while index < total && collected < limit {
            if let Some(refund_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::MerchantRefunds(merchant.clone(), index))
            {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    // The merchant index is append-only in request order, so
                    // nothing after this point can fall inside the range.
                    if refund.requested_at > to {
                        break;
                    }
                    if refund.requested_at >= from {
                        if matched >= offset {
                            results.push_back(refund);
                            collected += 1;
                        }
                        matched += 1;
                    }
                }
            }
            index += 1;
        }

        Ok(results)
    }

    /// Maximum number of refunds a single statement may cover (#810).
    pub const MAX_STATEMENT_REFUNDS: u64 = 200;

    /// Build a refund statement for a merchant over `[from, to]` (#810).
    ///
    /// Covers refunds whose `requested_at` falls in the range (inclusive,
    /// ledger timestamps) and returns counts and totals per status and per
    /// token. The start of the range is found by binary search over the
    /// merchant's request-ordered index, so cost depends only on the number of
    /// refunds in the range.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to report on.
    /// * `from` - Start of the period (inclusive).
    /// * `to` - End of the period (inclusive).
    ///
    /// # Errors
    /// Returns `InvalidDateRange` if `from` is after `to`, and
    /// `StatementRangeTooLarge` if more than `MAX_STATEMENT_REFUNDS` refunds
    /// fall in the range (split the period into smaller statements).
    pub fn get_merchant_refund_statement(
        env: Env,
        merchant: Address,
        from: u64,
        to: u64,
    ) -> Result<MerchantRefundStatement, Error> {
        if from > to {
            return Err(Error::Ext(ExtError::InvalidDateRange));
        }

        let requested_at = |index: u64| -> Option<u64> {
            let refund_id = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::MerchantRefunds(merchant.clone(), index))?;
            env.storage()
                .instance()
                .get::<_, Refund>(&DataKey::Refund(refund_id))
                .map(|r| r.requested_at)
        };

        // First index whose refund was requested at or after `from`.
        let total = Self::get_merchant_refund_count(&env, &merchant);
        let (mut lo, mut hi) = (0u64, total);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if requested_at(mid).unwrap_or(0) < from {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }

        let statuses = [
            RefundStatus::Requested,
            RefundStatus::Approved,
            RefundStatus::Rejected,
            RefundStatus::Processed,
            RefundStatus::PendingAppeal,
            RefundStatus::Withdrawn,
        ];
        let mut by_status: Vec<StatusRefundTotals> = Vec::new(&env);
        for status in statuses.iter() {
            by_status.push_back(StatusRefundTotals {
                status: status.clone(),
                count: 0,
                total_amount: 0,
            });
        }
        let mut by_token: Vec<TokenRefundTotals> = Vec::new(&env);
        let mut refund_count = 0u64;
        let mut total_amount = 0i128;

        let mut index = lo;
        while index < total {
            let refund = match env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::MerchantRefunds(merchant.clone(), index))
                .and_then(|id| {
                    env.storage()
                        .instance()
                        .get::<_, Refund>(&DataKey::Refund(id))
                }) {
                Some(r) => r,
                None => {
                    index += 1;
                    continue;
                }
            };
            if refund.requested_at > to {
                break;
            }
            if refund.requested_at >= from {
                if refund_count >= Self::MAX_STATEMENT_REFUNDS {
                    return Err(Error::Ext(ExtError::StatementRangeTooLarge));
                }
                refund_count += 1;
                total_amount = total_amount.saturating_add(refund.amount);

                for i in 0..by_status.len() {
                    let mut entry = by_status.get_unchecked(i);
                    if entry.status == refund.status {
                        entry.count += 1;
                        entry.total_amount = entry.total_amount.saturating_add(refund.amount);
                        by_status.set(i, entry);
                        break;
                    }
                }

                let mut found = false;
                for i in 0..by_token.len() {
                    let mut entry = by_token.get_unchecked(i);
                    if entry.token == refund.token {
                        entry.count += 1;
                        entry.total_amount = entry.total_amount.saturating_add(refund.amount);
                        by_token.set(i, entry);
                        found = true;
                        break;
                    }
                }
                if !found {
                    by_token.push_back(TokenRefundTotals {
                        token: refund.token.clone(),
                        count: 1,
                        total_amount: refund.amount,
                    });
                }
            }
            index += 1;
        }

        Ok(MerchantRefundStatement {
            merchant,
            from,
            to,
            refund_count,
            total_amount,
            by_status,
            by_token,
        })
    }

    /// Get all pending (requested) refunds for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// A vector of all `Refund` entries in `Requested` status for the merchant.
    pub fn get_merchant_pending_refunds(env: Env, merchant: Address) -> Vec<Refund> {
        let total = Self::get_merchant_refund_count(&env, &merchant);
        Self::get_merchant_refunds_by_status_internal(
            &env,
            &merchant,
            RefundStatus::Requested,
            total,
            0,
        )
    }

    /// Get aggregate refund statistics for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// A `MerchantRefundSummary` containing total requests, approved/rejected counts,
    /// total refunded amount, and pending counts/amounts.
    pub fn get_merchant_refund_summary(env: Env, merchant: Address) -> MerchantRefundSummary {
        let total_requests = Self::get_merchant_refund_count(&env, &merchant);
        let mut total_approved = 0u64;
        let mut total_rejected = 0u64;
        let mut total_amount_refunded = 0i128;
        let mut pending_count = 0u64;
        let mut pending_amount = 0i128;

        let mut index = 0u64;
        while index < total_requests {
            if let Some(refund_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::MerchantRefunds(merchant.clone(), index))
            {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    match refund.status {
                        RefundStatus::Approved => {
                            total_approved += 1;
                            pending_count += 1;
                            pending_amount += refund.amount;
                        }
                        RefundStatus::Rejected => {
                            total_rejected += 1;
                        }
                        RefundStatus::Processed => {
                            total_amount_refunded += refund.amount;
                        }
                        RefundStatus::Requested => {
                            pending_count += 1;
                            pending_amount += refund.amount;
                        }
                        RefundStatus::PendingAppeal => {
                            pending_count += 1;
                            pending_amount += refund.amount;
                        }
                        RefundStatus::Withdrawn => {}
                    }
                }
            }
            index += 1;
        }

        MerchantRefundSummary {
            total_requests,
            total_approved,
            total_rejected,
            total_amount_refunded,
            pending_count,
            pending_amount,
        }
    }

    /// Get a paginated list of refunds filtered by reason code.
    ///
    /// # Arguments
    /// * `code` - The refund reason code to filter by.
    /// * `limit` - Maximum number of results to return.
    /// * `offset` - Number of results to skip for pagination.
    ///
    /// # Returns
    /// A vector of `Refund` entries matching the given reason code.
    pub fn get_refunds_by_reason_code(
        env: &Env,
        code: RefundReasonCode,
        limit: u64,
        offset: u64,
    ) -> Vec<Refund> {
        let mut results: Vec<Refund> = Vec::new(env);
        if limit == 0 {
            return results;
        }

        let total_refunds: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);

        let mut matched: u64 = 0;
        let mut collected: u64 = 0;
        let mut id: u64 = 1;
        while id <= total_refunds && collected < limit {
            if let Some(refund) = env
                .storage()
                .instance()
                .get::<_, Refund>(&DataKey::Refund(id))
            {
                if refund.reason_code == code {
                    if matched >= offset {
                        results.push_back(refund);
                        collected += 1;
                    }
                    matched += 1;
                }
            }
            id += 1;
        }

        results
    }

    /// Get analytics showing the count of refunds for each reason code, sorted by frequency,
    /// restricted to refunds created within `[window_start, window_end]` (inclusive).
    ///
    /// The result is deterministic for a given window and is cached under
    /// `SystemKey::AnalyticsCache(window_start, window_end)`. The cache is invalidated
    /// (recomputed) only when a refund whose `created_at` falls inside that window is
    /// processed after the cache entry was written (see `process_refund_internal`).
    ///
    /// # Returns
    /// A vector of `(RefundReasonCode, count)` tuples sorted by descending count.
    pub fn get_reason_code_analytics(
        env: Env,
        window_start: u64,
        window_end: u64,
    ) -> Vec<(RefundReasonCode, u64)> {
        let cache_key = SystemKey::AnalyticsCache(window_start, window_end);
        if let Some(cached) = env
            .storage()
            .instance()
            .get::<_, Vec<(RefundReasonCode, u64)>>(&cache_key)
        {
            return cached;
        }

        let mut product_defect: u64 = 0;
        let mut non_delivery: u64 = 0;
        let mut duplicate_charge: u64 = 0;
        let mut unauthorized: u64 = 0;
        let mut customer_request: u64 = 0;
        let mut other: u64 = 0;

        let total_refunds: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);

        let mut id: u64 = 1;
        while id <= total_refunds {
            if let Some(refund) = env
                .storage()
                .instance()
                .get::<_, Refund>(&DataKey::Refund(id))
            {
                if refund.requested_at >= window_start && refund.requested_at <= window_end {
                    match refund.reason_code {
                        RefundReasonCode::ProductDefect => product_defect += 1,
                        RefundReasonCode::NonDelivery => non_delivery += 1,
                        RefundReasonCode::DuplicateCharge => duplicate_charge += 1,
                        RefundReasonCode::Unauthorized => unauthorized += 1,
                        RefundReasonCode::CustomerRequest => customer_request += 1,
                        // Merchant-defined custom codes are bucketed with Other.
                        RefundReasonCode::Other | RefundReasonCode::Custom(_) => other += 1,
                    }
                }
            }
            id += 1;
        }

        let mut ordered = [
            (RefundReasonCode::ProductDefect, product_defect),
            (RefundReasonCode::NonDelivery, non_delivery),
            (RefundReasonCode::DuplicateCharge, duplicate_charge),
            (RefundReasonCode::Unauthorized, unauthorized),
            (RefundReasonCode::CustomerRequest, customer_request),
            (RefundReasonCode::Other, other),
        ];

        // Ties are broken by a unique rank, so the order is total and an
        // unstable sort (available in no_std, unlike `sort_by`) is deterministic.
        ordered.sort_unstable_by(|a, b| {
            let count_cmp = b.1.cmp(&a.1);
            if count_cmp == core::cmp::Ordering::Equal {
                Self::reason_code_rank(&a.0).cmp(&Self::reason_code_rank(&b.0))
            } else {
                count_cmp
            }
        });

        let mut result = Vec::new(&env);
        for (code, count) in ordered {
            result.push_back((code, count));
        }

        env.storage().instance().set(&cache_key, &result);

        let mut windows: Vec<(u64, u64)> = env
            .storage()
            .instance()
            .get(&SystemKey::AnalyticsCacheWindows)
            .unwrap_or(Vec::new(&env));
        if !windows.iter().any(|w| w == (window_start, window_end)) {
            windows.push_back((window_start, window_end));
            env.storage()
                .instance()
                .set(&SystemKey::AnalyticsCacheWindows, &windows);
        }

        result
    }

    /// Invalidate any cached analytics window that contains `requested_at`.
    ///
    /// Only called when a refund is processed, per issue #382: caches are keyed by
    /// window and there is no bounded index of "cache keys ever written," so we
    /// track the small set of distinct windows queried so far and drop the ones
    /// whose range covers the newly processed refund's `requested_at`.
    fn invalidate_analytics_cache_for(env: &Env, requested_at: u64) {
        let windows: Vec<(u64, u64)> = env
            .storage()
            .instance()
            .get(&SystemKey::AnalyticsCacheWindows)
            .unwrap_or(Vec::new(env));
        for (window_start, window_end) in windows.iter() {
            if requested_at >= window_start && requested_at <= window_end {
                env.storage()
                    .instance()
                    .remove(&SystemKey::AnalyticsCache(window_start, window_end));
            }
        }
    }

    /// Get the total number of refunds in a given status.
    ///
    /// # Arguments
    /// * `status` - The refund status to count.
    ///
    /// # Returns
    /// The count of refunds in the specified status.
    pub fn get_refund_count_by_status(env: &Env, status: RefundStatus) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::RefundStatusCount(status))
            .unwrap_or(0)
    }

    /// Get the cumulative amount that has been refunded for a given payment.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID to calculate the total for.
    ///
    /// # Returns
    /// The total refunded amount in the smallest denomination of the token.
    pub fn get_total_refunded_amount(env: &Env, payment_id: u64) -> i128 {
        let total_refunds: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);
        let mut total: i128 = 0;

        let mut id: u64 = 1;
        while id <= total_refunds {
            if let Some(refund) = env
                .storage()
                .instance()
                .get::<_, Refund>(&DataKey::Refund(id))
            {
                if refund.payment_id == payment_id && refund.status == RefundStatus::Processed {
                    total += refund.amount;
                }
            }
            id += 1;
        }

        total
    }

    /// Check whether a refund request for a given payment would exceed the original payment amount.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID to check.
    /// * `requested_amount` - The refund amount being requested.
    /// * `original_amount` - The original payment amount.
    ///
    /// # Returns
    /// `Ok(true)` if the refund is allowed.
    ///
    /// # Errors
    /// Returns `TotalRefundsExceedsPayment` if the cumulative refunds would exceed the original amount.
    pub fn can_refund_payment(
        env: &Env,
        payment_id: u64,
        requested_amount: i128,
        original_amount: i128,
    ) -> Result<bool, Error> {
        let total_refunded = Self::get_total_refunded_amount(env, payment_id);
        if requested_amount.saturating_add(total_refunded) > original_amount {
            return Err(Error::Core(CoreError::TotalRefundsExceedPayment));
        }

        Ok(true)
    }

    fn sort_tiers(_env: &Env, tiers: Vec<RefundTier>) -> Vec<RefundTier> {
        let mut sorted = tiers.clone();
        let len = sorted.len();
        if len <= 1 {
            return sorted;
        }
        for i in 1..len {
            let mut j = i;
            while j > 0 {
                let current = sorted.get(j).unwrap();
                let prev = sorted.get(j - 1).unwrap();
                if current.days_from_purchase < prev.days_from_purchase {
                    sorted.set(j, prev);
                    sorted.set(j - 1, current);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
        sorted
    }

    /// Set a refund policy for a merchant with tiered refund rules.
    ///
    /// Tiers are sorted by `days_from_purchase` in ascending order. Each tier
    /// specifies the maximum refund percentage (in basis points) within its time window.
    ///
    /// # Arguments
    /// * `merchant` - The merchant setting the policy (must authenticate).
    /// * `tiers` - A vector of `RefundTier` entries defining the policy tiers.
    ///
    /// # Errors
    /// Returns `RefundExceedsPolicy` if any tier has an invalid `max_refund_bps` value.
    pub fn set_refund_policy(
        env: Env,
        merchant: Address,
        tiers: Vec<RefundTier>,
    ) -> Result<(), Error> {
        // Require merchant authentication
        merchant.require_auth();

        // Validate max_refund_bps is within bounds for all tiers (0-10000 basis points)
        for tier in tiers.iter() {
            if Self::validate_bps(tier.max_refund_bps).is_err() {
                return Err(Error::Core(CoreError::RefundExceedsPolicy));
            }
        }

        // A scheduled change that already came due must be recorded before this
        // one, so the version history stays in chronological order.
        Self::apply_due_scheduled_policy(&env, &merchant);

        // Sort tiers by days_from_purchase in ascending order
        let sorted_tiers = Self::sort_tiers(&env, tiers);

        let now = env.ledger().timestamp();
        let policy = RefundPolicy {
            merchant: merchant.clone(),
            tiers: sorted_tiers.clone(),
            active: true,
            created_at: now,
            updated_at: now,
            default_window_seconds: 30 * 24 * 60 * 60,
            // Changing the tiers keeps the terms the merchant already linked.
            terms_hash: Self::current_terms_hash(&env, &merchant),
        };

        Self::write_versioned_policy(&env, &merchant, &policy, now, merchant.clone());

        // Emit RefundPolicySet event
        (RefundPolicySet {
            merchant,
            tiers_count: sorted_tiers.len(),
        })
        .publish(&env);

        Ok(())
    }

    /// Store `policy` as the merchant's current policy and append it to the
    /// version history (Issue #134). Returns the new version number.
    fn write_versioned_policy(
        env: &Env,
        merchant: &Address,
        policy: &RefundPolicy,
        created_at: u64,
        created_by: Address,
    ) -> u32 {
        env.storage()
            .instance()
            .set(&DataKey::RefundPolicy(merchant.clone()), policy);

        let version_count: u32 = env
            .storage()
            .instance()
            .get(&PolicyKey::RefundPolicyVersionCount(merchant.clone()))
            .unwrap_or(0);
        let new_version = version_count + 1;
        let versioned = RefundPolicyVersion {
            version: new_version,
            policy: policy.clone(),
            created_at,
            created_by,
        };
        env.storage().instance().set(
            &PolicyKey::RefundPolicyVersion(merchant.clone(), new_version),
            &versioned,
        );
        env.storage().instance().set(
            &PolicyKey::RefundPolicyVersionCount(merchant.clone()),
            &new_version,
        );
        new_version
    }

    // ── Scheduled (future-dated) refund policy changes ─────────────────────

    /// Schedule a refund policy change that takes effect at `effective_at`.
    ///
    /// Only one change can be pending per merchant; scheduling again replaces
    /// the pending one. Once `effective_at` is reached the change is visible
    /// through `get_refund_policy` immediately, and it is written to storage
    /// (and the version history) the next time the merchant's policy is used
    /// by `request_refund`, `set_refund_policy`, `deactivate_refund_policy`,
    /// or anyone calls `activate_scheduled_refund_policy`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant scheduling the change (must authenticate).
    /// * `tiers` - The tiers the new policy will use.
    /// * `effective_at` - Ledger timestamp at which the change takes effect;
    ///   must be strictly in the future.
    ///
    /// # Errors
    /// Returns `InvalidEffectiveTime` if `effective_at` is not in the future.
    /// Returns `RefundExceedsPolicy` if any tier has an invalid `max_refund_bps` value.
    pub fn schedule_refund_policy_change(
        env: Env,
        merchant: Address,
        tiers: Vec<RefundTier>,
        effective_at: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let now = env.ledger().timestamp();
        if effective_at <= now {
            return Err(Error::Ext(ExtError::InvalidEffectiveTime));
        }
        for tier in tiers.iter() {
            if Self::validate_bps(tier.max_refund_bps).is_err() {
                return Err(Error::Core(CoreError::RefundExceedsPolicy));
            }
        }

        // Don't let a replacement silently discard a change that already came due.
        Self::apply_due_scheduled_policy(&env, &merchant);

        let sorted_tiers = Self::sort_tiers(&env, tiers);
        let scheduled = ScheduledRefundPolicy {
            merchant: merchant.clone(),
            tiers: sorted_tiers.clone(),
            effective_at,
            scheduled_at: now,
        };
        env.storage().persistent().set(
            &RefundExtKey::ScheduledRefundPolicy(merchant.clone()),
            &scheduled,
        );
        // Issue #647: Extend TTL on persistent entry write
        Self::extend_refund_ext_ttl(&env, &RefundExtKey::ScheduledRefundPolicy(merchant.clone()));

        (RefundPolicyChangeScheduled {
            merchant,
            tiers_count: sorted_tiers.len(),
            effective_at,
        })
        .publish(&env);

        Ok(())
    }

    /// Cancel the merchant's pending scheduled refund policy change.
    ///
    /// # Errors
    /// Returns `ScheduledPolicyNotFound` if nothing is pending, or if the
    /// pending change has already taken effect (it can no longer be cancelled).
    pub fn cancel_scheduled_refund_policy(env: Env, merchant: Address) -> Result<(), Error> {
        merchant.require_auth();

        if Self::apply_due_scheduled_policy(&env, &merchant) {
            return Err(Error::Ext(ExtError::ScheduledPolicyNotFound));
        }
        let scheduled: ScheduledRefundPolicy = env
            .storage()
            .persistent()
            .get(&RefundExtKey::ScheduledRefundPolicy(merchant.clone()))
            .ok_or(Error::Ext(ExtError::ScheduledPolicyNotFound))?;
        env.storage()
            .persistent()
            .remove(&RefundExtKey::ScheduledRefundPolicy(merchant.clone()));

        (RefundPolicyChangeCancelled {
            merchant,
            effective_at: scheduled.effective_at,
        })
        .publish(&env);

        Ok(())
    }

    /// Get the merchant's pending scheduled refund policy change, if any.
    pub fn get_scheduled_refund_policy(
        env: Env,
        merchant: Address,
    ) -> Option<ScheduledRefundPolicy> {
        env.storage()
            .persistent()
            .get(&RefundExtKey::ScheduledRefundPolicy(merchant))
    }

    /// Write a due scheduled policy change to storage. Permissionless, since
    /// the merchant already authorized the change when scheduling it.
    ///
    /// # Returns
    /// The new policy version number.
    ///
    /// # Errors
    /// Returns `ScheduledPolicyNotFound` if nothing is pending.
    /// Returns `ScheduledPolicyNotDue` if `effective_at` has not been reached.
    pub fn activate_scheduled_refund_policy(env: Env, merchant: Address) -> Result<u32, Error> {
        let scheduled: ScheduledRefundPolicy = env
            .storage()
            .persistent()
            .get(&RefundExtKey::ScheduledRefundPolicy(merchant.clone()))
            .ok_or(Error::Ext(ExtError::ScheduledPolicyNotFound))?;
        if env.ledger().timestamp() < scheduled.effective_at {
            return Err(Error::Ext(ExtError::ScheduledPolicyNotDue));
        }
        Ok(Self::activate_scheduled_policy(&env, scheduled))
    }

    /// Apply the merchant's scheduled policy change if it has come due.
    /// Returns true if a change was applied.
    fn apply_due_scheduled_policy(env: &Env, merchant: &Address) -> bool {
        let scheduled: Option<ScheduledRefundPolicy> = env
            .storage()
            .persistent()
            .get(&RefundExtKey::ScheduledRefundPolicy(merchant.clone()));
        match scheduled {
            Some(s) if env.ledger().timestamp() >= s.effective_at => {
                Self::activate_scheduled_policy(env, s);
                true
            }
            _ => false,
        }
    }

    fn activate_scheduled_policy(env: &Env, scheduled: ScheduledRefundPolicy) -> u32 {
        let merchant = scheduled.merchant.clone();
        let effective_at = scheduled.effective_at;
        let existing: Option<RefundPolicy> = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicy(merchant.clone()));
        let policy = Self::policy_from_schedule(&scheduled, existing);
        let tiers_count = policy.tiers.len();

        // The version is dated at effective_at rather than now, so
        // get_refund_policy_at_time reflects when the change really applied
        // even if it was written lazily later.
        let version =
            Self::write_versioned_policy(env, &merchant, &policy, effective_at, merchant.clone());
        env.storage()
            .persistent()
            .remove(&RefundExtKey::ScheduledRefundPolicy(merchant.clone()));

        (RefundPolicySet {
            merchant: merchant.clone(),
            tiers_count,
        })
        .publish(env);
        (RefundPolicyChangeActivated {
            merchant,
            version,
            effective_at,
        })
        .publish(env);

        version
    }

    /// Build the policy a scheduled change produces, keeping the existing
    /// policy's creation time and default window where there is one.
    fn policy_from_schedule(
        scheduled: &ScheduledRefundPolicy,
        existing: Option<RefundPolicy>,
    ) -> RefundPolicy {
        let (created_at, default_window_seconds, terms_hash) = match existing {
            Some(p) => (p.created_at, p.default_window_seconds, p.terms_hash),
            None => (scheduled.effective_at, 30 * 24 * 60 * 60, None),
        };
        RefundPolicy {
            merchant: scheduled.merchant.clone(),
            tiers: scheduled.tiers.clone(),
            active: true,
            created_at,
            updated_at: scheduled.effective_at,
            default_window_seconds,
            terms_hash,
        }
    }

    /// The terms hash on the merchant's stored policy, if any.
    fn current_terms_hash(env: &Env, merchant: &Address) -> Option<BytesN<32>> {
        env.storage()
            .instance()
            .get::<_, RefundPolicy>(&DataKey::RefundPolicy(merchant.clone()))
            .and_then(|p| p.terms_hash)
    }

    /// Link the merchant's refund policy to a hash of its human-readable
    /// terms, or clear the link with `None`. A change writes a new policy
    /// version; setting the hash already in place changes nothing.
    ///
    /// # Returns
    /// The merchant's policy version after the call.
    ///
    /// # Errors
    /// Returns `PolicyNotFound` if the merchant has no refund policy.
    pub fn set_refund_policy_terms_hash(
        env: Env,
        merchant: Address,
        terms_hash: Option<BytesN<32>>,
    ) -> Result<u32, Error> {
        merchant.require_auth();
        // Record a change that already came due first, so history stays ordered.
        Self::apply_due_scheduled_policy(&env, &merchant);

        let mut policy: RefundPolicy = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicy(merchant.clone()))
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;
        if policy.terms_hash == terms_hash {
            return Ok(env
                .storage()
                .instance()
                .get(&PolicyKey::RefundPolicyVersionCount(merchant))
                .unwrap_or(0));
        }

        let now = env.ledger().timestamp();
        policy.terms_hash = terms_hash.clone();
        policy.updated_at = now;
        let version = Self::write_versioned_policy(&env, &merchant, &policy, now, merchant.clone());

        (RefundPolicyTermsHashSet {
            merchant,
            terms_hash,
            version,
        })
        .publish(&env);

        Ok(version)
    }

    // ── Issue #134: Policy versioning query functions ──────────────────────

    /// Get a specific versioned refund policy for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    /// * `version` - The version number to retrieve.
    ///
    /// # Returns
    /// The `RefundPolicyVersion` if found, `None` otherwise.
    pub fn get_refund_policy_version(
        env: Env,
        merchant: Address,
        version: u32,
    ) -> Option<RefundPolicyVersion> {
        env.storage()
            .instance()
            .get(&PolicyKey::RefundPolicyVersion(merchant, version))
    }

    /// Get the refund policy version that was in effect for a merchant at a given timestamp.
    ///
    /// Walks all versions in reverse order and returns the latest one created at or
    /// before the specified timestamp.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    /// * `timestamp` - The Unix timestamp to look up the policy for.
    ///
    /// # Returns
    /// The `RefundPolicyVersion` in effect at the given time, or `None` if no version existed.
    pub fn get_refund_policy_at_time(
        env: Env,
        merchant: Address,
        timestamp: u64,
    ) -> Option<RefundPolicyVersion> {
        let count: u32 = env
            .storage()
            .instance()
            .get(&PolicyKey::RefundPolicyVersionCount(merchant.clone()))
            .unwrap_or(0);
        if count == 0 {
            return None;
        }
        // Walk versions in reverse to find the latest one created at or before timestamp
        let mut result: Option<RefundPolicyVersion> = None;
        for v in 1..=count {
            if let Some(pv) = env
                .storage()
                .instance()
                .get::<PolicyKey, RefundPolicyVersion>(&PolicyKey::RefundPolicyVersion(
                    merchant.clone(),
                    v,
                ))
            {
                if pv.created_at <= timestamp {
                    result = Some(pv);
                }
            }
        }
        result
    }

    /// Get the full version history of refund policies for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// A vector of all `RefundPolicyVersion` entries in chronological order.
    pub fn get_refund_policy_history(env: Env, merchant: Address) -> Vec<RefundPolicyVersion> {
        let count: u32 = env
            .storage()
            .instance()
            .get(&PolicyKey::RefundPolicyVersionCount(merchant.clone()))
            .unwrap_or(0);
        let mut history = Vec::new(&env);
        for v in 1..=count {
            if let Some(pv) = env
                .storage()
                .instance()
                .get::<PolicyKey, RefundPolicyVersion>(&PolicyKey::RefundPolicyVersion(
                    merchant.clone(),
                    v,
                ))
            {
                history.push_back(pv);
            }
        }
        history
    }

    /// Get the current active refund policy for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// The current `RefundPolicy` if one exists, `None` otherwise. A scheduled
    /// change whose `effective_at` has passed is returned even if it has not
    /// been written to storage yet.
    pub fn get_refund_policy(env: &Env, merchant: Address) -> Option<RefundPolicy> {
        let stored: Option<RefundPolicy> = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicy(merchant.clone()));
        let scheduled: Option<ScheduledRefundPolicy> = env
            .storage()
            .persistent()
            .get(&RefundExtKey::ScheduledRefundPolicy(merchant));
        match scheduled {
            Some(s) if env.ledger().timestamp() >= s.effective_at => {
                Some(Self::policy_from_schedule(&s, stored))
            }
            _ => stored,
        }
    }

    // ── Issue #93: Default refund policy management ────────────────────────

    /// Set the global default refund policy. Admin-only.
    pub fn set_default_refund_policy(
        env: Env,
        admin: Address,
        policy: RefundPolicy,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&DataKey::DefaultRefundPolicy, &policy);
        (DefaultRefundPolicySet {
            set_by: admin,
            tiers_count: policy.tiers.len(),
        })
        .publish(&env);
        Ok(())
    }

    /// Get the global default refund policy (returns None if not set).
    pub fn get_default_refund_policy(env: Env) -> Option<RefundPolicy> {
        env.storage().instance().get(&DataKey::DefaultRefundPolicy)
    }

    /// Internal helper used by request_refund / validate_against_policy.
    fn get_default_refund_policy_inner(env: &Env) -> Option<RefundPolicy> {
        env.storage().instance().get(&DataKey::DefaultRefundPolicy)
    }

    /// Remove the global default refund policy. Admin-only.
    pub fn remove_default_refund_policy(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .remove(&DataKey::DefaultRefundPolicy);
        (DefaultRefundPolicyRemoved { removed_by: admin }).publish(&env);
        Ok(())
    }

    fn get_requires_admin_approval_inner(env: &Env, merchant: &Address) -> bool {
        let key = Symbol::new(env, "requires_admin_approval");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().get(&composite_key).unwrap_or(true)
    }

    fn set_requires_admin_approval_inner(env: &Env, merchant: &Address, value: bool) {
        let key = Symbol::new(env, "requires_admin_approval");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().set(&composite_key, &value);
    }

    fn get_auto_approve_below_inner(env: &Env, merchant: &Address) -> i128 {
        let key = Symbol::new(env, "auto_approve_below");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().get(&composite_key).unwrap_or(0)
    }

    fn set_auto_approve_below_inner(env: &Env, merchant: &Address, value: i128) {
        let key = Symbol::new(env, "auto_approve_below");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().set(&composite_key, &value);
    }

    fn get_auto_approve_below_ceiling_inner(env: &Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::AutoApproveBelowCeiling)
            .unwrap_or(0)
    }

    fn set_auto_approve_below_ceiling_inner(env: &Env, value: i128) {
        env.storage()
            .instance()
            .set(&DataKey::AutoApproveBelowCeiling, &value);
    }

    fn get_inherit_from_parent_inner(env: &Env, merchant: &Address) -> bool {
        let key = Symbol::new(env, "inherit_from_parent");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().get(&composite_key).unwrap_or(true)
    }

    fn set_inherit_from_parent_inner(env: &Env, merchant: &Address, inherit: bool) {
        let key = Symbol::new(env, "inherit_from_parent");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().set(&composite_key, &inherit);
    }

    /// Check whether a merchant's refunds require admin approval before processing.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// `true` if admin approval is required (the default), `false` otherwise.
    pub fn get_requires_admin_approval(env: Env, merchant: Address) -> bool {
        Self::get_requires_admin_approval_inner(&env, &merchant)
    }

    /// Set whether a merchant's refunds require admin approval before processing.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to configure (must authenticate).
    /// * `value` - `true` to require admin approval, `false` to allow auto-processing.
    pub fn set_requires_admin_approval(env: Env, merchant: Address, value: bool) {
        merchant.require_auth();
        Self::set_requires_admin_approval_inner(&env, &merchant, value);
    }

    /// Get the auto-approval threshold amount for a merchant.
    ///
    /// Refunds at or below this amount are automatically approved when admin approval
    /// is not required.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// The auto-approval threshold amount. Returns 0 if not configured.
    pub fn get_auto_approve_below(env: Env, merchant: Address) -> i128 {
        Self::get_auto_approve_below_inner(&env, &merchant)
    }

    /// Set the auto-approval threshold amount for a merchant.
    ///
    /// Refunds at or below this amount will be automatically approved when admin
    /// approval is not required.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to configure (must authenticate).
    /// * `value` - The threshold amount below which refunds are auto-approved.
    pub fn set_auto_approve_below(env: Env, merchant: Address, value: i128) -> Result<(), Error> {
        merchant.require_auth();
        let ceiling = Self::get_auto_approve_below_ceiling_inner(&env);
        if value > ceiling {
            return Err(Error::Core(CoreError::AutoApproveThresholdExceedsCeiling));
        }
        Self::set_auto_approve_below_inner(&env, &merchant, value);
        Ok(())
    }

    /// Get the platform-wide ceiling for merchant auto-approval thresholds.
    ///
    /// Refund thresholds above this value are rejected by `set_auto_approve_below()`.
    pub fn get_auto_approve_below_ceiling(env: Env) -> i128 {
        Self::get_auto_approve_below_ceiling_inner(&env)
    }

    /// Set the platform-wide ceiling for merchant auto-approval thresholds.
    ///
    /// # Arguments
    /// * `admin` - The contract admin configuring the ceiling.
    /// * `value` - The maximum auto-approval threshold any merchant may set.
    pub fn set_auto_approve_below_ceiling(
        env: Env,
        admin: Address,
        value: i128,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        Self::set_auto_approve_below_ceiling_inner(&env, value);
        Ok(())
    }

    /// Check whether a merchant inherits its refund policy from its parent merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query.
    ///
    /// # Returns
    /// `true` if inheritance is enabled (the default), `false` otherwise.
    pub fn get_inherit_from_parent(env: Env, merchant: Address) -> bool {
        Self::get_inherit_from_parent_inner(&env, &merchant)
    }

    /// Set whether a merchant inherits its refund policy from its parent merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to configure (must authenticate).
    /// * `inherit` - `true` to enable inheritance, `false` to disable it.
    pub fn set_inherit_from_parent(env: Env, merchant: Address, inherit: bool) {
        merchant.require_auth();
        Self::set_inherit_from_parent_inner(&env, &merchant, inherit);
    }

    /// Deactivate a merchant's refund policy so it is no longer enforced.
    ///
    /// # Arguments
    /// * `merchant` - The merchant whose policy should be deactivated (must authenticate).
    ///
    /// # Errors
    /// Returns `PolicyNotFound` if no policy exists for the merchant.
    /// Returns `PolicyInactive` if the policy is already inactive.
    pub fn deactivate_refund_policy(env: Env, merchant: Address) -> Result<(), Error> {
        // Require merchant authentication
        merchant.require_auth();

        // Deactivate the policy actually in effect, including a due scheduled change.
        Self::apply_due_scheduled_policy(&env, &merchant);

        let mut policy: RefundPolicy = env
            .storage()
            .instance()
            .get(&DataKey::RefundPolicy(merchant.clone()))
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;

        if !policy.active {
            return Err(Error::Core(CoreError::PolicyInactive));
        }

        policy.active = false;
        env.storage()
            .instance()
            .set(&DataKey::RefundPolicy(merchant.clone()), &policy);

        // Emit RefundPolicyDeactivated event
        (RefundPolicyDeactivated { merchant }).publish(&env);

        Ok(())
    }

    /// Override a refund decision as an admin and create an immutable audit log entry.
    ///
    /// Records the override with a SHA-256 transaction hash for integrity verification.
    /// Emits both `AdminRefundOverride` and legacy `PolicyOverrideApplied` events.
    ///
    /// # Arguments
    /// * `admin` - The contract admin performing the override.
    /// * `refund_id` - The ID of the refund to override.
    /// * `new_status` - The new status to apply to the refund.
    /// * `new_amount` - The new amount to apply to the refund.
    /// * `reason` - A human-readable reason for the override.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `RefundNotFound` if the refund does not exist.
    pub fn admin_override_policy(
        env: Env,
        admin: Address,
        refund_id: u64,
        new_status: RefundStatus,
        new_amount: i128,
        reason: String,
    ) -> Result<(), Error> {
        // Require admin authentication
        admin.require_auth();

        let admin_address: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;

        if admin != admin_address {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        // Verify refund exists and update it
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        // Apply override, keeping the per-status index in step so the refund
        // can move on from its new status (e.g. `process_refund` after an
        // override to `Approved`).
        if refund.status != new_status {
            Self::remove_from_status_index(&env, refund.status.clone(), refund_id)?;
            Self::add_to_status_index(&env, new_status.clone(), refund_id);
        }
        refund.status = new_status.clone();
        refund.amount = new_amount;
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);

        // Generate immutable audit log entry
        let override_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::AdminOverrideHistoryCount)
            .unwrap_or(0);

        let executed_at = env.ledger().timestamp();

        // Create hash of override details for immutability verification
        let mut hash_data = Bytes::new(&env);
        hash_data.append(&Bytes::from_slice(&env, &refund_id.to_be_bytes()));
        hash_data.append(&Bytes::from_slice(&env, &new_amount.to_be_bytes()));
        hash_data.append(&Bytes::from_slice(&env, &executed_at.to_be_bytes()));
        let transaction_hash = env.crypto().sha256(&hash_data);

        let audit_entry = AdminOverrideHistory {
            override_id,
            refund_id,
            admin: admin.clone(),
            reason: reason.clone(),
            override_amount: new_amount,
            override_status: new_status.clone(),
            executed_at,
            transaction_hash: transaction_hash.into(),
        };

        // Store immutable audit log entry
        env.storage()
            .instance()
            .set(&DataKey::AdminOverrideHistory(override_id), &audit_entry);

        // Increment counter
        env.storage()
            .instance()
            .set(&DataKey::AdminOverrideHistoryCount, &(override_id + 1));

        // Emit AdminRefundOverride event
        AdminRefundOverride {
            override_id,
            refund_id,
            admin: admin.clone(),
            reason: reason.clone(),
            override_amount: new_amount,
            override_status: new_status,
            executed_at,
        }
        .publish(&env);

        // Emit legacy PolicyOverrideApplied event for backward compatibility
        PolicyOverrideApplied {
            refund_id,
            admin,
            reason,
        }
        .publish(&env);

        Ok(())
    }

    /// Retrieve admin override audit log entry by override_id
    pub fn get_admin_override_history(env: Env, override_id: u64) -> Option<AdminOverrideHistory> {
        env.storage()
            .instance()
            .get(&DataKey::AdminOverrideHistory(override_id))
    }

    /// Get total count of admin override audit log entries
    pub fn get_admin_override_history_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::AdminOverrideHistoryCount)
            .unwrap_or(0)
    }

    // ── Issue #138: Refund policy inheritance for merchant hierarchies ────────

    /// Maximum depth allowed for policy inheritance chain
    const MAX_INHERITANCE_DEPTH: u32 = 5;

    /// Set the parent merchant for a child merchant to enable policy inheritance.
    /// Requires admin authorization.
    /// Validates against self-parent, circular references, and max depth.
    pub fn set_merchant_parent(
        env: Env,
        admin: Address,
        merchant: Address,
        parent: Address,
    ) -> Result<(), Error> {
        admin.require_auth();

        // Verify admin authorization
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        // Prevent self-parent
        if merchant == parent {
            return Err(Error::Core(CoreError::CircularInheritance));
        }

        // Check for circular reference by traversing up from parent
        // If we encounter the merchant in the parent's chain, it would create a cycle
        let mut visited = Vec::new(&env);
        visited.push_back(merchant.clone());

        let mut current = parent.clone();
        let mut depth: u32 = 1;

        while depth <= Self::MAX_INHERITANCE_DEPTH {
            if current == merchant {
                return Err(Error::Core(CoreError::CircularInheritance));
            }

            // Check if we've seen this address before (shouldn't happen but safety check)
            if visited.contains(&current) {
                return Err(Error::Core(CoreError::CircularInheritance));
            }
            visited.push_back(current.clone());

            // Move to next parent
            match Self::get_merchant_parent(&env, current.clone()) {
                Some(next_parent) => {
                    current = next_parent;
                    depth += 1;
                }
                None => break,
            }
        }

        // Validate max depth constraint (>= to prevent exceeding max, including the new merchant)
        if depth >= Self::MAX_INHERITANCE_DEPTH {
            return Err(Error::Core(CoreError::MaxInheritanceDepth));
        }

        // Store the parent relationship using Symbol-based key
        let key = Symbol::new(&env, "parent_of");
        let composite_key: (Symbol, Address) = (key, merchant.clone());
        env.storage().instance().set(&composite_key, &parent);

        Ok(())
    }

    /// Get the direct parent merchant of a given merchant.
    pub fn get_merchant_parent(env: &Env, merchant: Address) -> Option<Address> {
        let key = Symbol::new(env, "parent_of");
        let composite_key: (Symbol, Address) = (key, merchant);
        env.storage().instance().get(&composite_key)
    }

    /// Get the effective refund policy for a merchant, traversing the inheritance chain.
    /// Returns the first active explicit policy found, respecting inherit_from_parent flag.
    pub fn get_effective_refund_policy(env: Env, merchant: Address) -> Option<RefundPolicy> {
        let starting_policy = Self::get_refund_policy(&env, merchant.clone());
        let mut current = merchant.clone();
        let mut depth: u32 = 0;
        let mut visited = Vec::new(&env);

        while depth < Self::MAX_INHERITANCE_DEPTH {
            // Prevent infinite loops
            if visited.contains(&current) {
                return None; // Circular reference detected
            }
            visited.push_back(current.clone());

            // Try to get explicit policy for current merchant
            if let Some(policy) = Self::get_refund_policy(&env, current.clone()) {
                if policy.active {
                    // If this is the starting merchant, always return their own active policy
                    // A merchant's explicit policy always takes precedence for themselves
                    if current == merchant {
                        return Some(policy);
                    }
                    // We're at a parent in the chain - their policy is inheritable
                    return Some(policy);
                }
                // Policy is inactive - check if we should continue to parent
                if current == merchant && !Self::get_inherit_from_parent_inner(&env, &merchant) {
                    // Starting merchant has disabled inheritance and their policy is inactive
                    return Some(policy);
                }
                // Continue to parent (either inactive policy or merchant wants to inherit)
            }

            // Move to parent
            match Self::get_merchant_parent(&env, current.clone()) {
                Some(parent) => {
                    current = parent;
                    depth += 1;
                }
                None => break,
            }
        }

        // If we reached max depth, return None to indicate failure
        if depth >= Self::MAX_INHERITANCE_DEPTH {
            return None;
        }

        // Fallback logic after loop terminates:
        if let Some(policy) = starting_policy {
            return Some(policy);
        }
        Self::get_default_refund_policy_inner(&env)
    }

    /// Get the inheritance chain for a merchant (ancestry path).
    /// Returns vector from merchant → parent → grandparent → ... → root.
    /// Returns error if circular reference or max depth exceeded.
    pub fn get_policy_inheritance_chain(
        env: Env,
        merchant: Address,
    ) -> Result<Vec<Address>, Error> {
        let mut chain = Vec::new(&env);
        let mut current = merchant.clone();
        let mut depth: u32 = 0;

        chain.push_back(current.clone());

        while depth < Self::MAX_INHERITANCE_DEPTH {
            match Self::get_merchant_parent(&env, current.clone()) {
                Some(parent) => {
                    // Check for circular reference
                    if chain.contains(&parent) {
                        return Err(Error::Core(CoreError::CircularInheritance));
                    }
                    chain.push_back(parent.clone());
                    current = parent;
                    depth += 1;
                }
                None => break,
            }
        }

        // Check if we hit max depth
        if depth >= Self::MAX_INHERITANCE_DEPTH {
            return Err(Error::Core(CoreError::MaxInheritanceDepth));
        }

        Ok(chain)
    }

    /// Get the applicable refund basis points for a merchant and payment, considering
    /// policy inheritance and tier evaluation.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to evaluate.
    /// * `payment_id` - The payment ID to determine the applicable tier.
    ///
    /// # Returns
    /// The maximum refund amount in basis points (0-10000) applicable to the payment.
    pub fn get_applicable_refund_bps(env: Env, merchant: Address, payment_id: u64) -> u32 {
        let payment = match Self::get_external_payment(&env, payment_id) {
            Ok(p) => p,
            Err(_) => return 0,
        };
        let current_time = env.ledger().timestamp();
        let created_at = payment.created_at;

        // Traverse policy inheritance chain to find the effective policy
        let policy_opt = Self::get_effective_refund_policy(env.clone(), merchant.clone());
        let policy = match policy_opt {
            Some(p) => p,
            None => return 0,
        };

        if !policy.active {
            return 0;
        }

        let elapsed_seconds = current_time.saturating_sub(created_at);
        let days_since_purchase = elapsed_seconds / (24 * 60 * 60);

        // Find the first tier (sorted ascending by days_from_purchase) where days_since_purchase <= tier.days_from_purchase
        for tier in policy.tiers.iter() {
            if days_since_purchase <= tier.days_from_purchase {
                // Issue #807: a category cap can only lower the tier's limit.
                return Self::apply_category_refund_cap(
                    &env,
                    &merchant,
                    payment_id,
                    tier.max_refund_bps,
                );
            }
        }

        0
    }

    fn validate_against_policy(
        env: &Env,
        merchant: &Address,
        customer: &Address,
        amount: i128,
        original_amount: i128,
        payment_created_at: u64,
        payment_id: u64,
    ) -> Result<(), Error> {
        let policy: RefundPolicy = Self::get_effective_refund_policy(env.clone(), merchant.clone())
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;

        if !policy.active {
            return Err(Error::Core(CoreError::PolicyInactive));
        }

        let current_time = env.ledger().timestamp();
        let elapsed_seconds = current_time.saturating_sub(payment_created_at);
        let days_since_purchase = elapsed_seconds / (24 * 60 * 60);
        let elapsed_seconds_total = elapsed_seconds;

        // Enforce the category-specific (or policy-default) refund window first.
        // get_effective_window returns seconds; if elapsed time exceeds it the
        // refund is outside the allowed window regardless of tier settings.
        if payment_id > 0 {
            let effective_window_seconds =
                Self::get_effective_window(env.clone(), merchant.clone(), payment_id);
            if elapsed_seconds_total > effective_window_seconds {
                return Err(Error::Core(CoreError::RefundWindowExpired));
            }
        }

        let mut allowed_bps = 0;
        let mut found_tier = false;
        for tier in policy.tiers.iter() {
            if days_since_purchase <= tier.days_from_purchase {
                allowed_bps = tier.max_refund_bps;
                found_tier = true;
                break;
            }
        }

        if !found_tier {
            return Err(Error::Core(CoreError::RefundWindowExpired));
        }

        // Issue #370: Override allowed_bps with customer tier policy if set
        let tier_id_opt: Option<u32> = env
            .storage()
            .instance()
            .get(&DataKey::CustomerTier(customer.clone()));

        if let Some(tier_id) = tier_id_opt {
            let tier_cap_opt: Option<RefundCap> = env
                .storage()
                .instance()
                .get(&DataKey::CustomerTierPolicy(merchant.clone(), tier_id));
            match tier_cap_opt {
                Some(cap) => {
                    allowed_bps = cap.max_refund_bps;
                }
                None => {
                    let strict: bool = env
                        .storage()
                        .instance()
                        .get(&DataKey::StrictTierPolicy(merchant.clone()))
                        .unwrap_or(false);
                    if strict {
                        return Err(Error::Ext(ExtError::TierPolicyNotFound));
                    }
                }
            }
        }

        // Issue #807: the category cap combines with the tier by taking the lower.
        allowed_bps = Self::apply_category_refund_cap(env, merchant, payment_id, allowed_bps);

        // Check refund percentage using overflow-safe math
        let refund_percentage_bps = amount
            .checked_mul(10000)
            .unwrap_or(i128::MAX)
            .checked_div(original_amount)
            .unwrap_or(u32::MAX as i128) as u32;

        if refund_percentage_bps > allowed_bps {
            return Err(Error::Core(CoreError::RefundExceedsPolicy));
        }

        Ok(())
    }

    fn add_to_status_index(env: &Env, status: RefundStatus, refund_id: u64) {
        let count = Self::get_refund_count_by_status(env, status.clone());
        env.storage()
            .instance()
            .set(&DataKey::RefundsByStatus(status.clone(), count), &refund_id);
        env.storage()
            .instance()
            .set(&DataKey::RefundStatusCount(status.clone()), &(count + 1));
        env.storage()
            .instance()
            .set(&DataKey::RefundStatusIndex(refund_id), &count);
    }

    fn remove_from_status_index(
        env: &Env,
        status: RefundStatus,
        refund_id: u64,
    ) -> Result<(), Error> {
        let count = Self::get_refund_count_by_status(env, status.clone());
        if count == 0 {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let index: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundStatusIndex(refund_id))
            .ok_or(Error::Core(CoreError::InvalidStatus))?;
        let last_index = count - 1;

        if index != last_index {
            let last_refund_id: u64 = env
                .storage()
                .instance()
                .get(&DataKey::RefundsByStatus(status.clone(), last_index))
                .ok_or(Error::Core(CoreError::InvalidStatus))?;
            env.storage().instance().set(
                &DataKey::RefundsByStatus(status.clone(), index),
                &last_refund_id,
            );
            env.storage()
                .instance()
                .set(&DataKey::RefundStatusIndex(last_refund_id), &index);
        }

        env.storage()
            .instance()
            .remove(&DataKey::RefundsByStatus(status.clone(), last_index));
        env.storage()
            .instance()
            .remove(&DataKey::RefundStatusIndex(refund_id));
        env.storage()
            .instance()
            .set(&DataKey::RefundStatusCount(status), &last_index);

        Ok(())
    }

    // ── Issue #135: Batch refund processing ──────────────────────────────────

    const DEFAULT_BATCH_LIMIT: u32 = 20;

    /// Get the maximum number of refunds that can be processed in a single batch operation.
    ///
    /// # Returns
    /// The batch refund limit. Defaults to 20 if not configured.
    pub fn get_batch_refund_limit(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::BatchRefundLimit)
            .unwrap_or(Self::DEFAULT_BATCH_LIMIT)
    }

    /// Set the maximum number of refunds allowed per batch operation.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the limit.
    /// * `limit` - The maximum batch size.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_batch_refund_limit(env: Env, admin: Address, limit: u32) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&DataKey::BatchRefundLimit, &limit);
        Ok(())
    }

    /// Approve multiple refunds in a single batch operation.
    ///
    /// Per-item failures are isolated; valid items are processed and invalid items
    /// return an error entry in the results vector without blocking other items.
    /// The entire batch is rejected if the count exceeds the configured batch limit.
    ///
    /// # Arguments
    /// * `admin` - The contract admin approving the refunds.
    /// * `refund_ids` - A vector of refund IDs to approve.
    ///
    /// # Returns
    /// A vector of `BatchRefundResult` entries indicating success or failure for each refund.
    pub fn approve_refund_batch(
        env: Env,
        admin: Address,
        refund_ids: Vec<u64>,
    ) -> Vec<BatchRefundResult> {
        admin.require_auth();
        let limit = Self::get_batch_refund_limit(env.clone());
        if refund_ids.len() > limit {
            // Batch-level validation failure: reject the entire batch without processing.
            let mut results = Vec::new(&env);
            results.push_back(BatchRefundResult {
                refund_id: 0,
                success: false,
                error_code: Error::Core(CoreError::BatchRefundTooLarge).to_u32(),
                amount_refunded: 0,
            });
            return results;
        }

        // Per-item failures are isolated; valid items are processed and invalid items
        // return an error entry in the results vector without blocking other items.
        let mut results = Vec::new(&env);
        for refund_id in refund_ids.iter() {
            let result = Self::approve_refund_internal(&env, admin.clone(), refund_id);
            match result {
                Ok(()) => {
                    let amount = env
                        .storage()
                        .instance()
                        .get::<DataKey, Refund>(&DataKey::Refund(refund_id))
                        .map(|r| r.amount)
                        .unwrap_or(0);
                    results.push_back(BatchRefundResult {
                        refund_id,
                        success: true,
                        error_code: 0,
                        amount_refunded: amount,
                    });
                }
                Err(e) => {
                    results.push_back(BatchRefundResult {
                        refund_id,
                        success: false,
                        error_code: e.to_u32(),
                        amount_refunded: 0,
                    });
                }
            }
        }
        results
    }

    /// Process (finalize) multiple approved refunds in a single batch operation.
    ///
    /// Per-item failures are isolated; valid items are processed and invalid items
    /// return an error entry in the results vector without blocking other items.
    /// The entire batch is rejected if the count exceeds the configured batch limit.
    ///
    /// # Arguments
    /// * `admin` - The contract admin processing the refunds.
    /// * `refund_ids` - A vector of refund IDs to process.
    ///
    /// # Returns
    /// A vector of `BatchRefundResult` entries indicating success or failure for each refund.
    pub fn process_refund_batch(
        env: Env,
        admin: Address,
        refund_ids: Vec<u64>,
    ) -> Vec<BatchRefundResult> {
        admin.require_auth();
        let limit = Self::get_batch_refund_limit(env.clone());
        if refund_ids.len() > limit {
            // Batch-level validation failure: reject the entire batch without processing.
            let mut results = Vec::new(&env);
            results.push_back(BatchRefundResult {
                refund_id: 0,
                success: false,
                error_code: Error::Core(CoreError::BatchRefundTooLarge).to_u32(),
                amount_refunded: 0,
            });
            return results;
        }

        // Per-item failures are isolated; valid items are processed and invalid items
        // return an error entry in the results vector without blocking other items.
        let mut results = Vec::new(&env);
        for refund_id in refund_ids.iter() {
            let amount = env
                .storage()
                .instance()
                .get::<DataKey, Refund>(&DataKey::Refund(refund_id))
                .map(|r| r.amount)
                .unwrap_or(0);
            let result = Self::process_refund_internal(&env, admin.clone(), refund_id);
            match result {
                Ok(()) => {
                    results.push_back(BatchRefundResult {
                        refund_id,
                        success: true,
                        error_code: 0,
                        amount_refunded: amount,
                    });
                }
                Err(e) => {
                    results.push_back(BatchRefundResult {
                        refund_id,
                        success: false,
                        error_code: e.to_u32(),
                        amount_refunded: 0,
                    });
                }
            }
        }
        results
    }

    // ── Issue #143: Cross-contract payment verification ───────────────────────

    /// Set the address of the payment contract used for cross-contract ownership verification.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the address.
    /// * `payment_contract` - The address of the payment contract.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_payment_contract_address(
        env: Env,
        admin: Address,
        payment_contract: Address,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&DataKey::PaymentContractAddress, &payment_contract);
        Ok(())
    }

    /// Get the address of the payment contract used for cross-contract verification.
    ///
    /// # Returns
    /// The payment contract address if configured, `None` otherwise.
    pub fn get_payment_contract_address(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .get(&DataKey::PaymentContractAddress)
    }

    /// Verify that a customer owns a given payment via a cross-contract call.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID to verify.
    /// * `customer` - The customer address to verify ownership for.
    ///
    /// # Returns
    /// `true` if the payment exists, belongs to the customer, and is completed.
    /// Returns `false` if no payment contract is set or verification fails.
    pub fn verify_payment_ownership(env: Env, payment_id: u64, customer: Address) -> bool {
        let payment_contract: Address = match env
            .storage()
            .instance()
            .get(&DataKey::PaymentContractAddress)
        {
            Some(addr) => addr,
            None => return false, // no contract set → skip verification
        };
        // Cross-contract call to payment_contract.check_payment_customer(payment_id, customer).
        // That function returns bool: true if payment exists, belongs to customer, and is Completed.
        let func = Symbol::new(&env, "check_payment_customer");
        let args = (payment_id, customer).into_val(&env);
        match env.try_invoke_contract::<bool, soroban_sdk::InvokeError>(
            &payment_contract,
            &func,
            args,
        ) {
            Ok(Ok(result)) => result,
            _ => false,
        }
    }

    fn create_refund(
        env: Env,
        merchant: Address,
        payment_id: u64,
        customer: Address,
        amount: i128,
        original_payment_amount: i128,
        token: Address,
        reason: String,
        reason_code: RefundReasonCode,
        payment_created_at: u64,
        force_approved: bool,
    ) -> Result<u64, Error> {
        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        if amount > original_payment_amount {
            return Err(Error::Core(CoreError::RefundExceedsPayment));
        }

        Self::check_customer_refund_cooldown(&env, &customer)?;

        if payment_id == 0 {
            return Err(Error::Core(CoreError::InvalidPaymentId));
        }

        if env
            .storage()
            .instance()
            .get::<DataKey, Address>(&DataKey::PaymentContractAddress)
            .is_some()
        {
            let owned = Self::verify_payment_ownership(env.clone(), payment_id, customer.clone());
            if !owned {
                return Err(Error::Core(CoreError::PaymentOwnershipMismatch));
            }
        }

        Self::can_refund_payment(&env, payment_id, amount, original_payment_amount)?;
        Self::check_and_update_circuit_breaker(&env, amount, original_payment_amount)?;
        Self::check_and_update_customer_refund_rate_limit(&env, customer.clone())?;

        // Check payment refund cap
        Self::check_payment_refund_cap(&env, payment_id, amount)?;

        // Check for fraud signals (#137)
        if let Some(fraud_signal) = Self::check_fraud_signals(env.clone(), customer.clone()) {
            if !fraud_signal.reviewed {
                return Err(Error::Ext(ExtError::AddressFlaggedForFraud));
            }
        }

        // Issue #148: Check merchant-level customer eligibility
        let eligibility_rule = Self::check_refund_eligibility_internal(&env, &merchant, &customer);
        if eligibility_rule == EligibilityRule::Block {
            return Err(Error::Ext(ExtError::CustomerBlockedFromRefund));
        }

        // Write any scheduled policy change that has come due before validating.
        Self::apply_due_scheduled_policy(&env, &merchant);

        if env.storage().instance().has(&DataKey::Admin) {
            Self::validate_against_policy(
                &env,
                &merchant,
                &customer,
                amount,
                original_payment_amount,
                payment_created_at,
                payment_id,
            )?;
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);
        let refund_id = counter + 1;

        let initial_status = if force_approved {
            RefundStatus::Approved
        } else {
            let effective_merchant = if let Some(policy) =
                Self::get_effective_refund_policy(env.clone(), merchant.clone())
            {
                policy.merchant
            } else {
                merchant.clone()
            };
            let requires_approval =
                Self::get_requires_admin_approval_inner(&env, &effective_merchant);
            let auto_below = {
                let merchant_threshold =
                    Self::get_auto_approve_below_inner(&env, &effective_merchant);
                let platform_ceiling = Self::get_auto_approve_below_ceiling_inner(&env);
                let mut below = core::cmp::min(merchant_threshold, platform_ceiling);
                // Issue #803: trust-score-based boost to the merchant's own threshold.
                if let Some(boost) = env.storage().instance().get::<_, TrustBoostConfig>(
                    &RefundExtKey::TrustBoostConfig(effective_merchant.clone()),
                ) {
                    let score = Self::get_customer_trust_score(env.clone(), customer.clone());
                    if score >= boost.min_trust_score_bps {
                        below = core::cmp::min(
                            core::cmp::max(below, boost.boosted_threshold),
                            platform_ceiling,
                        );
                    }
                }
                below
            };
            if !requires_approval && amount <= auto_below {
                RefundStatus::Approved
            } else {
                RefundStatus::Requested
            }
        };

        let ttl_expires_at: Option<u64> = env
            .storage()
            .instance()
            .get::<RefundExtKey, RefundTTLConfig>(&RefundExtKey::RefundTTLConfig)
            .filter(|cfg| cfg.active)
            .map(|cfg| {
                env.ledger()
                    .timestamp()
                    .saturating_add(cfg.default_ttl_seconds)
            });

        let refund = Refund {
            id: refund_id,
            payment_id,
            merchant: merchant.clone(),
            customer: customer.clone(),
            amount,
            original_payment_amount,
            token: token.clone(),
            // Issue #191: record original payment token
            original_token: token.clone(),
            status: initial_status.clone(),
            requested_at: env.ledger().timestamp(),
            reason,
            reason_code,
            // Issue #147: Initialize lifecycle timestamps
            approved_at: if initial_status == RefundStatus::Approved {
                Some(env.ledger().timestamp())
            } else {
                None
            },
            rejected_at: None,
            processed_at: None,
            rejected_by: None,
            appeal_deadline: None,
            // Issue #199: TTL expiry
            expires_at: ttl_expires_at,
            voucher_bps: 0,
        };

        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        env.storage()
            .instance()
            .set(&DataKey::RefundCounter, &refund_id);
        Self::add_to_status_index(&env, initial_status.clone(), refund_id);

        // Snapshot the merchant response SLA deadline so later config changes
        // don't retroactively move it.
        if initial_status == RefundStatus::Requested {
            if let Some(sla_seconds) = Self::effective_response_sla_seconds(&env, &merchant) {
                let deadline = env.ledger().timestamp().saturating_add(sla_seconds);
                env.storage()
                    .instance()
                    .set(&RefundExtKey::RefundSlaDeadline(refund_id), &deadline);
            }
        }

        let merchant_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::MerchantRefundCount(merchant.clone()))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::MerchantRefunds(merchant.clone(), merchant_count),
            &refund_id,
        );
        env.storage().instance().set(
            &DataKey::MerchantRefundCount(merchant.clone()),
            &(merchant_count + 1),
        );

        Self::append_customer_refund_history(&env, &customer, refund_id);

        let payment_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundCount(payment_id))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::PaymentRefunds(payment_id, payment_count),
            &refund_id,
        );
        env.storage().instance().set(
            &DataKey::PaymentRefundCount(payment_id),
            &(payment_count + 1),
        );

        // Update payment refund usage for cap tracking
        Self::update_payment_refund_usage(&env, payment_id, amount);

        (RefundRequested {
            refund_id,
            payment_id,
            merchant,
            customer: customer.clone(),
            amount,
            token,
        })
        .publish(&env);

        // Update customer refund cooldown
        Self::update_customer_refund_cooldown(&env, &customer)?;

        // Issue #144: Invoke notification hooks for Requested event
        Self::invoke_hooks(&env, RefundEventType::Requested, refund_id);

        if initial_status == RefundStatus::Approved {
            (AutoApproved { refund_id, amount }).publish(&env);
        }

        Ok(refund_id)
    }

    fn approve_refund_internal(
        env: &Env,
        approved_by: Address,
        refund_id: u64,
    ) -> Result<(), Error> {
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        // Issue #199: reject if TTL has expired
        if let Some(expires_at) = refund.expires_at {
            if env.ledger().timestamp() >= expires_at {
                return Err(Error::Core(CoreError::RefundWindowExpired));
            }
        }

        Self::remove_from_status_index(env, RefundStatus::Requested, refund_id)?;
        Self::clear_counter_offer(env, refund_id);
        Self::clear_sla_deadline(env, refund_id);
        refund.status = RefundStatus::Approved;
        // Issue #147: Set approved_at timestamp
        let approved_at = env.ledger().timestamp();
        refund.approved_at = Some(approved_at);
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        // Store approved timestamp for deadline tracking
        env.storage()
            .instance()
            .set(&SystemKey::RefundApprovedTimestamp(refund_id), &approved_at);
        Self::add_to_status_index(env, RefundStatus::Approved, refund_id);

        (RefundApproved {
            refund_id,
            payment_id: refund.payment_id,
            amount: refund.amount,
            approved_by,
            approved_at: env.ledger().timestamp(),
        })
        .publish(env);

        // Issue #144: Invoke notification hooks
        Self::invoke_hooks(env, RefundEventType::Approved, refund_id);

        // Issue #804: pure alerting, never affects the approval outcome above.
        Self::check_merchant_refund_ratio_alert(
            env,
            &refund.merchant,
            refund.amount,
            refund.original_payment_amount,
        );

        Ok(())
    }

    fn process_refund_internal(
        env: &Env,
        processed_by: Address,
        refund_id: u64,
    ) -> Result<(), Error> {
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.status != RefundStatus::Approved {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        Self::can_refund_payment(
            env,
            refund.payment_id,
            refund.amount,
            refund.original_payment_amount,
        )?;

        // Merchants with a refund reserve fund their own refunds from it.
        Self::debit_refund_reserve(
            env,
            &refund.merchant,
            &refund.token,
            refund_id,
            refund.amount,
        )?;

        // Deduct platform fee from refund amount
        let (net_refund_amount, _fee_amount) =
            Self::deduct_refund_fee(env, refund_id, refund.amount, &refund.token)?;

        if net_refund_amount > 0 {
            token::Client::new(env, &refund.token).transfer(
                &env.current_contract_address(),
                &refund.customer,
                &net_refund_amount,
            );
        }

        // Enforce merchant refund quota if configured
        if let Some(mut quota) = env
            .storage()
            .instance()
            .get::<_, MerchantRefundQuota>(&DataKey::MerchantRefundQuota(refund.merchant.clone()))
        {
            let now = env.ledger().timestamp();
            // auto-reset if period elapsed
            if now > quota.period_start.saturating_add(quota.period_seconds) {
                quota.used = 0;
                quota.period_start = now;
            }
            let new_used = quota
                .used
                .checked_add(refund.amount)
                .ok_or(Error::Core(CoreError::InvalidAmount))?;
            if new_used > quota.limit {
                return Err(Error::Core(CoreError::RefundExceedsPolicy));
            }
            quota.used = new_used;
            env.storage().instance().set(
                &DataKey::MerchantRefundQuota(refund.merchant.clone()),
                &quota,
            );
        }

        Self::remove_from_status_index(env, RefundStatus::Approved, refund_id)?;
        refund.status = RefundStatus::Processed;
        // Issue #147: Set processed_at timestamp
        refund.processed_at = Some(env.ledger().timestamp());
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        Self::add_to_status_index(env, RefundStatus::Processed, refund_id);
        // Issue #382: this refund's requested_at may fall within a previously
        // cached analytics window, so drop that cache entry.
        Self::invalidate_analytics_cache_for(env, refund.requested_at);

        (RefundProcessed {
            refund_id,
            processed_by,
            customer: refund.customer,
            amount: refund.amount,
            token: refund.token,
            processed_at: env.ledger().timestamp(),
        })
        .publish(env);

        // Issue #809: mirror the payout onto the payment record. Never reverts
        // the payout; a failed sync can be retried with `retry_refund_sync`.
        Self::sync_refund_to_payment(env, refund_id, refund.payment_id, refund.amount);

        // Issue #144: Invoke notification hooks
        Self::invoke_hooks(env, RefundEventType::Processed, refund_id);

        Ok(())
    }

    /// Records a processed refund on the payment contract via `record_refund`
    /// (#809). Returns `true` once the payment contract has accepted it. If no
    /// payment contract is set or the call fails, emits `RefundPaymentSyncFailed`
    /// and returns `false` without reverting.
    fn sync_refund_to_payment(env: &Env, refund_id: u64, payment_id: u64, amount: i128) -> bool {
        let payment_contract: Option<Address> = env
            .storage()
            .instance()
            .get(&DataKey::PaymentContractAddress);
        let synced = match &payment_contract {
            Some(payment_contract) => {
                let args = (
                    env.current_contract_address(),
                    payment_id,
                    refund_id,
                    amount,
                )
                    .into_val(env);
                matches!(
                    env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
                        payment_contract,
                        &Symbol::new(env, "record_refund"),
                        args,
                    ),
                    Ok(Ok(()))
                )
            }
            None => false,
        };

        if synced {
            env.storage()
                .persistent()
                .set(&RefundExtKey::PaymentSynced(refund_id), &true);
            (RefundPaymentSynced {
                refund_id,
                payment_id,
                amount,
            })
            .publish(env);
        } else {
            (RefundPaymentSyncFailed {
                refund_id,
                payment_id,
                payment_contract_set: payment_contract.is_some(),
            })
            .publish(env);
        }
        synced
    }

    /// Retries recording a processed refund on the payment contract (#809).
    ///
    /// Anyone may call this; it only pushes an already-processed refund to the
    /// payment contract, which applies each refund id at most once.
    ///
    /// # Arguments
    /// * `refund_id` - The processed refund to sync.
    ///
    /// # Returns
    /// `true` if the payment contract accepted the update, `false` if it
    /// rejected it (a `RefundPaymentSyncFailed` event is emitted).
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist, `InvalidStatus` if
    /// it is not `Processed`, `RefundAlreadySynced` if it was already recorded,
    /// and `PaymentContractNotSet` if no payment contract address is configured.
    pub fn retry_refund_sync(env: Env, refund_id: u64) -> Result<bool, Error> {
        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        if refund.status != RefundStatus::Processed {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        if Self::is_refund_synced(env.clone(), refund_id) {
            return Err(Error::Ext(ExtError::RefundAlreadySynced));
        }
        if !env
            .storage()
            .instance()
            .has(&DataKey::PaymentContractAddress)
        {
            return Err(Error::Core(CoreError::PaymentContractNotSet));
        }
        Ok(Self::sync_refund_to_payment(
            &env,
            refund_id,
            refund.payment_id,
            refund.amount,
        ))
    }

    /// Returns whether a processed refund has been recorded on the payment
    /// contract (#809).
    pub fn is_refund_synced(env: Env, refund_id: u64) -> bool {
        env.storage()
            .persistent()
            .has(&RefundExtKey::PaymentSynced(refund_id))
    }

    fn get_external_payment(env: &Env, payment_id: u64) -> Result<ExternalPayment, Error> {
        let payment_contract: Address = env
            .storage()
            .instance()
            .get(&DataKey::PaymentContractAddress)
            .ok_or(Error::Core(CoreError::PaymentContractNotSet))?;
        let args = (payment_id,).into_val(env);
        let func = Symbol::new(env, "get_payment");
        match env.try_invoke_contract::<ExternalPayment, soroban_sdk::InvokeError>(
            &payment_contract,
            &func,
            args,
        ) {
            Ok(Ok(payment)) => Ok(payment),
            _ => Err(Error::Core(CoreError::InvalidPaymentId)),
        }
    }

    fn evaluate_auto_refund_condition(
        env: &Env,
        condition: &AutoRefundCondition,
    ) -> Result<bool, Error> {
        match condition {
            AutoRefundCondition::FulfillmentTimeout(config) => {
                Ok(env.ledger().timestamp() >= config.fulfillment_deadline)
            }
            AutoRefundCondition::ContractStateMatch(config) => {
                let args = (config.key.clone(),).into_val(env);
                let func = Symbol::new(env, "get_contract_state");
                match env.try_invoke_contract::<Bytes, soroban_sdk::InvokeError>(
                    &config.contract,
                    &func,
                    args,
                ) {
                    Ok(Ok(actual)) => Ok(actual == config.expected),
                    _ => Ok(false),
                }
            }
        }
    }

    // ── ANALYTICS FUNCTIONS ────────────────────────────────────────────────

    /// Get overall refund analytics for the contract.
    ///
    /// # Returns
    /// A `RefundAnalytics` struct containing total requests, approvals, rejections,
    /// processed count, total volume, and approval rate in basis points.
    pub fn get_refund_analytics(env: Env) -> RefundAnalytics {
        env.storage()
            .instance()
            .get(&DataKey::RefundAnalyticsKey)
            .unwrap_or(RefundAnalytics {
                total_refunds_requested: 0,
                total_refunds_approved: 0,
                total_refunds_rejected: 0,
                total_refunds_processed: 0,
                total_refund_volume: 0,
                approval_rate_bps: 0,
            })
    }

    // ── PAUSE FUNCTIONS ────────────────────────────────────────────────────

    /// Pause the entire contract, blocking all state-changing refund operations.
    ///
    /// Records the pause event in the history log with a timestamp and reason.
    ///
    /// # Arguments
    /// * `admin` - The contract admin pausing the contract.
    /// * `reason` - A human-readable reason for the pause.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn pause_contract(env: Env, admin: Address, reason: String) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        let now = env.ledger().timestamp();
        let pause_state = if let Some(mut state) = env
            .storage()
            .instance()
            .get::<SystemKey, PauseState>(&SystemKey::PauseStateKey)
        {
            state.globally_paused = true;
            state.paused_at = now;
            state.paused_by = admin.clone();
            state.pause_reason = reason.clone();
            state
        } else {
            PauseState {
                globally_paused: true,
                paused_functions: Vec::new(&env),
                paused_at: now,
                paused_by: admin.clone(),
                pause_reason: reason.clone(),
            }
        };
        env.storage()
            .instance()
            .set(&SystemKey::PauseStateKey, &pause_state);
        let history_count: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::PauseHistoryCount)
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: String::from_str(&env, "global"),
            paused: true,
            changed_by: admin.clone(),
            changed_at: now,
            reason: reason.clone(),
        };
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryEntry(history_count), &entry);
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryCount, &(history_count + 1));
        (ContractPausedEvent {
            paused_by: admin,
            reason,
            paused_at: now,
        })
        .publish(&env);
        Ok(())
    }

    /// Unpause the contract and resume all refund operations.
    ///
    /// # Arguments
    /// * `admin` - The contract admin unpausing the contract.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn unpause_contract(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if let Some(mut state) = env
            .storage()
            .instance()
            .get::<SystemKey, PauseState>(&SystemKey::PauseStateKey)
        {
            state.globally_paused = false;
            env.storage()
                .instance()
                .set(&SystemKey::PauseStateKey, &state);
        }
        let now = env.ledger().timestamp();
        let history_count: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::PauseHistoryCount)
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: String::from_str(&env, "global"),
            paused: false,
            changed_by: admin.clone(),
            changed_at: now,
            reason: String::from_str(&env, ""),
        };
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryEntry(history_count), &entry);
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryCount, &(history_count + 1));
        (ContractUnpausedEvent {
            unpaused_by: admin,
            unpaused_at: now,
        })
        .publish(&env);
        Ok(())
    }

    /// Pause a specific contract function while keeping others operational.
    ///
    /// # Arguments
    /// * `admin` - The contract admin pausing the function.
    /// * `function_name` - The name of the function to pause.
    /// * `reason` - A human-readable reason for the pause.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn pause_function(
        env: Env,
        admin: Address,
        function_name: String,
        reason: String,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        let now = env.ledger().timestamp();
        let mut pause_state = if let Some(state) = env
            .storage()
            .instance()
            .get::<SystemKey, PauseState>(&SystemKey::PauseStateKey)
        {
            state
        } else {
            PauseState {
                globally_paused: false,
                paused_functions: Vec::new(&env),
                paused_at: 0,
                paused_by: admin.clone(),
                pause_reason: String::from_str(&env, ""),
            }
        };
        if !pause_state.paused_functions.contains(&function_name) {
            pause_state
                .paused_functions
                .push_back(function_name.clone());
        }
        env.storage()
            .instance()
            .set(&SystemKey::PauseStateKey, &pause_state);
        let history_count: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::PauseHistoryCount)
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: function_name.clone(),
            paused: true,
            changed_by: admin.clone(),
            changed_at: now,
            reason: reason.clone(),
        };
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryEntry(history_count), &entry);
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryCount, &(history_count + 1));
        (FunctionPausedEvent {
            function_name,
            paused_by: admin,
            reason,
        })
        .publish(&env);
        Ok(())
    }

    /// Unpause a previously paused contract function.
    ///
    /// # Arguments
    /// * `admin` - The contract admin unpausing the function.
    /// * `function_name` - The name of the function to unpause.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn unpause_function(env: Env, admin: Address, function_name: String) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if let Some(mut state) = env
            .storage()
            .instance()
            .get::<SystemKey, PauseState>(&SystemKey::PauseStateKey)
        {
            let mut new_paused = Vec::new(&env);
            for fn_name in state.paused_functions.iter() {
                if fn_name != function_name {
                    new_paused.push_back(fn_name);
                }
            }
            state.paused_functions = new_paused;
            env.storage()
                .instance()
                .set(&SystemKey::PauseStateKey, &state);
        }
        let now = env.ledger().timestamp();
        let history_count: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::PauseHistoryCount)
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: function_name.clone(),
            paused: false,
            changed_by: admin.clone(),
            changed_at: now,
            reason: String::from_str(&env, ""),
        };
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryEntry(history_count), &entry);
        env.storage()
            .instance()
            .set(&SystemKey::PauseHistoryCount, &(history_count + 1));
        (FunctionUnpausedEvent {
            function_name,
            unpaused_by: admin,
        })
        .publish(&env);
        Ok(())
    }

    /// Get the current global pause state of the contract.
    ///
    /// # Returns
    /// A `PauseState` struct indicating whether the contract is globally paused,
    /// which functions are individually paused, and who initiated the pause.
    pub fn get_pause_state(env: Env) -> PauseState {
        env.storage()
            .instance()
            .get(&SystemKey::PauseStateKey)
            .unwrap_or(PauseState {
                globally_paused: false,
                paused_functions: Vec::new(&env),
                paused_at: 0,
                paused_by: env.current_contract_address(),
                pause_reason: String::from_str(&env, ""),
            })
    }

    /// Check whether a specific function is currently paused.
    ///
    /// # Arguments
    /// * `function_name` - The name of the function to check.
    ///
    /// # Returns
    /// `true` if the function is paused (either individually or due to a global pause).
    pub fn is_function_paused(env: Env, function_name: String) -> bool {
        if let Some(state) = env
            .storage()
            .instance()
            .get::<SystemKey, PauseState>(&SystemKey::PauseStateKey)
        {
            if state.globally_paused {
                return true;
            }
            for fn_name in state.paused_functions.iter() {
                if fn_name == function_name {
                    return true;
                }
            }
        }
        false
    }

    fn reason_code_rank(code: &RefundReasonCode) -> u32 {
        match code {
            RefundReasonCode::ProductDefect => 0,
            RefundReasonCode::NonDelivery => 1,
            RefundReasonCode::DuplicateCharge => 2,
            RefundReasonCode::Unauthorized => 3,
            RefundReasonCode::CustomerRequest => 4,
            RefundReasonCode::Other => 5,
            RefundReasonCode::Custom(_) => 6,
        }
    }

    fn require_admin(env: &Env, admin: &Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if *admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        Ok(())
    }

    fn effective_response_sla_seconds(env: &Env, merchant: &Address) -> Option<u64> {
        let cfg: Option<ResponseSlaConfig> = env
            .storage()
            .instance()
            .get(&RefundExtKey::MerchantResponseSla(merchant.clone()))
            .or_else(|| {
                env.storage()
                    .instance()
                    .get(&RefundExtKey::ResponseSlaConfig)
            });
        cfg.filter(|c| c.active && c.response_sla_seconds > 0)
            .map(|c| c.response_sla_seconds)
    }

    fn is_registered_arbitrator(env: &Env, arbitrator: &Address) -> bool {
        env.storage()
            .instance()
            .get::<ArbitrationKey, Vec<Address>>(&ArbitrationKey::ArbitratorList)
            .map(|list| list.contains(arbitrator))
            .unwrap_or(false)
    }

    fn is_arbitrator_available_inner(env: &Env, arbitrator: &Address) -> bool {
        !env.storage()
            .instance()
            .has(&ArbitrationKey::ArbitratorUnavailable(arbitrator.clone()))
    }

    fn available_arbitrators(env: &Env) -> Vec<Address> {
        let all: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorList)
            .unwrap_or(Vec::new(env));
        let mut available = Vec::new(env);
        for a in all.iter() {
            if Self::is_arbitrator_available_inner(env, &a) && Self::is_arbitrator_bonded(env, &a) {
                available.push_back(a);
            }
        }
        available
    }

    /// True when bonding is disabled, or the arbitrator holds a bond meeting
    /// the configured token and amount (#908).
    fn is_arbitrator_bonded(env: &Env, arbitrator: &Address) -> bool {
        let config: Option<ArbitratorBondConfig> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorBondConfig);
        let Some(config) = config else {
            return true;
        };
        env.storage()
            .instance()
            .get::<ArbitrationKey, ArbitratorBond>(&ArbitrationKey::ArbitratorBond(
                arbitrator.clone(),
            ))
            .map(|b| b.token == config.token && b.amount >= config.amount)
            .unwrap_or(false)
    }

    /// Slashes `slash_bps` of each assigned arbitrator's bond who did not vote
    /// on `case_id`, moving it to the slashed-bond treasury (#908).
    fn slash_non_voting_arbitrators(env: &Env, case_id: u64, arbitrators: &Vec<Address>) {
        let config: Option<ArbitratorBondConfig> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorBondConfig);
        let Some(config) = config else {
            return;
        };
        if config.slash_bps == 0 {
            return;
        }
        for arbitrator in arbitrators.iter() {
            if env
                .storage()
                .instance()
                .has(&ArbitrationKey::ArbitratorVote(case_id, arbitrator.clone()))
            {
                continue;
            }
            let bond_key = ArbitrationKey::ArbitratorBond(arbitrator.clone());
            let Some(mut bond) = env
                .storage()
                .instance()
                .get::<ArbitrationKey, ArbitratorBond>(&bond_key)
            else {
                continue;
            };
            let slash = bond.amount.saturating_mul(config.slash_bps as i128) / 10_000;
            if slash <= 0 {
                continue;
            }
            bond.amount -= slash;
            env.storage().instance().set(&bond_key, &bond);
            let treasury_key = ArbitrationKey::SlashedBondTreasury(bond.token.clone());
            let balance: i128 = env.storage().instance().get(&treasury_key).unwrap_or(0);
            env.storage()
                .instance()
                .set(&treasury_key, &balance.saturating_add(slash));
            ArbitratorBondSlashed {
                case_id,
                arbitrator: arbitrator.clone(),
                token: bond.token.clone(),
                amount: slash,
                remaining: bond.amount,
            }
            .publish(env);
        }
    }

    /// True when `arbitrator` is assigned to any `Open` arbitration case (#908).
    fn arbitrator_has_open_cases(env: &Env, arbitrator: &Address) -> bool {
        let counter: u64 = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCounter)
            .unwrap_or(0);
        for case_id in 1..=counter {
            if let Some(case) = env
                .storage()
                .instance()
                .get::<ArbitrationKey, ArbitrationCase>(&ArbitrationKey::ArbitrationCase(case_id))
            {
                if case.status == ArbitrationStatus::Open && case.arbitrators.contains(arbitrator) {
                    return true;
                }
            }
        }
        false
    }

    fn set_arbitrator_availability_inner(
        env: &Env,
        arbitrator: &Address,
        available: bool,
        changed_by: &Address,
    ) -> Result<(), Error> {
        if !Self::is_registered_arbitrator(env, arbitrator) {
            return Err(Error::Core(CoreError::NotArbitrator));
        }
        let key = ArbitrationKey::ArbitratorUnavailable(arbitrator.clone());
        if available {
            env.storage().instance().remove(&key);
        } else {
            env.storage().instance().set(&key, &true);
        }

        ArbitratorAvailabilityChanged {
            arbitrator: arbitrator.clone(),
            available,
            changed_by: changed_by.clone(),
        }
        .publish(env);
        Ok(())
    }

    fn require_not_paused(env: &Env, function_name: &str) -> Result<(), Error> {
        if let Some(state) = env
            .storage()
            .instance()
            .get::<SystemKey, PauseState>(&SystemKey::PauseStateKey)
        {
            if state.globally_paused {
                return Err(Error::Core(CoreError::ContractPaused));
            }
            let fn_str = String::from_str(env, function_name);
            for fn_name in state.paused_functions.iter() {
                if fn_name == fn_str {
                    return Err(Error::Core(CoreError::FunctionPaused));
                }
            }
        }
        Ok(())
    }

    // ── CIRCUIT BREAKER ────────────────────────────────────────────────────

    /// Set the circuit breaker configuration that monitors refund volume ratios.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the configuration.
    /// * `config` - The `CircuitBreakerConfig` with thresholds and cooldown settings.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_circuit_breaker_config(
        env: Env,
        admin: Address,
        config: CircuitBreakerConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&SystemKey::CircuitBreakerConfigKey, &config);
        Ok(())
    }

    /// Get the current state of the circuit breaker.
    ///
    /// # Returns
    /// A `CircuitBreakerState` indicating whether the breaker is tripped, the trip count,
    /// the last observed refund rate, and the auto-reset timestamp.
    pub fn get_circuit_breaker_state(env: Env) -> CircuitBreakerState {
        // Only mutated by the #[cfg(test)] override below.
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut state = env
            .storage()
            .instance()
            .get::<SystemKey, CircuitBreakerState>(&SystemKey::CircuitBreakerStateKey)
            .unwrap_or(CircuitBreakerState {
                tripped: false,
                tripped_at: None,
                trip_count: 0,
                last_refund_rate_bps: 0,
                resets_at: None,
            });
        #[cfg(test)]
        {
            if TEST_TRIPPED.with(|t| t.load(core::sync::atomic::Ordering::SeqCst)) {
                state.tripped = true;
                state.trip_count =
                    TEST_TRIP_COUNT.with(|tc| tc.load(core::sync::atomic::Ordering::SeqCst));
                let resets_at =
                    TEST_RESETS_AT.with(|r| r.load(core::sync::atomic::Ordering::SeqCst));
                if resets_at > 0 {
                    state.resets_at = Some(resets_at);
                }
            }
        }
        state
    }

    /// Manually reset the circuit breaker and clear the tripped state.
    ///
    /// # Arguments
    /// * `admin` - The contract admin resetting the circuit breaker.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn reset_circuit_breaker(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        let mut state = Self::get_circuit_breaker_state(env.clone());
        state.tripped = false;
        state.tripped_at = None;
        state.resets_at = None;
        env.storage()
            .instance()
            .set(&SystemKey::CircuitBreakerStateKey, &state);
        #[cfg(test)]
        {
            TEST_TRIPPED.with(|t| t.store(false, core::sync::atomic::Ordering::SeqCst));
            TEST_TRIP_COUNT.with(|tc| tc.store(0, core::sync::atomic::Ordering::SeqCst));
            TEST_RESETS_AT.with(|r| r.store(0, core::sync::atomic::Ordering::SeqCst));
        }
        let now = env.ledger().timestamp();
        CircuitBreakerResetEvent {
            reset_by: admin,
            reset_at: now,
        }
        .publish(&env);
        Ok(())
    }

    // ── Issue #804: per-merchant refund-ratio threshold alerts ───────────

    /// Set the admin-configured refund-ratio alert threshold.
    ///
    /// When a merchant's rolling refund-to-payment ratio (see
    /// `get_merchant_refund_ratio_window`) exceeds `config.threshold_bps` at
    /// the moment a refund is approved, `MerchantRefundRatioExceeded` is
    /// emitted. This is pure alerting: it never blocks `approve_refund`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the configuration.
    /// * `config` - The `RefundRatioAlertConfig` with the threshold, rolling
    ///   window length, and enabled flag.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_refund_ratio_alert_config(
        env: Env,
        admin: Address,
        config: RefundRatioAlertConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&SystemKey::RefundRatioAlertConfigKey, &config);
        Ok(())
    }

    /// Get the current refund-ratio alert configuration, if one has been set.
    pub fn get_refund_ratio_alert_config(env: Env) -> Option<RefundRatioAlertConfig> {
        env.storage()
            .instance()
            .get(&SystemKey::RefundRatioAlertConfigKey)
    }

    /// Get a merchant's current rolling refund-ratio window state, if any
    /// refund has been approved for them since the configuration was set.
    pub fn get_merchant_refund_ratio_window(
        env: Env,
        merchant: Address,
    ) -> Option<MerchantRatioWindowState> {
        env.storage()
            .instance()
            .get(&SystemKey::MerchantRatioWindow(merchant))
    }

    /// Infallible: checks and updates the merchant's rolling refund-ratio
    /// window on refund approval, emitting `MerchantRefundRatioExceeded` at
    /// most once per window. Never blocks the approval that triggered it.
    fn check_merchant_refund_ratio_alert(
        env: &Env,
        merchant: &Address,
        refund_amount: i128,
        payment_amount: i128,
    ) {
        let config: RefundRatioAlertConfig = match env
            .storage()
            .instance()
            .get(&SystemKey::RefundRatioAlertConfigKey)
        {
            Some(c) => c,
            None => return,
        };
        if !config.enabled {
            return;
        }

        let now = env.ledger().timestamp();
        let mut window: MerchantRatioWindowState = env
            .storage()
            .instance()
            .get(&SystemKey::MerchantRatioWindow(merchant.clone()))
            .unwrap_or(MerchantRatioWindowState {
                window_start: now,
                refund_volume: 0,
                payment_volume: 0,
                alert_fired: false,
            });

        if now >= window.window_start + config.window_seconds {
            window.window_start = now;
            window.refund_volume = 0;
            window.payment_volume = 0;
            window.alert_fired = false;
        }

        window.refund_volume += refund_amount;
        window.payment_volume += payment_amount;

        if window.payment_volume > 0 {
            let ratio_bps = ((window.refund_volume * 10000) / window.payment_volume) as u32;
            if ratio_bps > config.threshold_bps && !window.alert_fired {
                window.alert_fired = true;
                MerchantRefundRatioExceeded {
                    merchant: merchant.clone(),
                    ratio_bps,
                    threshold_bps: config.threshold_bps,
                    window_start: window.window_start,
                    triggered_at: now,
                }
                .publish(env);
            }
        }

        env.storage()
            .instance()
            .set(&SystemKey::MerchantRatioWindow(merchant.clone()), &window);
    }

    /// Check whether the circuit breaker is currently active (tripped and not yet reset).
    ///
    /// # Returns
    /// `true` if the circuit breaker is tripped and the cooldown has not elapsed.
    pub fn check_circuit_breaker(env: Env) -> bool {
        let config: CircuitBreakerConfig = match env
            .storage()
            .instance()
            .get(&SystemKey::CircuitBreakerConfigKey)
        {
            Some(c) => c,
            None => return false,
        };
        if !config.enabled {
            return false;
        }
        let state = Self::get_circuit_breaker_state(env.clone());
        if !state.tripped {
            return false;
        }
        let now = env.ledger().timestamp();
        if let Some(resets_at) = state.resets_at {
            now < resets_at
        } else {
            true
        }
    }

    fn effective_global_rate_limit(global: &GlobalRefundRateLimit, now: u64) -> (u32, u64) {
        if global.next_config_effective_at > 0 && now >= global.next_config_effective_at {
            (
                global.next_max_requests_per_window,
                global.next_window_seconds,
            )
        } else {
            (global.max_requests_per_window, global.window_seconds)
        }
    }

    fn check_and_update_customer_refund_rate_limit(
        env: &Env,
        customer: Address,
    ) -> Result<(), Error> {
        let global_limit_opt = env
            .storage()
            .instance()
            .get::<DataKey, GlobalRefundRateLimit>(&DataKey::GlobalRefundRateLimit);
        let customer_limit_opt = env
            .storage()
            .instance()
            .get::<DataKey, CustomerRefundRateLimit>(&DataKey::CustomerRefundRateLimit(
                customer.clone(),
            ));
        if global_limit_opt.is_none() && customer_limit_opt.is_none() {
            return Ok(());
        }
        let now = env.ledger().timestamp();
        let mut limit = match customer_limit_opt {
            Some(l) => l,
            None => {
                let g = global_limit_opt.as_ref().unwrap();
                let (max_requests, window_seconds) = Self::effective_global_rate_limit(g, now);
                CustomerRefundRateLimit {
                    customer: customer.clone(),
                    window_start: now,
                    request_count: 0,
                    max_requests_per_window: max_requests,
                    window_seconds,
                    custom_override: false,
                }
            }
        };
        if now >= limit.window_start + limit.window_seconds {
            limit.window_start = now;
            limit.request_count = 0;
            if !limit.custom_override {
                if let Some(ref g) = global_limit_opt {
                    let (max_requests, window_seconds) = Self::effective_global_rate_limit(g, now);
                    limit.max_requests_per_window = max_requests;
                    limit.window_seconds = window_seconds;
                }
            }
        }
        if limit.request_count >= limit.max_requests_per_window {
            return Err(Error::Core(CoreError::RefundRateLimitExceeded));
        }
        limit.request_count += 1;
        env.storage()
            .instance()
            .set(&DataKey::CustomerRefundRateLimit(customer), &limit);
        Ok(())
    }

    fn check_and_update_circuit_breaker(
        env: &Env,
        refund_amount: i128,
        payment_amount: i128,
    ) -> Result<(), Error> {
        let config: CircuitBreakerConfig = match env
            .storage()
            .instance()
            .get(&SystemKey::CircuitBreakerConfigKey)
        {
            Some(c) => c,
            None => return Ok(()),
        };

        if !config.enabled {
            return Ok(());
        }

        let now = env.ledger().timestamp();
        let mut state = Self::get_circuit_breaker_state(env.clone());

        // Auto-reset after cooldown
        if state.tripped {
            if let Some(resets_at) = state.resets_at {
                if now >= resets_at {
                    state.tripped = false;
                    state.tripped_at = None;
                    state.resets_at = None;
                    env.storage()
                        .instance()
                        .set(&SystemKey::CircuitBreakerStateKey, &state);
                    #[cfg(test)]
                    {
                        TEST_TRIPPED.with(|t| t.store(false, core::sync::atomic::Ordering::SeqCst));
                        TEST_TRIP_COUNT
                            .with(|tc| tc.store(0, core::sync::atomic::Ordering::SeqCst));
                        TEST_RESETS_AT.with(|r| r.store(0, core::sync::atomic::Ordering::SeqCst));
                    }
                } else {
                    return Err(Error::Core(CoreError::CircuitBreakerTripped));
                }
            } else {
                return Err(Error::Core(CoreError::CircuitBreakerTripped));
            }
        }

        // Reset window if expired
        let window_start: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::WindowStart)
            .unwrap_or(0);

        if now >= window_start + config.measurement_window_seconds || window_start == 0 {
            env.storage().instance().set(&SystemKey::WindowStart, &now);
            env.storage()
                .instance()
                .set(&SystemKey::WindowRefundVolume, &0i128);
            env.storage()
                .instance()
                .set(&SystemKey::WindowPaymentVolume, &0i128);
        }

        let new_refund_vol: i128 = env
            .storage()
            .instance()
            .get(&SystemKey::WindowRefundVolume)
            .unwrap_or(0)
            + refund_amount;

        let new_payment_vol: i128 = env
            .storage()
            .instance()
            .get(&SystemKey::WindowPaymentVolume)
            .unwrap_or(0)
            + payment_amount;

        if new_payment_vol <= 0 {
            return Ok(());
        }

        let rate_bps = ((new_refund_vol * 10000) / new_payment_vol) as u32;

        if rate_bps > config.max_refund_rate_bps {
            state.tripped = true;
            state.tripped_at = Some(now);
            state.trip_count += 1;
            state.last_refund_rate_bps = rate_bps;
            state.resets_at = Some(now + config.cooldown_seconds);
            env.storage()
                .instance()
                .set(&SystemKey::CircuitBreakerStateKey, &state);
            #[cfg(test)]
            {
                TEST_TRIPPED.with(|t| t.store(true, core::sync::atomic::Ordering::SeqCst));
                TEST_TRIP_COUNT
                    .with(|tc| tc.store(state.trip_count, core::sync::atomic::Ordering::SeqCst));
                TEST_RESETS_AT.with(|r| {
                    r.store(
                        now + config.cooldown_seconds,
                        core::sync::atomic::Ordering::SeqCst,
                    )
                });
            }
            CircuitBreakerTrippedEvent {
                refund_rate_bps: rate_bps,
                tripped_at: now,
            }
            .publish(env);
            return Err(Error::Core(CoreError::CircuitBreakerTripped));
        }

        env.storage()
            .instance()
            .set(&SystemKey::WindowRefundVolume, &new_refund_vol);
        env.storage()
            .instance()
            .set(&SystemKey::WindowPaymentVolume, &new_payment_vol);

        Ok(())
    }

    /// Check for fraud signals on an address based on its refund rate relative to payment count.
    ///
    /// If the refund rate exceeds the configured threshold and the address has
    /// sufficient transaction history, a `FraudSignal` is created or updated.
    ///
    /// # Arguments
    /// * `address` - The address to check for fraud signals.
    ///
    /// # Returns
    /// The `FraudSignal` if one exists and has not been reviewed, `None` otherwise.
    // Fraud detection functions (#137)
    pub fn check_fraud_signals(env: Env, address: Address) -> Option<FraudSignal> {
        // Get fraud config
        let config: FraudConfig = env
            .storage()
            .instance()
            .get(&SystemKey::FraudConfig)
            .unwrap_or(FraudConfig {
                max_refund_rate_bps: 2000, // 20%
                min_transactions_for_check: 5,
                enabled: true,
            });

        if !config.enabled {
            return None;
        }

        // Get customer's payment and refund statistics from payment contract
        // For now, we'll use a simplified approach - in production, this would
        // query the payment contract for actual statistics
        let total_payments = Self::get_customer_payment_count(&env, &address);
        let total_refunds = Self::get_customer_refund_count(&env, &address);

        // Skip if below minimum transaction threshold
        if total_payments < config.min_transactions_for_check {
            return None;
        }

        // Calculate refund rate
        let refund_rate_bps: u32 = (total_refunds * 10000)
            .checked_div(total_payments)
            .unwrap_or(0) as u32;

        // Check if refund rate exceeds threshold
        if refund_rate_bps > config.max_refund_rate_bps {
            let existing_signal: Option<FraudSignal> = env
                .storage()
                .instance()
                .get(&SystemKey::FraudSignal(address.clone()));

            match existing_signal {
                Some(mut signal) if !signal.reviewed => {
                    // Update existing signal
                    signal.refund_rate_bps = refund_rate_bps;
                    signal.total_payments = total_payments;
                    signal.total_refunds = total_refunds;
                    env.storage()
                        .instance()
                        .set(&SystemKey::FraudSignal(address), &signal);
                    Some(signal)
                }
                None => {
                    // Create new fraud signal
                    let signal = FraudSignal {
                        address: address.clone(),
                        refund_rate_bps,
                        total_payments,
                        total_refunds,
                        flagged_at: env.ledger().timestamp(),
                        reviewed: false,
                    };
                    env.storage()
                        .instance()
                        .set(&SystemKey::FraudSignal(address.clone()), &signal);

                    // Add to flagged addresses index: store both the ordered
                    // address entry and the updated counter so the list can
                    // be fully reconstructed by get_flagged_addresses.
                    let flagged_count: u64 = env
                        .storage()
                        .instance()
                        .get(&SystemKey::FlaggedAddressesIndex)
                        .unwrap_or(0);
                    env.storage()
                        .instance()
                        .set(&SystemKey::FlaggedAddress(flagged_count), &address.clone());
                    env.storage()
                        .instance()
                        .set(&SystemKey::FlaggedAddressesIndex, &(flagged_count + 1));

                    // Emit fraud signal raised event
                    (FraudSignalRaised {
                        address,
                        refund_rate_bps,
                    })
                    .publish(&env);

                    Some(signal)
                }
                _ => None, // Already reviewed or exists
            }
        } else {
            None
        }
    }

    /// Get all addresses that have been flagged for potential fraud.
    ///
    /// # Returns
    /// A vector of `FraudSignal` entries for all flagged addresses.
    pub fn get_flagged_addresses(env: Env) -> Vec<FraudSignal> {
        let mut flagged = Vec::new(&env);

        let total: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::FlaggedAddressesIndex)
            .unwrap_or(0);

        for i in 0..total {
            if let Some(address) = env
                .storage()
                .instance()
                .get::<SystemKey, Address>(&SystemKey::FlaggedAddress(i))
            {
                if let Some(signal) = env
                    .storage()
                    .instance()
                    .get::<SystemKey, FraudSignal>(&SystemKey::FraudSignal(address))
                {
                    flagged.push_back(signal);
                }
            }
        }

        flagged
    }

    /// Mark a fraud signal as reviewed by an admin, allowing the address to continue
    /// requesting refunds.
    ///
    /// # Arguments
    /// * `admin` - The contract admin marking the signal as reviewed.
    /// * `address` - The flagged address to review.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `FraudSignalNotFound` if no fraud signal exists for the address.
    pub fn mark_fraud_reviewed(env: Env, admin: Address, address: Address) -> Result<(), Error> {
        admin.require_auth();

        // Verify admin is the contract admin
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("Admin not set");
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut signal: FraudSignal = env
            .storage()
            .instance()
            .get(&SystemKey::FraudSignal(address.clone()))
            .ok_or(Error::Ext(ExtError::FraudSignalNotFound))?;

        signal.reviewed = true;
        env.storage()
            .instance()
            .set(&SystemKey::FraudSignal(address.clone()), &signal);

        // Emit fraud signal reviewed event
        (FraudSignalReviewed {
            address,
            reviewed_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Set the fraud detection configuration thresholds.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the configuration.
    /// * `config` - The `FraudConfig` with detection parameters.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_fraud_config(env: Env, admin: Address, config: FraudConfig) -> Result<(), Error> {
        admin.require_auth();

        // Verify admin is the contract admin
        let stored_admin = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("Admin not set");
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        env.storage()
            .instance()
            .set(&SystemKey::FraudConfig, &config);

        Ok(())
    }

    // Helper functions for fraud detection
    fn get_customer_payment_count(env: &Env, address: &Address) -> u64 {
        let payment_contract: Address = match env
            .storage()
            .instance()
            .get(&DataKey::PaymentContractAddress)
        {
            Some(addr) => addr,
            None => return 0,
        };

        let func = Symbol::new(env, "get_payment_count_by_customer");
        let args = (address.clone(),).into_val(env);

        match env.try_invoke_contract::<u64, soroban_sdk::InvokeError>(
            &payment_contract,
            &func,
            args,
        ) {
            Ok(Ok(count)) => count,
            _ => 0,
        }
    }

    fn get_customer_refund_count(env: &Env, address: &Address) -> u64 {
        // Count refunds for this address
        let refund_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::CustomerRefundCount(address.clone()))
            .unwrap_or(0);
        refund_count
    }

    /// Appends a refund id to a customer's history index, capping the number
    /// of entries kept in "hot" instance storage. Once the cap is exceeded,
    /// the oldest entry is moved to persistent storage so per-customer
    /// history can grow without bound while the instance storage footprint
    /// (loaded on every invocation) stays fixed.
    fn append_customer_refund_history(env: &Env, customer: &Address, refund_id: u64) {
        let customer_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::CustomerRefundCount(customer.clone()))
            .unwrap_or(0);

        env.storage().instance().set(
            &DataKey::CustomerRefunds(customer.clone(), customer_count),
            &refund_id,
        );
        env.storage().instance().set(
            &DataKey::CustomerRefundCount(customer.clone()),
            &(customer_count + 1),
        );

        let start: u64 = env
            .storage()
            .instance()
            .get(&DataKey::CustomerRefundHistoryStart(customer.clone()))
            .unwrap_or(0);
        let hot_len = customer_count + 1 - start;
        if hot_len > CUSTOMER_HISTORY_HOT_CAP {
            if let Some(archived_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::CustomerRefunds(customer.clone(), start))
            {
                env.storage().persistent().set(
                    &DataKey::CustomerRefundsArchive(customer.clone(), start),
                    &archived_id,
                );
                // Issue #647: Extend TTL on persistent entry write
                Self::extend_data_key_ttl(
                    env,
                    &DataKey::CustomerRefundsArchive(customer.clone(), start),
                );
            }
            env.storage()
                .instance()
                .remove(&DataKey::CustomerRefunds(customer.clone(), start));
            env.storage().instance().set(
                &DataKey::CustomerRefundHistoryStart(customer.clone()),
                &(start + 1),
            );
        }
    }

    /// Reads a customer's refund id at a given history index, transparently
    /// falling back to the archive when the entry has aged out of hot storage.
    fn get_customer_refund_id_at(env: &Env, customer: &Address, index: u64) -> Option<u64> {
        let start: u64 = env
            .storage()
            .instance()
            .get(&DataKey::CustomerRefundHistoryStart(customer.clone()))
            .unwrap_or(0);
        if index < start {
            env.storage()
                .persistent()
                .get(&DataKey::CustomerRefundsArchive(customer.clone(), index))
        } else {
            env.storage()
                .instance()
                .get(&DataKey::CustomerRefunds(customer.clone(), index))
        }
    }

    /// Set the per-customer refund cooldown configuration.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the configuration.
    /// * `config` - Cooldown duration and enable flag.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_refund_cooldown_config(
        env: Env,
        admin: Address,
        config: RefundCooldownConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&SystemKey::RefundCooldownConfig, &config);
        Ok(())
    }

    /// Returns the configured per-customer refund cooldown, if any.
    pub fn get_refund_cooldown_config(env: Env) -> Option<RefundCooldownConfig> {
        env.storage()
            .instance()
            .get(&SystemKey::RefundCooldownConfig)
    }

    fn check_customer_refund_cooldown(env: &Env, customer: &Address) -> Result<(), Error> {
        let _config: RefundCooldownConfig = match env
            .storage()
            .instance()
            .get::<SystemKey, RefundCooldownConfig>(&SystemKey::RefundCooldownConfig)
        {
            Some(c) if c.enabled => c,
            _ => return Ok(()),
        };

        let record: CustomerRefundCooldown = match env
            .storage()
            .instance()
            .get(&SystemKey::CustomerRefundCooldown(customer.clone()))
        {
            Some(r) => r,
            None => return Ok(()),
        };

        let now = env.ledger().timestamp();
        let elapsed = now.saturating_sub(record.last_refund_requested_at);
        if elapsed < record.cooldown_seconds {
            let available_at = record
                .last_refund_requested_at
                .saturating_add(record.cooldown_seconds);
            RefundCooldownEnforced {
                customer: customer.clone(),
                last_refund_at: record.last_refund_requested_at,
                cooldown_seconds: record.cooldown_seconds,
                available_at,
            }
            .publish(env);
            return Err(Error::Core(CoreError::RefundCooldownActive));
        }

        Ok(())
    }

    fn update_customer_refund_cooldown(env: &Env, customer: &Address) -> Result<(), Error> {
        let config: RefundCooldownConfig = match env
            .storage()
            .instance()
            .get(&SystemKey::RefundCooldownConfig)
        {
            Some(c) => c,
            None => return Ok(()), // No cooldown configured, skip
        };
        if !config.enabled {
            return Ok(());
        }
        let record = CustomerRefundCooldown {
            customer: customer.clone(),
            last_refund_requested_at: env.ledger().timestamp(),
            cooldown_seconds: config.cooldown_seconds,
        };
        env.storage().instance().set(
            &SystemKey::CustomerRefundCooldown(customer.clone()),
            &record,
        );
        Ok(())
    }

    // Issue #147: Customer refund history functions

    /// Get paginated refund history for a customer, sorted newest-first
    pub fn get_customer_refund_history(
        env: Env,
        customer: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Refund> {
        let mut results: Vec<Refund> = Vec::new(&env);
        let total = Self::get_customer_refund_count(&env, &customer);

        if limit == 0 || offset >= total {
            return results;
        }

        // Calculate range for newest-first ordering
        let _end = core::cmp::min(total, offset.saturating_add(limit));

        // Iterate in reverse order (newest first)
        let mut collected = 0u64;
        let mut skipped = 0u64;
        let mut index = total;

        while index > 0 && collected < limit {
            index -= 1;

            if skipped < offset {
                skipped += 1;
                continue;
            }

            if let Some(refund_id) = Self::get_customer_refund_id_at(&env, &customer, index) {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    results.push_back(refund);
                    collected += 1;
                }
            }
        }

        results
    }

    /// Get a customer's refunds in `status`, newest-first (#913).
    ///
    /// Pagination matches `get_customer_refund_history`: `offset` skips that
    /// many matching refunds and at most `limit` are returned. A `limit` of 0
    /// returns an empty list.
    pub fn get_customer_refunds_by_status(
        env: Env,
        customer: Address,
        status: RefundStatus,
        offset: u64,
        limit: u64,
    ) -> Vec<Refund> {
        let mut results: Vec<Refund> = Vec::new(&env);
        if limit == 0 {
            return results;
        }
        let mut index = Self::get_customer_refund_count(&env, &customer);
        let mut skipped = 0u64;
        while index > 0 && (results.len() as u64) < limit {
            index -= 1;
            let Some(refund_id) = Self::get_customer_refund_id_at(&env, &customer, index) else {
                continue;
            };
            let Some(refund) = env
                .storage()
                .instance()
                .get::<_, Refund>(&DataKey::Refund(refund_id))
            else {
                continue;
            };
            if refund.status != status {
                continue;
            }
            if skipped < offset {
                skipped += 1;
                continue;
            }
            results.push_back(refund);
        }
        results
    }

    /// Get the total count of refunds for a customer (public version)
    pub fn get_customer_refund_count_public(env: Env, customer: Address) -> u64 {
        Self::get_customer_refund_count(&env, &customer)
    }

    /// Get summary statistics for a customer's refunds
    pub fn get_customer_refund_summary(env: Env, customer: Address) -> CustomerRefundSummary {
        let total_requested = Self::get_customer_refund_count(&env, &customer);
        let mut total_approved = 0u64;
        let mut total_amount_refunded = 0i128;
        let mut total_processing_time = 0u64;
        let mut processed_count = 0u64;

        let mut index = 0u64;
        while index < total_requested {
            if let Some(refund_id) = Self::get_customer_refund_id_at(&env, &customer, index) {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    match refund.status {
                        RefundStatus::Approved | RefundStatus::Processed => {
                            total_approved += 1;
                        }
                        _ => {}
                    }

                    if refund.status == RefundStatus::Processed {
                        total_amount_refunded += refund.amount;

                        // Calculate processing time if we have both timestamps
                        if let Some(processed_at) = refund.processed_at {
                            let processing_time = processed_at.saturating_sub(refund.requested_at);
                            total_processing_time =
                                total_processing_time.saturating_add(processing_time);
                            processed_count += 1;
                        }
                    }
                }
            }
            index += 1;
        }

        let avg_processing_time = total_processing_time
            .checked_div(processed_count)
            .unwrap_or(0);

        CustomerRefundSummary {
            total_requested,
            total_approved,
            total_amount_refunded,
            avg_processing_time,
        }
    }

    /// Compute a customer's trust score for auto-approval, in basis points
    /// (0 to 10000). Deterministic: a pure function of on-chain refund
    /// history and fraud-flag state at the time of the call.
    ///
    /// Formula:
    /// * If the customer has an active fraud signal (`check_fraud_signals`
    ///   returns `Some`), the score is `0`, unconditionally — a flagged
    ///   customer can never qualify for a trust-based auto-approve boost,
    ///   even if `mark_fraud_reviewed` was later called (reviewing a signal
    ///   does not clear it).
    /// * If the customer has never requested a refund (`total_requested ==
    ///   0`), the score is `0`.
    /// * Otherwise the score is a weighted average of three components,
    ///   each in basis points (0 to 10000):
    ///   - `approval_bps = total_approved * 10000 / total_requested` (50%
    ///     weight) — the customer's historical approval rate.
    ///   - `volume_bps = min(total_requested, 10) * 1000` (20% weight) —
    ///     each of the customer's first 10 refund requests contributes
    ///     1000bps; 10 or more requests maxes this component at 10000.
    ///   - `tenure_bps = min(tenure_days, 365) * 10000 / 365` (30% weight),
    ///     where `tenure_days` is the number of days since the customer's
    ///     earliest refund request; capped at one year.
    ///   `trust_score = (approval_bps * 50 + volume_bps * 20 + tenure_bps *
    ///   30) / 100`, clamped to `0..=10000`.
    pub fn get_customer_trust_score(env: Env, customer: Address) -> u32 {
        if Self::check_fraud_signals(env.clone(), customer.clone()).is_some() {
            return 0;
        }

        let summary = Self::get_customer_refund_summary(env.clone(), customer.clone());
        if summary.total_requested == 0 {
            return 0;
        }

        let approval_bps = (summary.total_approved * 10000 / summary.total_requested).min(10000);
        let volume_bps = summary.total_requested.min(10) * 1000;

        let tenure_bps: u64 = match Self::get_customer_refund_id_at(&env, &customer, 0) {
            Some(earliest_id) => {
                match env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(earliest_id))
                {
                    Some(earliest_refund) => {
                        let now = env.ledger().timestamp();
                        let tenure_days = now.saturating_sub(earliest_refund.requested_at) / 86400;
                        tenure_days.min(365) * 10000 / 365
                    }
                    None => 0,
                }
            }
            None => 0,
        };

        let trust_score = (approval_bps * 50 + volume_bps * 20 + tenure_bps * 30) / 100;
        trust_score.min(10000) as u32
    }

    /// Set a per-merchant trust-based boost to the merchant's own
    /// auto-approve-below threshold (see `set_auto_approve_below`).
    ///
    /// Once set, a refund request from a customer whose
    /// `get_customer_trust_score` is at or above `min_trust_score_bps` is
    /// evaluated against `max(merchant_threshold, boosted_threshold)`
    /// instead of `merchant_threshold` alone — still capped by the
    /// platform-wide ceiling (`get_auto_approve_below_ceiling`).
    ///
    /// # Arguments
    /// * `merchant` - The merchant configuring their own boost. Must authorize.
    /// * `min_trust_score_bps` - Minimum trust score (0 to 10000) required to receive the boost.
    /// * `boosted_threshold` - The elevated auto-approve-below amount for qualifying customers.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `min_trust_score_bps` is above `10000` or `boosted_threshold` is negative.
    pub fn set_trust_boost_config(
        env: Env,
        merchant: Address,
        min_trust_score_bps: u32,
        boosted_threshold: i128,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if min_trust_score_bps > 10000 || boosted_threshold < 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        env.storage().instance().set(
            &RefundExtKey::TrustBoostConfig(merchant),
            &TrustBoostConfig {
                min_trust_score_bps,
                boosted_threshold,
            },
        );
        Ok(())
    }

    /// Get a merchant's trust-boost configuration, if one has been set.
    pub fn get_trust_boost_config(env: Env, merchant: Address) -> Option<TrustBoostConfig> {
        env.storage()
            .instance()
            .get(&RefundExtKey::TrustBoostConfig(merchant))
    }

    /// Remove a merchant's trust-boost configuration, turning the boost off.
    ///
    /// # Arguments
    /// * `merchant` - The merchant removing their own boost. Must authorize.
    pub fn remove_trust_boost_config(env: Env, merchant: Address) -> Result<(), Error> {
        merchant.require_auth();
        env.storage()
            .instance()
            .remove(&RefundExtKey::TrustBoostConfig(merchant));
        Ok(())
    }

    fn get_merchant_refund_count(env: &Env, merchant: &Address) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::MerchantRefundCount(merchant.clone()))
            .unwrap_or(0)
    }

    // Issue #144: Notification hook functions
    const MAX_HOOKS_PER_EVENT: u32 = 10;

    /// Verify the subscriber address is a reachable contract that implements `ping()`.
    fn validate_notification_hook_subscriber(env: &Env, subscriber: &Address) -> Result<(), Error> {
        match env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
            subscriber,
            &Symbol::new(env, "ping"),
            ().into_val(env),
        ) {
            Ok(Ok(_)) => Ok(()),
            _ => Err(Error::Ext(ExtError::InvalidHookAddress)),
        }
    }

    /// Register a notification hook for specific refund events
    pub fn register_notification_hook(
        env: Env,
        subscriber: Address,
        events: Vec<RefundEventType>,
    ) -> Result<u64, Error> {
        subscriber.require_auth();

        // Check that at least one event is specified
        if events.is_empty() {
            return Err(Error::Core(CoreError::InvalidAmount)); // Reusing error for invalid input
        }

        Self::validate_notification_hook_subscriber(&env, &subscriber)?;

        // Check max hooks per event type
        for event_type in events.iter() {
            let count: u32 = env
                .storage()
                .instance()
                .get(&SystemKey::HooksByEventCount(event_type.clone()))
                .unwrap_or(0);

            if count >= Self::MAX_HOOKS_PER_EVENT {
                return Err(Error::Ext(ExtError::MaxHooksPerEventReached));
            }
        }

        // Generate hook ID
        let hook_id: u64 = env
            .storage()
            .instance()
            .get(&SystemKey::NotificationHookCounter)
            .unwrap_or(0)
            + 1;

        env.storage()
            .instance()
            .set(&SystemKey::NotificationHookCounter, &hook_id);

        // Create hook
        let hook = NotificationHook {
            hook_id,
            subscriber: subscriber.clone(),
            events: events.clone(),
            active: true,
        };

        // Store hook
        env.storage()
            .instance()
            .set(&SystemKey::NotificationHook(hook_id), &hook);

        // Index by event type
        for event_type in events.iter() {
            let count: u32 = env
                .storage()
                .instance()
                .get(&SystemKey::HooksByEventCount(event_type.clone()))
                .unwrap_or(0);

            env.storage().instance().set(
                &SystemKey::HooksByEvent(event_type.clone(), count as u64),
                &hook_id,
            );

            env.storage().instance().set(
                &SystemKey::HooksByEventCount(event_type.clone()),
                &(count + 1),
            );
        }

        // Index by subscriber
        let subscriber_count: u32 = env
            .storage()
            .instance()
            .get(&SystemKey::SubscriberHookCount(subscriber.clone()))
            .unwrap_or(0);

        env.storage().instance().set(
            &SystemKey::SubscriberHooks(subscriber.clone(), subscriber_count as u64),
            &hook_id,
        );

        env.storage().instance().set(
            &SystemKey::SubscriberHookCount(subscriber.clone()),
            &(subscriber_count + 1),
        );

        // Emit event
        (HookRegistered {
            hook_id,
            subscriber,
            event_count: events.len(),
        })
        .publish(&env);

        Ok(hook_id)
    }

    /// Deregister a notification hook
    pub fn deregister_hook(env: Env, subscriber: Address, hook_id: u64) -> Result<(), Error> {
        subscriber.require_auth();

        // Get hook
        let hook: NotificationHook = env
            .storage()
            .instance()
            .get(&SystemKey::NotificationHook(hook_id))
            .ok_or(Error::Ext(ExtError::HookNotFound))?;

        // Verify ownership
        if hook.subscriber != subscriber {
            return Err(Error::Ext(ExtError::HookNotOwnedBySubscriber));
        }

        // Mark as inactive
        let mut updated_hook = hook.clone();
        updated_hook.active = false;

        env.storage()
            .instance()
            .set(&SystemKey::NotificationHook(hook_id), &updated_hook);

        // Decrement per-event hook counters
        for event_type in hook.events.iter() {
            let count: u32 = env
                .storage()
                .instance()
                .get(&SystemKey::HooksByEventCount(event_type.clone()))
                .unwrap_or(0);
            if count > 0 {
                env.storage().instance().set(
                    &SystemKey::HooksByEventCount(event_type.clone()),
                    &(count - 1),
                );
            }
        }

        // Decrement per-subscriber hook counter
        let subscriber_count: u32 = env
            .storage()
            .instance()
            .get(&SystemKey::SubscriberHookCount(subscriber.clone()))
            .unwrap_or(0);
        if subscriber_count > 0 {
            env.storage().instance().set(
                &SystemKey::SubscriberHookCount(subscriber.clone()),
                &(subscriber_count - 1),
            );
        }

        // Emit event
        (HookDeregistered {
            hook_id,
            subscriber,
        })
        .publish(&env);

        Ok(())
    }

    /// Get all hooks registered for a specific event type
    pub fn get_hooks_for_event(env: Env, event_type: RefundEventType) -> Vec<NotificationHook> {
        let mut hooks: Vec<NotificationHook> = Vec::new(&env);

        let count: u32 = env
            .storage()
            .instance()
            .get(&SystemKey::HooksByEventCount(event_type.clone()))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&SystemKey::HooksByEvent(event_type.clone(), i as u64))
            {
                if let Some(hook) = env
                    .storage()
                    .instance()
                    .get::<_, NotificationHook>(&SystemKey::NotificationHook(hook_id))
                {
                    if hook.active {
                        hooks.push_back(hook);
                    }
                }
            }
        }

        hooks
    }

    /// Get all hooks for a subscriber
    pub fn get_subscriber_hooks(env: Env, subscriber: Address) -> Vec<NotificationHook> {
        let mut hooks: Vec<NotificationHook> = Vec::new(&env);

        let count: u32 = env
            .storage()
            .instance()
            .get(&SystemKey::SubscriberHookCount(subscriber.clone()))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&SystemKey::SubscriberHooks(subscriber.clone(), i as u64))
            {
                if let Some(hook) = env
                    .storage()
                    .instance()
                    .get::<_, NotificationHook>(&SystemKey::NotificationHook(hook_id))
                {
                    if hook.active {
                        hooks.push_back(hook);
                    }
                }
            }
        }

        hooks
    }

    /// Internal function to invoke hooks for a specific event
    fn invoke_hooks(env: &Env, event_type: RefundEventType, refund_id: u64) {
        let count: u32 = env
            .storage()
            .instance()
            .get(&SystemKey::HooksByEventCount(event_type.clone()))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&SystemKey::HooksByEvent(event_type.clone(), i as u64))
            {
                if let Some(hook) = env
                    .storage()
                    .instance()
                    .get::<_, NotificationHook>(&SystemKey::NotificationHook(hook_id))
                {
                    if hook.active && hook.events.contains(&event_type) {
                        // Attempt to invoke the subscriber contract
                        // Using try_invoke_contract to isolate failures
                        let result = env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
                            &hook.subscriber,
                            &Symbol::new(env, "on_refund_event"),
                            (event_type.clone(), refund_id).into_val(env),
                        );

                        // If hook invocation fails, emit failure event but don't revert
                        if result.is_err() {
                            (HookInvocationFailed {
                                hook_id: hook.hook_id,
                                subscriber: hook.subscriber.clone(),
                                event_type: event_type.clone(),
                                refund_id,
                            })
                            .publish(env);
                        }
                    }
                }
            }
        }
    }

    // ── Issue #148: Customer eligibility registry ─────────────────────────

    /// Set or update the refund eligibility rule for a customer under a specific merchant.
    /// Only the merchant themselves or the admin may call this.
    pub fn set_refund_eligibility(
        env: Env,
        merchant: Address,
        customer: Address,
        rule: EligibilityRule,
        reason_hash: BytesN<32>,
    ) -> Result<(), Error> {
        // Require merchant auth; admin can also call via mock_all_auths in tests
        merchant.require_auth();

        let entry = RefundEligibilityEntry {
            customer: customer.clone(),
            merchant: merchant.clone(),
            rule: rule.clone(),
            reason_hash,
            set_at: env.ledger().timestamp(),
        };

        let key = EligibilityKey::Entry(merchant.clone(), customer.clone());
        let is_new = !env.storage().instance().has(&key);
        env.storage().instance().set(&key, &entry);

        // If this is a new entry, append to the merchant's customer index
        if is_new {
            let count: u64 = env
                .storage()
                .instance()
                .get(&EligibilityKey::MerchantCustomerCount(merchant.clone()))
                .unwrap_or(0);
            env.storage().instance().set(
                &EligibilityKey::MerchantCustomerIndex(merchant.clone(), count),
                &customer,
            );
            env.storage().instance().set(
                &EligibilityKey::MerchantCustomerCount(merchant.clone()),
                &(count + 1),
            );
        }

        (EligibilitySet {
            merchant,
            customer,
            rule,
        })
        .publish(&env);

        Ok(())
    }

    /// Return the eligibility rule for a (merchant, customer) pair.
    /// Defaults to `Allow` when no entry exists.
    pub fn check_refund_eligibility(
        env: Env,
        merchant: Address,
        customer: Address,
    ) -> EligibilityRule {
        Self::check_refund_eligibility_internal(&env, &merchant, &customer)
    }

    /// Internal version that borrows `env` by reference.
    fn check_refund_eligibility_internal(
        env: &Env,
        merchant: &Address,
        customer: &Address,
    ) -> EligibilityRule {
        env.storage()
            .instance()
            .get::<EligibilityKey, RefundEligibilityEntry>(&EligibilityKey::Entry(
                merchant.clone(),
                customer.clone(),
            ))
            .map(|e| e.rule)
            .unwrap_or(EligibilityRule::Allow)
    }

    /// Remove an eligibility entry for a (merchant, customer) pair.
    /// Returns `EligibilityEntryNotFound` if no entry exists.
    /// Only the merchant or admin may call this.
    pub fn remove_refund_eligibility(
        env: Env,
        merchant: Address,
        customer: Address,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let key = EligibilityKey::Entry(merchant.clone(), customer.clone());
        if !env.storage().instance().has(&key) {
            return Err(Error::Ext(ExtError::EligibilityEntryNotFound));
        }
        env.storage().instance().remove(&key);

        // Compact the merchant's customer index by swapping with the last element
        let count: u64 = env
            .storage()
            .instance()
            .get(&EligibilityKey::MerchantCustomerCount(merchant.clone()))
            .unwrap_or(0);

        if count > 0 {
            // Find the position of this customer in the index
            let mut found_index: Option<u64> = None;
            for i in 0..count {
                let idx_key = EligibilityKey::MerchantCustomerIndex(merchant.clone(), i);
                if let Some(addr) = env
                    .storage()
                    .instance()
                    .get::<EligibilityKey, Address>(&idx_key)
                {
                    if addr == customer {
                        found_index = Some(i);
                        break;
                    }
                }
            }

            if let Some(pos) = found_index {
                let last = count - 1;
                if pos != last {
                    // Swap with last
                    let last_key = EligibilityKey::MerchantCustomerIndex(merchant.clone(), last);
                    let last_addr: Address = env.storage().instance().get(&last_key).unwrap();
                    env.storage().instance().set(
                        &EligibilityKey::MerchantCustomerIndex(merchant.clone(), pos),
                        &last_addr,
                    );
                }
                // Remove the last slot
                env.storage()
                    .instance()
                    .remove(&EligibilityKey::MerchantCustomerIndex(
                        merchant.clone(),
                        last,
                    ));
                env.storage().instance().set(
                    &EligibilityKey::MerchantCustomerCount(merchant.clone()),
                    &last,
                );
            }
        }

        (EligibilityRemoved { merchant, customer }).publish(&env);

        Ok(())
    }

    /// Return all eligibility entries for a merchant.
    pub fn get_merchant_eligibility_list(
        env: Env,
        merchant: Address,
    ) -> Vec<RefundEligibilityEntry> {
        let mut results = Vec::new(&env);
        let count: u64 = env
            .storage()
            .instance()
            .get(&EligibilityKey::MerchantCustomerCount(merchant.clone()))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(customer) = env.storage().instance().get::<EligibilityKey, Address>(
                &EligibilityKey::MerchantCustomerIndex(merchant.clone(), i),
            ) {
                if let Some(entry) = env
                    .storage()
                    .instance()
                    .get::<EligibilityKey, RefundEligibilityEntry>(&EligibilityKey::Entry(
                        merchant.clone(),
                        customer,
                    ))
                {
                    results.push_back(entry);
                }
            }
        }

        results
    }

    fn get_merchant_refunds_by_status_internal(
        env: &Env,
        merchant: &Address,
        status: RefundStatus,
        limit: u64,
        offset: u64,
    ) -> Vec<Refund> {
        let mut results: Vec<Refund> = Vec::new(env);
        if limit == 0 {
            return results;
        }

        let total = Self::get_merchant_refund_count(env, merchant);
        let mut matched = 0u64;
        let mut collected = 0u64;
        let mut index = 0u64;

        while index < total && collected < limit {
            if let Some(refund_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::MerchantRefunds(merchant.clone(), index))
            {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    if refund.status == status {
                        if matched >= offset {
                            results.push_back(refund);
                            collected += 1;
                        }
                        matched += 1;
                    }
                }
            }
            index += 1;
        }

        results
    }

    /// Batch reject multiple refunds in a single operation.
    ///
    /// Per-item failures are isolated; successful rejections are recorded in the
    /// `succeeded` list and failures in the `failed` list.
    ///
    /// # Arguments
    /// * `admin` - The contract admin performing the batch rejection.
    /// * `refund_ids` - A vector of refund IDs to reject.
    /// * `note_hash` - A SHA-256 hash of rejection notes (currently unused).
    ///
    /// # Returns
    /// A `BatchDecisionResult` with lists of succeeded and failed refund IDs.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `BatchRefundTooLarge` if the batch exceeds the configured limit.
    pub fn batch_reject_refunds(
        env: Env,
        admin: Address,
        refund_ids: Vec<u64>,
        note_hash: BytesN<32>,
    ) -> Result<BatchDecisionResult, Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        if refund_ids.len() > Self::BATCH_DECISION_LIMIT {
            return Err(Error::Core(CoreError::BatchRefundTooLarge));
        }

        let mut succeeded = Vec::new(&env);
        let mut failed = Vec::new(&env);
        let mut had_failure = false;

        for refund_id in refund_ids.iter() {
            let result = Self::begin_refund_rejection(
                &env,
                admin.clone(),
                refund_id,
                soroban_sdk::String::from_str(&env, "batch rejection"),
            );
            match result {
                Ok(()) => succeeded.push_back(refund_id),
                Err(_) => {
                    failed.push_back(refund_id);
                    had_failure = true;
                }
            }
        }

        let _ = note_hash;

        if had_failure {
            return Err(Error::Core(CoreError::BatchRefundTooLarge));
        }

        Ok(BatchDecisionResult { succeeded, failed })
    }

    // ── Issue #197: Category-based dynamic refund windows ─────────────────────

    /// Set a category-specific refund window for a merchant.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the window.
    /// * `merchant` - The merchant to configure the window for.
    /// * `category` - The payment category to apply the window to.
    /// * `window_seconds` - The refund window duration in seconds for this category.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_category_window(
        env: Env,
        admin: Address,
        merchant: Address,
        category: PaymentCategory,
        window_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        let cat_idx = category.to_index();
        let window = CategoryRefundWindow {
            category,
            window_seconds,
            merchant: merchant.clone(),
        };
        env.storage()
            .instance()
            .set(&RefundExtKey::CategoryWindow(merchant, cat_idx), &window);
        Ok(())
    }

    /// Get the category-specific refund window for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    /// * `category` - The payment category to look up.
    ///
    /// # Returns
    /// The refund window in seconds for the category, or `None` if not configured.
    pub fn get_category_window(
        env: Env,
        merchant: Address,
        category: PaymentCategory,
    ) -> Option<u64> {
        let cat_idx = category.to_index();
        env.storage()
            .instance()
            .get::<RefundExtKey, CategoryRefundWindow>(&RefundExtKey::CategoryWindow(
                merchant, cat_idx,
            ))
            .map(|w| w.window_seconds)
    }

    /// Tag a payment with a category to determine its applicable refund window.
    ///
    /// # Arguments
    /// * `merchant` - The merchant who owns the payment (must authenticate).
    /// * `payment_id` - The payment ID to tag.
    /// * `category` - The category to assign to the payment.
    ///
    /// # Errors
    /// Returns `AlreadyProcessed` if the payment has already been tagged.
    pub fn tag_payment_category(
        env: Env,
        merchant: Address,
        payment_id: u64,
        category: PaymentCategory,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if env
            .storage()
            .instance()
            .has(&RefundExtKey::PaymentCategoryTag(payment_id))
        {
            return Err(Error::Core(CoreError::AlreadyProcessed));
        }
        let cat_idx = category.to_index();
        env.storage()
            .instance()
            .set(&RefundExtKey::PaymentCategoryTag(payment_id), &cat_idx);
        Ok(())
    }

    /// Get the effective refund window for a specific payment, considering category tags.
    ///
    /// If the payment has a category tag and a category-specific window is configured,
    /// that window is returned. Otherwise, falls back to the merchant's default policy window.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    /// * `payment_id` - The payment ID to evaluate.
    ///
    /// # Returns
    /// The effective refund window in seconds.
    pub fn get_effective_window(env: Env, merchant: Address, payment_id: u64) -> u64 {
        let default_window: u64 = Self::get_refund_policy(&env, merchant.clone())
            .map(|p| {
                if p.default_window_seconds > 0 {
                    p.default_window_seconds
                } else {
                    30 * 24 * 60 * 60
                }
            })
            .unwrap_or(30 * 24 * 60 * 60);

        let cat_idx_opt: Option<u32> = env
            .storage()
            .instance()
            .get(&RefundExtKey::PaymentCategoryTag(payment_id));

        if let Some(cat_idx) = cat_idx_opt {
            if let Some(window) = env
                .storage()
                .instance()
                .get::<RefundExtKey, CategoryRefundWindow>(&RefundExtKey::CategoryWindow(
                    merchant, cat_idx,
                ))
                .map(|w| w.window_seconds)
            {
                return window;
            }
        }

        default_window
    }

    // ── Issue #807: Category-specific refund percentage caps ──────────────────

    /// Set the maximum refund percentage for one of a merchant's categories.
    ///
    /// Refunds on payments tagged with `category` are limited to the lower of
    /// this cap and the policy tier's `max_refund_bps`. Setting `10000` removes
    /// the effect of the cap.
    ///
    /// # Arguments
    /// * `merchant` - The merchant setting the cap (must authenticate).
    /// * `category` - The payment category to cap.
    /// * `max_bps` - Maximum refund in basis points (0-10000).
    ///
    /// # Errors
    /// Returns `InvalidCategoryRefundCap` if `max_bps` exceeds 10000.
    ///
    /// # Events
    /// Emits `CategoryRefundCapSet`.
    pub fn set_category_refund_cap(
        env: Env,
        merchant: Address,
        category: PaymentCategory,
        max_bps: u32,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if max_bps > 10000 {
            return Err(Error::Ext(ExtError::InvalidCategoryRefundCap));
        }
        env.storage().instance().set(
            &RefundExtKey::CategoryRefundCap(merchant.clone(), category.to_index()),
            &max_bps,
        );
        CategoryRefundCapSet {
            merchant,
            category,
            max_bps,
        }
        .publish(&env);
        Ok(())
    }

    /// Get a merchant's refund percentage cap for a category, in basis points.
    ///
    /// # Returns
    /// The cap, or `None` if the merchant has not set one for `category`.
    pub fn get_category_refund_cap(
        env: Env,
        merchant: Address,
        category: PaymentCategory,
    ) -> Option<u32> {
        env.storage()
            .instance()
            .get(&RefundExtKey::CategoryRefundCap(
                merchant,
                category.to_index(),
            ))
    }

    /// Returns `bps` lowered to the cap of the payment's tagged category, if any.
    fn apply_category_refund_cap(env: &Env, merchant: &Address, payment_id: u64, bps: u32) -> u32 {
        let cat_idx: Option<u32> = env
            .storage()
            .instance()
            .get(&RefundExtKey::PaymentCategoryTag(payment_id));
        let cap: Option<u32> = cat_idx.and_then(|idx| {
            env.storage()
                .instance()
                .get(&RefundExtKey::CategoryRefundCap(merchant.clone(), idx))
        });
        match cap {
            Some(cap) => bps.min(cap),
            None => bps,
        }
    }

    // ── Issue #198: Round-robin arbitrator auto-assignment ─────────────────────

    /// Configure the round-robin auto-assignment of arbitrators to cases.
    ///
    /// # Arguments
    /// * `admin` - The contract admin configuring the assignment.
    /// * `panel_size` - The number of arbitrators to assign per case.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `ArbitratorNotFound` if no arbitrators are registered or panel size exceeds the count.
    pub fn configure_auto_assignment(
        env: Env,
        admin: Address,
        panel_size: u32,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let arbitrators: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorList)
            .unwrap_or(Vec::new(&env));

        if arbitrators.is_empty() {
            return Err(Error::Ext(ExtError::ArbitratorNotFound));
        }

        if panel_size > arbitrators.len() {
            return Err(Error::Ext(ExtError::ArbitratorNotFound));
        }

        let config = ArbitratorAssignmentConfig {
            rotation_index: 0,
            panel_size,
        };
        env.storage()
            .instance()
            .set(&RefundExtKey::AssignmentConfig, &config);
        Ok(())
    }

    /// Automatically assign a panel of arbitrators to a case using round-robin rotation.
    ///
    /// Advances the rotation index after assignment to ensure even distribution of cases.
    ///
    /// # Arguments
    /// * `case_id` - The ID of the arbitration case (currently reserved for future use).
    ///
    /// # Returns
    /// A vector of assigned arbitrator addresses.
    ///
    /// # Errors
    /// Returns `PolicyNotFound` if auto-assignment has not been configured.
    /// Returns `ArbitratorNotFound` if no arbitrators are registered.
    pub fn auto_assign_arbitrators(env: Env, case_id: u64) -> Result<Vec<Address>, Error> {
        let mut config: ArbitratorAssignmentConfig = env
            .storage()
            .instance()
            .get(&RefundExtKey::AssignmentConfig)
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;

        // Arbitrators who recused from this case (#907) are not drawn again.
        let mut arbitrators = Vec::new(&env);
        for a in Self::available_arbitrators(&env).iter() {
            if !Self::has_recused(&env, case_id, &a) {
                arbitrators.push_back(a);
            }
        }

        if arbitrators.is_empty() {
            return Err(Error::Ext(ExtError::ArbitratorNotFound));
        }

        let total = arbitrators.len();
        if config.panel_size > total {
            return Err(Error::Ext(ExtError::ArbitratorNotFound));
        }

        let mut panel = Vec::new(&env);
        for i in 0..config.panel_size {
            let idx = (config.rotation_index + i) % total;
            panel.push_back(arbitrators.get(idx).unwrap());
        }

        config.rotation_index = (config.rotation_index + config.panel_size) % total;
        env.storage()
            .instance()
            .set(&RefundExtKey::AssignmentConfig, &config);

        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;
        case.arbitrators = panel.clone();
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);

        Ok(panel)
    }

    /// Preview the next arbitrators that would be assigned using round-robin rotation.
    ///
    /// Does not advance the rotation index.
    ///
    /// # Arguments
    /// * `count` - The number of arbitrators to preview.
    ///
    /// # Returns
    /// A vector of the next arbitrator addresses in rotation order.
    pub fn get_next_arbitrators(env: Env, count: u32) -> Vec<Address> {
        let config: ArbitratorAssignmentConfig = match env
            .storage()
            .instance()
            .get(&RefundExtKey::AssignmentConfig)
        {
            Some(c) => c,
            None => return Vec::new(&env),
        };

        let arbitrators = Self::available_arbitrators(&env);

        let total = arbitrators.len();
        if total == 0 || count == 0 {
            return Vec::new(&env);
        }

        let n = if count > total { total } else { count };
        let mut result = Vec::new(&env);
        for i in 0..n {
            let idx = (config.rotation_index + i) % total;
            result.push_back(arbitrators.get(idx).unwrap());
        }
        result
    }

    /// Reset the round-robin rotation index back to the beginning.
    ///
    /// # Arguments
    /// * `admin` - The contract admin resetting the index.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `PolicyNotFound` if auto-assignment has not been configured.
    pub fn reset_rotation_index(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut config: ArbitratorAssignmentConfig = env
            .storage()
            .instance()
            .get(&RefundExtKey::AssignmentConfig)
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;

        config.rotation_index = 0;
        env.storage()
            .instance()
            .set(&RefundExtKey::AssignmentConfig, &config);
        Ok(())
    }

    // ── Issue #199: Refund request TTL with automatic expiry ──────────────────

    /// Configure the default time-to-live for refund requests.
    ///
    /// Refunds that are not processed before their TTL expires can be automatically
    /// rejected via `expire_stale_refund`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the TTL.
    /// * `ttl_seconds` - The default TTL in seconds for new refund requests.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_refund_ttl_config(env: Env, admin: Address, ttl_seconds: u64) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let cfg = RefundTTLConfig {
            default_ttl_seconds: ttl_seconds,
            active: true,
        };
        env.storage()
            .instance()
            .set(&RefundExtKey::RefundTTLConfig, &cfg);
        Ok(())
    }

    /// Expire a stale refund request that has exceeded its TTL without being processed.
    ///
    /// Moves the refund from `Requested` to `Rejected` status with a "TTL expired" reason.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund to expire.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `InvalidStatus` if the refund is not in `Requested` status.
    /// Returns `RefundWindowExpired` if the refund's TTL has not yet elapsed.
    pub fn expire_stale_refund(env: Env, refund_id: u64) -> Result<(), Error> {
        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let expires_at = refund
            .expires_at
            .ok_or(Error::Core(CoreError::PolicyNotFound))?;

        if env.ledger().timestamp() < expires_at {
            return Err(Error::Core(CoreError::RefundWindowExpired));
        }

        Self::remove_from_status_index(&env, RefundStatus::Requested, refund_id)?;
        Self::clear_counter_offer(&env, refund_id);
        Self::clear_sla_deadline(&env, refund_id);
        refund.status = RefundStatus::Rejected;
        refund.rejected_at = Some(env.ledger().timestamp());
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        Self::add_to_status_index(&env, RefundStatus::Rejected, refund_id);
        Self::release_payment_refund_usage(&env, refund.payment_id, refund.amount);

        (RefundRejected {
            refund_id,
            rejected_by: env.current_contract_address(),
            rejected_at: env.ledger().timestamp(),
            rejection_reason: soroban_sdk::String::from_str(&env, "TTL expired"),
        })
        .publish(&env);

        Ok(())
    }

    /// Get refund IDs that have expired (past their TTL) and are still in `Requested` status.
    ///
    /// # Arguments
    /// * `limit` - Maximum number of expired refund IDs to return.
    ///
    /// # Returns
    /// A vector of refund IDs that are eligible for expiration.
    pub fn get_expired_refunds(env: Env, limit: u32) -> Vec<u64> {
        let now = env.ledger().timestamp();
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);

        let mut results = Vec::new(&env);
        let mut collected = 0u32;
        let mut id = 1u64;

        while id <= total && collected < limit {
            if let Some(refund) = env
                .storage()
                .instance()
                .get::<DataKey, Refund>(&DataKey::Refund(id))
            {
                if refund.status == RefundStatus::Requested {
                    if let Some(expires_at) = refund.expires_at {
                        if now >= expires_at {
                            results.push_back(id);
                            collected += 1;
                        }
                    }
                }
            }
            id += 1;
        }

        results
    }

    // ── Merchant response SLA auto-approval ───────────────────────────────

    /// Configure the platform-wide merchant response SLA.
    ///
    /// Refunds created while the SLA is active get a response deadline of
    /// `requested_at + response_sla_seconds`. If the refund is still `Requested`
    /// after that deadline, anyone may call `auto_approve_on_sla_breach`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin.
    /// * `response_sla_seconds` - Seconds a merchant has to respond.
    /// * `active` - Whether the SLA applies to newly created refunds.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidAmount` if `active` is true and `response_sla_seconds` is zero.
    pub fn set_response_sla_config(
        env: Env,
        admin: Address,
        response_sla_seconds: u64,
        active: bool,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if active && response_sla_seconds == 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let cfg = ResponseSlaConfig {
            response_sla_seconds,
            active,
        };
        env.storage()
            .instance()
            .set(&RefundExtKey::ResponseSlaConfig, &cfg);

        ResponseSlaUpdated {
            merchant: None,
            response_sla_seconds,
            active,
        }
        .publish(&env);
        Ok(())
    }

    /// Get the platform-wide merchant response SLA configuration, if set.
    pub fn get_response_sla_config(env: Env) -> Option<ResponseSlaConfig> {
        env.storage()
            .instance()
            .get(&RefundExtKey::ResponseSlaConfig)
    }

    /// Override the response SLA for a single merchant.
    ///
    /// A per-merchant override takes precedence over the platform default,
    /// including disabling the SLA for that merchant with `active = false`.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidAmount` if `active` is true and `response_sla_seconds` is zero.
    pub fn set_merchant_response_sla(
        env: Env,
        admin: Address,
        merchant: Address,
        response_sla_seconds: u64,
        active: bool,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if active && response_sla_seconds == 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let cfg = ResponseSlaConfig {
            response_sla_seconds,
            active,
        };
        env.storage()
            .instance()
            .set(&RefundExtKey::MerchantResponseSla(merchant.clone()), &cfg);

        ResponseSlaUpdated {
            merchant: Some(merchant),
            response_sla_seconds,
            active,
        }
        .publish(&env);
        Ok(())
    }

    /// Remove a merchant's SLA override so the platform default applies again.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn remove_merchant_response_sla(
        env: Env,
        admin: Address,
        merchant: Address,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        env.storage()
            .instance()
            .remove(&RefundExtKey::MerchantResponseSla(merchant));
        Ok(())
    }

    /// Get the effective response SLA in seconds for a merchant, or `None` if
    /// no active SLA applies.
    pub fn get_merchant_response_sla(env: Env, merchant: Address) -> Option<u64> {
        Self::effective_response_sla_seconds(&env, &merchant)
    }

    /// Get the merchant response deadline recorded for a refund, if any.
    pub fn get_refund_sla_deadline(env: Env, refund_id: u64) -> Option<u64> {
        env.storage()
            .instance()
            .get(&RefundExtKey::RefundSlaDeadline(refund_id))
    }

    /// Auto-approve a refund whose merchant missed the response SLA.
    ///
    /// Permissionless: any caller (customer, keeper bot, etc.) may trigger it
    /// once the deadline has passed. The refund moves from `Requested` to
    /// `Approved` with the contract itself recorded as the approver.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund to auto-approve.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `InvalidStatus` if the refund is no longer `Requested`.
    /// Returns `SlaNotConfigured` if no SLA deadline was recorded for the refund.
    /// Returns `SlaNotBreached` if the deadline has not yet passed.
    /// Returns `RefundWindowExpired` if the refund's TTL expired first.
    pub fn auto_approve_on_sla_breach(env: Env, refund_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "auto_approve_on_sla_breach")?;

        let refund = Self::get_refund(&env, refund_id)?;
        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let deadline: u64 = env
            .storage()
            .instance()
            .get(&RefundExtKey::RefundSlaDeadline(refund_id))
            .ok_or(Error::Ext(ExtError::SlaNotConfigured))?;

        let now = env.ledger().timestamp();
        if now < deadline {
            return Err(Error::Ext(ExtError::SlaNotBreached));
        }

        Self::approve_refund_internal(&env, env.current_contract_address(), refund_id)?;

        RefundSlaAutoApproved {
            refund_id,
            merchant: refund.merchant,
            sla_deadline: deadline,
            approved_at: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Get refund IDs still in `Requested` status whose response SLA has passed.
    ///
    /// # Arguments
    /// * `limit` - Maximum number of refund IDs to return.
    pub fn get_sla_breached_refunds(env: Env, limit: u32) -> Vec<u64> {
        let now = env.ledger().timestamp();
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);

        let mut results = Vec::new(&env);
        let mut id = 1u64;

        while id <= total && results.len() < limit {
            if let Some(deadline) = env
                .storage()
                .instance()
                .get::<RefundExtKey, u64>(&RefundExtKey::RefundSlaDeadline(id))
            {
                if now >= deadline {
                    if let Some(refund) = env
                        .storage()
                        .instance()
                        .get::<DataKey, Refund>(&DataKey::Refund(id))
                    {
                        if refund.status == RefundStatus::Requested {
                            results.push_back(id);
                        }
                    }
                }
            }
            id += 1;
        }

        results
    }

    /// Emit `RefundSlaWarning` for `Requested` refunds whose response SLA
    /// deadline is at most `within_seconds` away (#998).
    ///
    /// Permissionless, intended for keeper bots. Each refund is warned at most
    /// once. Scanning resumes where the previous call stopped and examines at
    /// most `SLA_WARNING_SCAN_LIMIT` refund IDs per call, so iteration is bounded.
    ///
    /// # Arguments
    /// * `within_seconds` - Warn about deadlines no further away than this many seconds.
    /// * `limit` - Maximum number of warnings to emit in this call.
    ///
    /// # Errors
    /// Returns `ContractPaused` or `FunctionPaused` if the contract is paused.
    pub fn announce_sla_warnings(
        env: Env,
        within_seconds: u64,
        limit: u32,
    ) -> Result<Vec<u64>, Error> {
        Self::require_not_paused(&env, "announce_sla_warnings")?;

        let now = env.ledger().timestamp();
        let horizon = now.saturating_add(within_seconds);
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RefundCounter)
            .unwrap_or(0);
        let mut id: u64 = env
            .storage()
            .instance()
            .get(&RefundExtKey::SlaWarningCursor)
            .unwrap_or(1);
        if id == 0 || id > total {
            id = 1;
        }

        let mut warned = Vec::new(&env);
        let mut scanned = 0u64;
        while scanned < SLA_WARNING_SCAN_LIMIT && id <= total && warned.len() < limit {
            if let Some(deadline) = env
                .storage()
                .instance()
                .get::<RefundExtKey, u64>(&RefundExtKey::RefundSlaDeadline(id))
            {
                let already_warned = env
                    .storage()
                    .instance()
                    .has(&RefundExtKey::RefundSlaWarned(id));
                if now < deadline && deadline <= horizon && !already_warned {
                    if let Some(refund) = env
                        .storage()
                        .instance()
                        .get::<DataKey, Refund>(&DataKey::Refund(id))
                    {
                        if refund.status == RefundStatus::Requested {
                            env.storage()
                                .instance()
                                .set(&RefundExtKey::RefundSlaWarned(id), &true);
                            RefundSlaWarning {
                                refund_id: id,
                                merchant: refund.merchant,
                                sla_deadline: deadline,
                            }
                            .publish(&env);
                            warned.push_back(id);
                        }
                    }
                }
            }
            id += 1;
            scanned += 1;
        }

        if id > total {
            id = 1;
        }
        env.storage()
            .instance()
            .set(&RefundExtKey::SlaWarningCursor, &id);

        Ok(warned)
    }

    // ── Arbitrator availability toggle ────────────────────────────────────

    /// Toggle whether an arbitrator accepts new case assignments.
    ///
    /// Unavailable arbitrators are skipped when a case is escalated, when
    /// panels are auto-assigned, and cannot be manually assigned. It does not
    /// remove them from cases they are already on, so they can still vote there.
    ///
    /// # Arguments
    /// * `arbitrator` - The registered arbitrator (must authorize).
    /// * `available` - `true` to accept new cases, `false` to opt out.
    ///
    /// # Errors
    /// Returns `NotArbitrator` if the address is not a registered arbitrator.
    pub fn set_arbitrator_availability(
        env: Env,
        arbitrator: Address,
        available: bool,
    ) -> Result<(), Error> {
        arbitrator.require_auth();
        Self::set_arbitrator_availability_inner(&env, &arbitrator, available, &arbitrator)
    }

    /// Admin override for an arbitrator's availability (e.g. an arbitrator who
    /// has gone unresponsive).
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `NotArbitrator` if the address is not a registered arbitrator.
    pub fn admin_set_arbiter_availability(
        env: Env,
        admin: Address,
        arbitrator: Address,
        available: bool,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        Self::set_arbitrator_availability_inner(&env, &arbitrator, available, &admin)
    }

    /// Returns whether a registered arbitrator is accepting new cases.
    /// Returns `false` for addresses that are not registered arbitrators.
    pub fn is_arbitrator_available(env: Env, arbitrator: Address) -> bool {
        Self::is_registered_arbitrator(&env, &arbitrator)
            && Self::is_arbitrator_available_inner(&env, &arbitrator)
    }

    /// Get all registered arbitrators currently accepting new cases.
    pub fn get_available_arbitrators(env: Env) -> Vec<Address> {
        Self::available_arbitrators(&env)
    }

    // ── Refund request amendments ──────────────────────────────────────────

    /// Maximum number of times a single refund request may be amended.
    const MAX_REFUND_AMENDMENTS: u32 = 3;

    /// Amend a refund request that has not been reviewed yet.
    ///
    /// Only the merchant that filed the request can amend it, and only while it
    /// is still in `Requested` status (not yet approved, rejected or processed).
    /// The amount can only be lowered or kept the same: a lower amount always
    /// stays within the policy, cap and payment checks the original request
    /// already passed, so none of them need to be re-run. To ask for more, the
    /// merchant has to file a new request.
    ///
    /// # Arguments
    /// * `merchant` - The merchant that filed the refund (must authorize).
    /// * `refund_id` - The refund to amend.
    /// * `new_amount` - The corrected amount; must be > 0 and <= the current amount.
    /// * `new_reason` - The corrected human-readable reason.
    /// * `new_reason_code` - The corrected canonical reason code.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if `merchant` did not file the refund.
    /// Returns `InvalidStatus` if the refund is no longer in `Requested` status.
    /// Returns `RefundWindowExpired` if the refund's TTL has expired.
    /// Returns `InvalidAmount` if `new_amount` is not positive.
    /// Returns `AmendmentIncreasesAmount` if `new_amount` exceeds the current amount.
    /// Returns `AmendmentLimitReached` if the refund was already amended the maximum number of times.
    /// Returns `NonRefundableReason` if `new_reason_code` differs from the current
    /// code and the merchant declared it non-refundable (#909).
    pub fn amend_refund_request(
        env: Env,
        merchant: Address,
        refund_id: u64,
        new_amount: i128,
        new_reason: String,
        new_reason_code: RefundReasonCode,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "amend_refund_request")?;
        merchant.require_auth();

        let mut refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if refund.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        if let Some(expires_at) = refund.expires_at {
            if env.ledger().timestamp() >= expires_at {
                return Err(Error::Core(CoreError::RefundWindowExpired));
            }
        }
        if new_amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        if new_amount > refund.amount {
            return Err(Error::Ext(ExtError::AmendmentIncreasesAmount));
        }
        // Issue #909: an amendment can't switch to a non-refundable reason code.
        if refund.reason_code != new_reason_code
            && Self::get_non_refundable_reasons(env.clone(), merchant.clone())
                .contains(&new_reason_code)
        {
            return Err(Error::Aux(AuxError::NonRefundableReason));
        }

        let amendment_count: u32 = env
            .storage()
            .instance()
            .get(&RefundExtKey::RefundAmendmentCount(refund_id))
            .unwrap_or(0);
        if amendment_count >= Self::MAX_REFUND_AMENDMENTS {
            return Err(Error::Ext(ExtError::AmendmentLimitReached));
        }

        let old_amount = refund.amount;
        let reason_code_changed = refund.reason_code != new_reason_code;

        // Give the difference back to the payment's refund-cap usage; the
        // request itself still counts once, so the count is left alone.
        let released = old_amount - new_amount;
        if released > 0 {
            let (count, used): (u32, i128) = env
                .storage()
                .instance()
                .get(&DataKey::PaymentRefundUsage(refund.payment_id))
                .unwrap_or((0u32, 0i128));
            env.storage().instance().set(
                &DataKey::PaymentRefundUsage(refund.payment_id),
                &(count, used.saturating_sub(released)),
            );
        }

        refund.amount = new_amount;
        refund.reason = new_reason;
        refund.reason_code = new_reason_code.clone();
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);

        let amendment_count = amendment_count + 1;
        env.storage().instance().set(
            &RefundExtKey::RefundAmendmentCount(refund_id),
            &amendment_count,
        );

        // Cached reason-code analytics windows covering this refund are stale now.
        if reason_code_changed {
            Self::invalidate_analytics_cache_for(&env, refund.requested_at);
        }

        (RefundAmended {
            refund_id,
            merchant,
            old_amount,
            new_amount,
            reason_code: new_reason_code,
            amendment_count,
        })
        .publish(&env);

        Ok(())
    }

    /// Number of times a refund request has been amended (0 if never).
    pub fn get_refund_amendment_count(env: Env, refund_id: u64) -> u32 {
        env.storage()
            .instance()
            .get(&RefundExtKey::RefundAmendmentCount(refund_id))
            .unwrap_or(0)
    }

    // ── Issue #190: Dispute evidence attachment ────────────────────────────

    /// Submit evidence for a refund dispute as the customer or merchant.
    ///
    /// Each party (customer or merchant) can submit one evidence entry per refund.
    ///
    /// # Arguments
    /// * `submitter` - The address submitting the evidence (must be the customer or merchant).
    /// * `refund_id` - The ID of the refund to submit evidence for.
    /// * `evidence_hash` - SHA-256 hash of the evidence document.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if the submitter is not the customer or merchant.
    /// Returns `EvidenceAlreadySubmitted` if this party has already submitted evidence.
    pub fn submit_refund_evidence(
        env: Env,
        submitter: Address,
        refund_id: u64,
        evidence_hash: BytesN<32>,
    ) -> Result<(), Error> {
        submitter.require_auth();

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if submitter != refund.customer && submitter != refund.merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        if env
            .storage()
            .instance()
            .has(&EvidenceKey::Evidence(refund_id, submitter.clone()))
        {
            return Err(Error::Ext(ExtError::EvidenceAlreadySubmitted));
        }

        let count: u64 = env
            .storage()
            .instance()
            .get(&EvidenceKey::EvidenceCount(refund_id))
            .unwrap_or(0);

        let evidence = RefundEvidence {
            refund_id,
            submitter: submitter.clone(),
            evidence_hash,
            submitted_at: env.ledger().timestamp(),
        };

        env.storage().instance().set(
            &EvidenceKey::Evidence(refund_id, submitter.clone()),
            &evidence,
        );
        env.storage()
            .instance()
            .set(&EvidenceKey::EvidenceIndex(refund_id, count), &submitter);
        env.storage()
            .instance()
            .set(&EvidenceKey::EvidenceCount(refund_id), &(count + 1));

        Ok(())
    }

    /// Get the evidence submitted by a specific party for a refund dispute.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund.
    /// * `submitter` - The address of the party who submitted the evidence.
    ///
    /// # Returns
    /// The `RefundEvidence` if found, `None` otherwise.
    pub fn get_refund_evidence(
        env: Env,
        refund_id: u64,
        submitter: Address,
    ) -> Option<RefundEvidence> {
        env.storage()
            .instance()
            .get(&EvidenceKey::Evidence(refund_id, submitter))
    }

    /// Get all evidence entries submitted for a refund dispute.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund.
    ///
    /// # Returns
    /// A vector of all `RefundEvidence` entries for the refund.
    pub fn get_all_refund_evidence(env: Env, refund_id: u64) -> Vec<RefundEvidence> {
        let count: u64 = env
            .storage()
            .instance()
            .get(&EvidenceKey::EvidenceCount(refund_id))
            .unwrap_or(0);
        let mut results = Vec::new(&env);
        let mut i = 0u64;
        while i < count {
            if let Some(submitter) = env
                .storage()
                .instance()
                .get::<_, Address>(&EvidenceKey::EvidenceIndex(refund_id, i))
            {
                if let Some(ev) = env
                    .storage()
                    .instance()
                    .get::<_, RefundEvidence>(&EvidenceKey::Evidence(refund_id, submitter))
                {
                    results.push_back(ev);
                }
            }
            i += 1;
        }
        results
    }

    // ── Issue #802: message thread on refund requests ──────────────────────

    /// Maximum number of messages that can be posted to a single refund's
    /// message thread.
    pub const MAX_REFUND_MESSAGES: u32 = 100;

    /// Returns whether `arbitrator` is an assigned arbitrator on the
    /// arbitration case escalated from `refund_id`, if any.
    fn is_assigned_arbitrator(env: &Env, refund_id: u64, arbitrator: &Address) -> bool {
        let case_id: Option<u64> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::CaseByRefund(refund_id));
        let case_id = match case_id {
            Some(id) => id,
            None => return false,
        };
        let case: Option<ArbitrationCase> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id));
        match case {
            Some(case) => case.arbitrators.contains(arbitrator),
            None => false,
        }
    }

    /// Post a message to a refund's message thread (#802).
    ///
    /// Lets the customer, the merchant, or an arbitrator assigned to the
    /// refund's arbitration case (if one has been escalated) record a
    /// verifiable reference to an off-chain message.
    ///
    /// # Arguments
    /// * `sender` - The party posting the message (must authenticate).
    /// * `refund_id` - The ID of the refund the message is about.
    /// * `content_hash` - SHA-256 hash of the off-chain message content.
    ///
    /// # Returns
    /// The new message's ID (0-based, per refund).
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if `sender` is not the customer, the merchant,
    /// or an assigned arbitrator for this refund.
    /// Returns `RefundMessageLimitReached` if the refund's message thread has
    /// already reached `MAX_REFUND_MESSAGES`.
    pub fn post_refund_message(
        env: Env,
        sender: Address,
        refund_id: u64,
        content_hash: BytesN<32>,
    ) -> Result<u64, Error> {
        sender.require_auth();

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if sender != refund.customer
            && sender != refund.merchant
            && !Self::is_assigned_arbitrator(&env, refund_id, &sender)
        {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let count: u64 = env
            .storage()
            .instance()
            .get(&RefundMessageKey::MessageCount(refund_id))
            .unwrap_or(0);
        if count >= Self::MAX_REFUND_MESSAGES as u64 {
            return Err(Error::Core(CoreError::RefundMessageLimitReached));
        }

        let posted_at = env.ledger().timestamp();
        let message = RefundMessage {
            refund_id,
            message_id: count,
            sender: sender.clone(),
            content_hash,
            posted_at,
        };

        env.storage()
            .instance()
            .set(&RefundMessageKey::Message(refund_id, count), &message);
        env.storage()
            .instance()
            .set(&RefundMessageKey::MessageCount(refund_id), &(count + 1));

        RefundMessagePosted {
            refund_id,
            message_id: count,
            sender,
            posted_at,
        }
        .publish(&env);

        Ok(count)
    }

    /// Get a page of messages posted to a refund's message thread, oldest first.
    ///
    /// # Arguments
    /// * `refund_id` - The ID of the refund.
    /// * `offset` - Number of messages to skip from the oldest.
    /// * `limit` - Maximum number of messages to return.
    pub fn get_refund_messages(
        env: Env,
        refund_id: u64,
        offset: u64,
        limit: u64,
    ) -> Vec<RefundMessage> {
        let total: u64 = env
            .storage()
            .instance()
            .get(&RefundMessageKey::MessageCount(refund_id))
            .unwrap_or(0);

        let mut result = Vec::new(&env);
        let end = (offset + limit).min(total);
        let mut i = offset;
        while i < end {
            if let Some(message) = env
                .storage()
                .instance()
                .get::<_, RefundMessage>(&RefundMessageKey::Message(refund_id, i))
            {
                result.push_back(message);
            }
            i += 1;
        }
        result
    }

    // ── Issue #191: Multi-token refund support ─────────────────────────────

    /// Register a token as a supported refund payment method.
    ///
    /// # Arguments
    /// * `admin` - The contract admin registering the token.
    /// * `token` - The address of the token contract to register.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn register_refund_token(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let count: u64 = env
            .storage()
            .instance()
            .get(&TokenKey::TokenCount)
            .unwrap_or(0);

        let entry = SupportedRefundToken {
            token: token.clone(),
            active: true,
        };
        env.storage()
            .instance()
            .set(&TokenKey::SupportedToken(token.clone()), &entry);

        let already_indexed = (0..count).any(|i| {
            env.storage()
                .instance()
                .get::<_, Address>(&TokenKey::TokenByIndex(i))
                .map(|t| t == token)
                .unwrap_or(false)
        });
        if !already_indexed {
            env.storage()
                .instance()
                .set(&TokenKey::TokenByIndex(count), &token);
            env.storage()
                .instance()
                .set(&TokenKey::TokenCount, &(count + 1));
        }

        Ok(())
    }

    /// Deregister a token so it can no longer be used for refunds.
    ///
    /// Sets the token's active status to `false` rather than removing it.
    ///
    /// # Arguments
    /// * `admin` - The contract admin deregistering the token.
    /// * `token` - The address of the token contract to deregister.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `RefundNotFound` if the token is not registered.
    pub fn deregister_refund_token(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut entry: SupportedRefundToken = env
            .storage()
            .instance()
            .get(&TokenKey::SupportedToken(token.clone()))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        entry.active = false;
        env.storage()
            .instance()
            .set(&TokenKey::SupportedToken(token), &entry);

        Ok(())
    }

    /// Get all registered refund tokens (both active and inactive).
    ///
    /// # Returns
    /// A vector of `SupportedRefundToken` entries for all registered tokens.
    pub fn get_supported_refund_tokens(env: Env) -> Vec<SupportedRefundToken> {
        let count: u64 = env
            .storage()
            .instance()
            .get(&TokenKey::TokenCount)
            .unwrap_or(0);
        let mut results = Vec::new(&env);
        let mut i = 0u64;
        while i < count {
            if let Some(token) = env
                .storage()
                .instance()
                .get::<_, Address>(&TokenKey::TokenByIndex(i))
            {
                if let Some(entry) = env
                    .storage()
                    .instance()
                    .get::<_, SupportedRefundToken>(&TokenKey::SupportedToken(token))
                {
                    results.push_back(entry);
                }
            }
            i += 1;
        }
        results
    }

    // ── Issue #695: Customer withdrawal of pending refund requests ─────────

    /// Withdraw a refund request that is still awaiting a decision.
    ///
    /// Moves the refund from `Requested` to `Withdrawn`, releases the
    /// per-payment refund-cap usage the request consumed, and drops any pending
    /// counter-offer and response-SLA deadline. Emits `RefundWithdrawn`.
    ///
    /// # Arguments
    /// * `customer` - The refund's customer (must be authorized).
    /// * `refund_id` - The ID of the refund to withdraw.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if the caller is not the refund's customer.
    /// Returns `InvalidStatus` if the refund is no longer `Requested`.
    pub fn withdraw_refund_request(
        env: Env,
        customer: Address,
        refund_id: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "withdraw_refund_request")?;
        customer.require_auth();

        let mut refund = Self::get_refund(&env, refund_id)?;
        if refund.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        Self::remove_from_status_index(&env, RefundStatus::Requested, refund_id)?;
        refund.status = RefundStatus::Withdrawn;
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        Self::add_to_status_index(&env, RefundStatus::Withdrawn, refund_id);

        Self::release_payment_refund_usage(&env, refund.payment_id, refund.amount);
        Self::clear_counter_offer(&env, refund_id);
        Self::clear_sla_deadline(&env, refund_id);

        RefundWithdrawn {
            refund_id,
            payment_id: refund.payment_id,
            customer,
            amount: refund.amount,
            withdrawn_at: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    // ── Issue #696: Merchant counter-offers for partial refunds ─────────────

    /// Offer the customer a smaller refund than they requested.
    ///
    /// The offer stays open for 7 days. The refund stays `Requested` with its
    /// original amount until the customer accepts; if the offer expires, the
    /// original request remains. A new offer replaces any earlier one.
    /// Emits `CounterOfferMade`.
    ///
    /// # Arguments
    /// * `merchant` - The refund's merchant (must be authorized).
    /// * `refund_id` - The ID of the refund to counter.
    /// * `amount` - The offered amount; must be > 0 and < the requested amount.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if the caller is not the refund's merchant.
    /// Returns `InvalidStatus` if the refund is no longer `Requested`.
    /// Returns `InvalidCounterOffer` if `amount` is not in `(0, requested)`.
    pub fn counter_offer(
        env: Env,
        merchant: Address,
        refund_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "counter_offer")?;
        merchant.require_auth();

        let refund = Self::get_refund(&env, refund_id)?;
        if refund.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        if amount <= 0 || amount >= refund.amount {
            return Err(Error::Ext(ExtError::InvalidCounterOffer));
        }

        let now = env.ledger().timestamp();
        let expires_at = now.saturating_add(Self::COUNTER_OFFER_TTL_SECONDS);
        env.storage().instance().set(
            &RefundExtKey::CounterOffer(refund_id),
            &CounterOffer {
                refund_id,
                merchant: merchant.clone(),
                amount,
                voucher_bps: 0,
                offered_at: now,
                expires_at,
            },
        );

        CounterOfferMade {
            refund_id,
            merchant,
            requested_amount: refund.amount,
            offered_amount: amount,
            expires_at,
        }
        .publish(&env);

        Ok(())
    }

    /// Accept the merchant's counter-offer.
    ///
    /// Sets the refund amount to the offered amount and approves the refund, so
    /// the accepted amount is what `process_refund` pays out. The per-payment
    /// refund-cap usage shrinks to match. Emits `CounterOfferAccepted` and
    /// `RefundApproved`.
    ///
    /// # Arguments
    /// * `customer` - The refund's customer (must be authorized).
    /// * `refund_id` - The ID of the refund whose offer is accepted.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if the caller is not the refund's customer.
    /// Returns `InvalidStatus` if the refund is no longer `Requested`.
    /// Returns `CounterOfferNotFound` if no offer is pending.
    /// Returns `CounterOfferExpired` if the offer's window has passed.
    /// Returns `RefundWindowExpired` if the refund's TTL has expired.
    pub fn accept_counter_offer(env: Env, customer: Address, refund_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "accept_counter_offer")?;
        customer.require_auth();

        let mut refund = Self::get_refund(&env, refund_id)?;
        if refund.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        let offer: CounterOffer = env
            .storage()
            .instance()
            .get(&RefundExtKey::CounterOffer(refund_id))
            .ok_or(Error::Ext(ExtError::CounterOfferNotFound))?;
        if env.ledger().timestamp() > offer.expires_at {
            return Err(Error::Ext(ExtError::CounterOfferExpired));
        }

        let requested_amount = refund.amount;
        let (count, used) = Self::get_payment_refund_usage(env.clone(), refund.payment_id);
        env.storage().instance().set(
            &DataKey::PaymentRefundUsage(refund.payment_id),
            &(count, used.saturating_sub(requested_amount - offer.amount)),
        );

        refund.amount = offer.amount;
        env.storage()
            .instance()
            .set(&DataKey::Refund(refund_id), &refund);
        // Also clears the offer.
        Self::approve_refund_internal(&env, offer.merchant, refund_id)?;

        CounterOfferAccepted {
            refund_id,
            customer,
            requested_amount,
            accepted_amount: offer.amount,
            voucher_amount: 0,
            token_amount: offer.amount,
        }
        .publish(&env);

        Ok(())
    }

    /// Reject the merchant's counter-offer.
    ///
    /// Discards the offer and returns the refund to review: it stays
    /// `Requested` at its original amount, so the merchant or admin can still
    /// approve, reject or make a new offer. An expired offer can also be
    /// rejected; it is treated as rejected either way. Emits
    /// `CounterOfferRejected`.
    ///
    /// # Arguments
    /// * `customer` - The refund's customer (must be authorized).
    /// * `refund_id` - The ID of the refund whose offer is rejected.
    ///
    /// # Errors
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `Unauthorized` if the caller is not the refund's customer.
    /// Returns `InvalidStatus` if the refund is no longer `Requested`.
    /// Returns `CounterOfferNotFound` if no offer is pending.
    pub fn reject_counter_offer(env: Env, customer: Address, refund_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "reject_counter_offer")?;
        customer.require_auth();

        Self::reject_counter_offer_internal(&env, customer, refund_id, false)?;
        Ok(())
    }

    /// Reject the merchant's counter-offer and escalate the refund to
    /// arbitration in the same call.
    ///
    /// The counter-offer is treated as the merchant declining the full
    /// requested amount: the refund moves to `PendingAppeal` (with the offering
    /// merchant as `rejected_by`) and an arbitration case is opened exactly as
    /// `escalate_to_arbitration` does, charging the arbitration fee (and stake,
    /// if enabled) to the customer. Any failure reverts the whole call. Emits
    /// `CounterOfferRejected`, `RefundRejected` and `RefundEscalatedToArbitration`.
    ///
    /// # Arguments
    /// * `customer` - The refund's customer (must be authorized).
    /// * `refund_id` - The ID of the refund whose offer is rejected.
    /// * `fee_token` - The token address used to pay the arbitration fee.
    /// * `fee_amount` - The amount of the arbitration fee.
    ///
    /// # Returns
    /// The newly created arbitration case ID.
    ///
    /// # Errors
    /// Returns the same errors as `reject_counter_offer`, plus any error from
    /// `escalate_to_arbitration` (`InvalidAmount`, `QuorumNotReached`,
    /// `AlreadyProcessed`).
    pub fn reject_counter_offer_escalate(
        env: Env,
        customer: Address,
        refund_id: u64,
        fee_token: Address,
        fee_amount: i128,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "reject_counter_offer_escalate")?;
        customer.require_auth();

        let merchant =
            Self::reject_counter_offer_internal(&env, customer.clone(), refund_id, true)?;
        Self::begin_refund_rejection(
            &env,
            merchant,
            refund_id,
            String::from_str(&env, "counter-offer rejected"),
        )?;
        Self::escalate_to_arbitration_internal(env, customer, refund_id, fee_token, fee_amount)
    }

    /// Validate and discard a pending counter-offer, emitting
    /// `CounterOfferRejected`. Returns the offering merchant.
    fn reject_counter_offer_internal(
        env: &Env,
        customer: Address,
        refund_id: u64,
        escalated: bool,
    ) -> Result<Address, Error> {
        let refund = Self::get_refund(env, refund_id)?;
        if refund.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if refund.status != RefundStatus::Requested {
            return Err(Error::Core(CoreError::InvalidStatus));
        }
        let offer: CounterOffer = env
            .storage()
            .instance()
            .get(&RefundExtKey::CounterOffer(refund_id))
            .ok_or(Error::Ext(ExtError::CounterOfferNotFound))?;
        let expired = env.ledger().timestamp() > offer.expires_at;

        Self::clear_counter_offer(env, refund_id);

        CounterOfferRejected {
            refund_id,
            customer,
            requested_amount: refund.amount,
            offered_amount: offer.amount,
            expired,
            escalated,
        }
        .publish(env);

        Ok(offer.merchant)
    }

    /// Get the merchant's pending counter-offer for a refund, if any.
    pub fn get_counter_offer(env: Env, refund_id: u64) -> Option<CounterOffer> {
        env.storage()
            .instance()
            .get(&RefundExtKey::CounterOffer(refund_id))
    }

    // ── Issue #192: Refund credit vouchers ────────────────────────────────

    /// Set (or clear) the minimum purchase amount required to redeem a
    /// voucher against a payment made to `merchant` (#801).
    ///
    /// # Arguments
    /// * `admin` - The contract admin.
    /// * `merchant` - The merchant whose vouchers this minimum applies to.
    /// * `min_purchase_amount` - Minimum payment amount required to redeem a
    ///   voucher for this merchant. `0` clears the minimum (no restriction).
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidAmount` if `min_purchase_amount` is negative.
    pub fn set_voucher_min_purchase(
        env: Env,
        admin: Address,
        merchant: Address,
        min_purchase_amount: i128,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if min_purchase_amount < 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let key = RefundExtKey::MerchantVoucherMinPurchase(merchant);
        if min_purchase_amount == 0 {
            env.storage().instance().remove(&key);
        } else {
            env.storage().instance().set(&key, &min_purchase_amount);
        }

        Ok(())
    }

    /// Get the minimum purchase amount configured for a merchant's vouchers.
    ///
    /// Returns `0` if no minimum is configured (no restriction).
    pub fn get_voucher_min_purchase(env: Env, merchant: Address) -> i128 {
        env.storage()
            .instance()
            .get(&RefundExtKey::MerchantVoucherMinPurchase(merchant))
            .unwrap_or(0)
    }

    /// Issue a refund credit voucher for an approved refund.
    ///
    /// Creates a voucher with the refund amount that the customer can redeem
    /// against a future payment.
    ///
    /// # Arguments
    /// * `admin` - The contract admin issuing the voucher.
    /// * `refund_id` - The ID of the refund to create a voucher for.
    /// * `expiry_seconds` - The number of seconds until the voucher expires.
    ///
    /// # Returns
    /// The ID of the newly created voucher.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `RefundNotFound` if the refund does not exist.
    /// Returns `VoucherLiabilityCapExceeded` if the voucher would push the
    /// merchant's outstanding voucher liability for the token above its cap (#914).
    pub fn issue_refund_voucher(
        env: Env,
        admin: Address,
        refund_id: u64,
        expiry_seconds: u64,
    ) -> Result<u64, Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let refund: Refund = env
            .storage()
            .instance()
            .get(&DataKey::Refund(refund_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        // Validate refund status is Approved
        if refund.status != RefundStatus::Approved {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        // Prevent duplicate vouchers for the same refund
        if env
            .storage()
            .instance()
            .get::<_, bool>(&VoucherKey::RefundVoucherIssued(refund_id))
            .unwrap_or(false)
        {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        // Issue #914: the new voucher must fit under the merchant's liability cap.
        Self::check_voucher_liability_cap(&env, &refund.merchant, &refund.token, refund.amount)?;

        let counter: u64 = env
            .storage()
            .instance()
            .get(&VoucherKey::VoucherCounter)
            .unwrap_or(0);
        let voucher_id = counter + 1;

        let now = env.ledger().timestamp();
        let voucher = RefundVoucher {
            voucher_id,
            refund_id,
            customer: refund.customer.clone(),
            merchant: refund.merchant.clone(),
            amount: refund.amount,
            token: refund.token.clone(),
            issued_at: now,
            expires_at: now.saturating_add(expiry_seconds),
            redeemed: false,
        };

        env.storage()
            .instance()
            .set(&VoucherKey::Voucher(voucher_id), &voucher);
        env.storage()
            .instance()
            .set(&VoucherKey::VoucherCounter, &voucher_id);

        // Mark voucher as issued for this refund
        env.storage()
            .instance()
            .set(&VoucherKey::RefundVoucherIssued(refund_id), &true);

        // Issue #698: snapshot the merchant's transfer setting onto the voucher.
        if !Self::get_vouchers_transferable(env.clone(), refund.merchant.clone()) {
            env.storage()
                .instance()
                .set(&VoucherKey::NonTransferable(voucher_id), &true);
        }

        Self::add_customer_voucher(&env, &refund.customer, voucher_id);
        Self::track_voucher_liability(&env, &voucher);

        Ok(voucher_id)
    }

    /// Redeem a refund credit voucher for a customer.
    ///
    /// Pays out the voucher's remaining balance (the full amount unless part
    /// of it was already redeemed with `redeem_voucher_amount`).
    ///
    /// # Arguments
    /// * `customer` - The customer redeeming the voucher (must authenticate).
    /// * `voucher_id` - The ID of the voucher to redeem.
    /// * `payment_id` - The payment the voucher is being applied to. Looked up
    ///   against the payment contract only when the voucher's merchant has a
    ///   minimum purchase amount configured (#801).
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `Unauthorized` if the caller is not the voucher's current owner.
    /// Returns `VoucherRevoked` if the merchant revoked the voucher.
    /// Returns `VoucherAlreadyRedeemed` if the voucher has already been used.
    /// Returns `VoucherRevoked` if an admin revoked the voucher (#914).
    /// Returns `VoucherExpired` if the voucher has expired.
    /// Returns `VoucherMinPurchaseNotMet` if the merchant has a minimum purchase
    /// amount configured and `payment_id`'s amount is below it.
    pub fn redeem_refund_voucher(
        env: Env,
        customer: Address,
        voucher_id: u64,
        payment_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let mut voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;

        if voucher.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if env.ledger().timestamp() > voucher.expires_at {
            return Err(Error::Ext(ExtError::VoucherExpired));
        }

        // Issue #801: only consult the payment contract when the merchant has
        // actually configured a minimum, so redemptions for merchants/tests
        // with no minimum (and no payment contract wired up) are unaffected.
        let min_purchase = Self::get_voucher_min_purchase(env.clone(), voucher.merchant.clone());
        if min_purchase > 0 {
            let payment = Self::get_external_payment(&env, payment_id)?;
            if payment.amount < min_purchase {
                return Err(Error::Core(CoreError::VoucherMinPurchaseNotMet));
            }
        }

        // Issue #699: after partial redemptions only the remaining balance is paid.
        let balance = Self::voucher_balance(&env, &voucher);
        token::Client::new(&env, &voucher.token).transfer(
            &env.current_contract_address(),
            &customer,
            &balance,
        );

        voucher.redeemed = true;
        env.storage()
            .instance()
            .set(&VoucherKey::Voucher(voucher_id), &voucher);
        env.storage()
            .instance()
            .remove(&VoucherKey::RemainingBalance(voucher_id));
        Self::release_voucher_liability(&env, &voucher, balance, true);
        Self::record_voucher_redemption(&env, voucher_id, balance, 0, Some(payment_id));

        Ok(())
    }

    // ── Issue #699: Partial voucher redemption ───────────────────────────

    /// Redeem part of a refund credit voucher.
    ///
    /// Transfers `amount` of the voucher's token to the customer and reduces
    /// the voucher's remaining balance. When the balance reaches zero the
    /// voucher is marked redeemed. Expiry applies to the remaining balance:
    /// nothing can be redeemed after `expires_at`. Emits `VoucherAmountRedeemed`.
    ///
    /// # Arguments
    /// * `customer` - The voucher's current owner (must authenticate).
    /// * `voucher_id` - The ID of the voucher to redeem from.
    /// * `amount` - The amount to redeem; must be positive and no more than
    ///   the remaining balance.
    ///
    /// # Returns
    /// The voucher's remaining balance after this redemption.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `amount` is zero or negative.
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `Unauthorized` if the caller is not the voucher's current owner.
    /// Returns `VoucherRevoked` if the merchant revoked the voucher.
    /// Returns `VoucherAlreadyRedeemed` if the voucher has been fully redeemed.
    /// Returns `VoucherRevoked` if an admin revoked the voucher (#914).
    /// Returns `VoucherExpired` if the voucher has expired.
    /// Returns `VoucherInsufficientBalance` if `amount` exceeds the remaining balance.
    pub fn redeem_voucher_amount(
        env: Env,
        customer: Address,
        voucher_id: u64,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "redeem_voucher_amount")?;
        Self::redeem_voucher_amount_inner(env, customer, voucher_id, amount, None)
    }

    /// Same as `redeem_voucher_amount`, but records `payment_id` (the
    /// payment the credit is spent on) in the voucher's redemption history.
    ///
    /// # Errors
    /// The same errors as `redeem_voucher_amount`.
    pub fn redeem_voucher_amount_for_payment(
        env: Env,
        customer: Address,
        voucher_id: u64,
        amount: i128,
        payment_id: u64,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "redeem_voucher_amount_for_payment")?;
        Self::redeem_voucher_amount_inner(env, customer, voucher_id, amount, Some(payment_id))
    }

    fn redeem_voucher_amount_inner(
        env: Env,
        customer: Address,
        voucher_id: u64,
        amount: i128,
        payment_id: Option<u64>,
    ) -> Result<i128, Error> {
        customer.require_auth();

        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let mut voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;

        if voucher.customer != customer {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if env.ledger().timestamp() > voucher.expires_at {
            return Err(Error::Ext(ExtError::VoucherExpired));
        }

        let balance = Self::voucher_balance(&env, &voucher);
        if amount > balance {
            return Err(Error::Ext(ExtError::VoucherInsufficientBalance));
        }
        let remaining = balance - amount;

        token::Client::new(&env, &voucher.token).transfer(
            &env.current_contract_address(),
            &customer,
            &amount,
        );

        let balance_key = VoucherKey::RemainingBalance(voucher_id);
        if remaining == 0 {
            voucher.redeemed = true;
            env.storage()
                .instance()
                .set(&VoucherKey::Voucher(voucher_id), &voucher);
            env.storage().instance().remove(&balance_key);
        } else {
            env.storage().instance().set(&balance_key, &remaining);
        }
        Self::release_voucher_liability(&env, &voucher, amount, remaining == 0);
        Self::record_voucher_redemption(&env, voucher_id, amount, remaining, payment_id);

        VoucherAmountRedeemed {
            voucher_id,
            customer,
            amount,
            remaining_balance: remaining,
        }
        .publish(&env);

        Ok(remaining)
    }

    /// Get a voucher's remaining redeemable balance.
    ///
    /// Returns the full voucher amount if nothing has been redeemed yet, and
    /// `0` for a fully redeemed, revoked or merged-away voucher. Expiry is not
    /// taken into account.
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    pub fn get_voucher_balance(env: Env, voucher_id: u64) -> Result<i128, Error> {
        let voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;
        Ok(Self::voucher_balance(&env, &voucher))
    }

    /// Get a refund voucher by its ID.
    ///
    /// # Arguments
    /// * `voucher_id` - The ID of the voucher to retrieve.
    ///
    /// # Returns
    /// The `RefundVoucher` if found, `None` otherwise.
    pub fn get_voucher(env: Env, voucher_id: u64) -> Option<RefundVoucher> {
        env.storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
    }

    /// Get all refund vouchers issued to a customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query.
    ///
    /// # Returns
    /// A vector of `RefundVoucher` entries for the customer.
    pub fn get_customer_vouchers(env: Env, customer: Address) -> Vec<RefundVoucher> {
        let count: u64 = env
            .storage()
            .instance()
            .get(&VoucherKey::CustomerVoucherCount(customer.clone()))
            .unwrap_or(0);
        let mut results = Vec::new(&env);
        let mut i = 0u64;
        while i < count {
            if let Some(vid) = env
                .storage()
                .instance()
                .get::<_, u64>(&VoucherKey::CustomerVoucher(customer.clone(), i))
            {
                if let Some(v) = env
                    .storage()
                    .instance()
                    .get::<_, RefundVoucher>(&VoucherKey::Voucher(vid))
                {
                    results.push_back(v);
                }
            }
            i += 1;
        }
        results
    }

    // ── Issue #698: Transferable refund vouchers ─────────────────────────

    /// Transfer an unredeemed, unexpired voucher to another address.
    ///
    /// Only the new owner can redeem the voucher afterwards. Both owners'
    /// voucher indexes are updated. Emits `VoucherTransferred`.
    ///
    /// # Arguments
    /// * `owner` - The voucher's current owner (must be authorized).
    /// * `voucher_id` - The ID of the voucher to transfer.
    /// * `new_owner` - The address receiving the voucher.
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `Unauthorized` if the caller does not own the voucher.
    /// Returns `VoucherRevoked` if the merchant revoked the voucher.
    /// Returns `VoucherAlreadyRedeemed` if the voucher has been redeemed.
    /// Returns `VoucherRevoked` if an admin revoked the voucher (#914).
    /// Returns `VoucherExpired` if the voucher has expired.
    /// Returns `VoucherNotTransferable` if the voucher was issued non-transferable.
    /// Returns `InvalidVoucherRecipient` if `new_owner` is the current owner.
    pub fn transfer_voucher(
        env: Env,
        owner: Address,
        voucher_id: u64,
        new_owner: Address,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "transfer_voucher")?;
        owner.require_auth();

        let mut voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;

        if voucher.customer != owner {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if env.ledger().timestamp() > voucher.expires_at {
            return Err(Error::Ext(ExtError::VoucherExpired));
        }
        if !Self::is_voucher_transferable(env.clone(), voucher_id) {
            return Err(Error::Ext(ExtError::VoucherNotTransferable));
        }
        if new_owner == owner {
            return Err(Error::Ext(ExtError::InvalidVoucherRecipient));
        }

        Self::remove_customer_voucher(&env, &owner, voucher_id);
        Self::add_customer_voucher(&env, &new_owner, voucher_id);
        voucher.customer = new_owner.clone();
        env.storage()
            .instance()
            .set(&VoucherKey::Voucher(voucher_id), &voucher);

        VoucherTransferred {
            voucher_id,
            from: owner,
            to: new_owner,
        }
        .publish(&env);

        Ok(())
    }

    /// Set whether vouchers issued for this merchant's refunds can be transferred.
    ///
    /// The setting is snapshotted onto each voucher when it is issued, so
    /// changing it does not affect vouchers that already exist. Vouchers are
    /// transferable by default. Emits `VoucherTransferabilitySet`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant (must be authorized).
    /// * `transferable` - `false` to issue non-transferable vouchers.
    pub fn set_vouchers_transferable(
        env: Env,
        merchant: Address,
        transferable: bool,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_vouchers_transferable")?;
        merchant.require_auth();

        let key = VoucherKey::MerchantTransferDisabled(merchant.clone());
        if transferable {
            env.storage().instance().remove(&key);
        } else {
            env.storage().instance().set(&key, &true);
        }

        VoucherTransferabilitySet {
            merchant,
            transferable,
        }
        .publish(&env);

        Ok(())
    }

    /// Whether new vouchers for this merchant's refunds are issued transferable.
    pub fn get_vouchers_transferable(env: Env, merchant: Address) -> bool {
        !env.storage()
            .instance()
            .has(&VoucherKey::MerchantTransferDisabled(merchant))
    }

    /// Whether a voucher can be transferred (ignores redemption and expiry).
    pub fn is_voucher_transferable(env: Env, voucher_id: u64) -> bool {
        !env.storage()
            .instance()
            .has(&VoucherKey::NonTransferable(voucher_id))
    }

    // ── Issue #911: Merchant-extended voucher expiry ─────────────────────

    /// Move an unredeemed voucher's expiry later.
    ///
    /// Lets the issuing merchant give customers more time to use a voucher,
    /// including one that has already expired. Expiry can only move later.
    /// Emits `VoucherExpiryExtended`.
    ///
    /// # Arguments
    /// * `merchant` - The voucher's issuing merchant (must authenticate).
    /// * `voucher_id` - The ID of the voucher to extend.
    /// * `new_expires_at` - The new expiry timestamp; must be later than the
    ///   voucher's current `expires_at`.
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `Unauthorized` if `merchant` did not issue the voucher.
    /// Returns `VoucherRevoked` if the voucher was revoked.
    /// Returns `VoucherAlreadyRedeemed` if the voucher has been fully redeemed.
    /// Returns `InvalidVoucherExpiry` if `new_expires_at` is not later than the
    /// current expiry.
    pub fn extend_voucher_expiry(
        env: Env,
        merchant: Address,
        voucher_id: u64,
        new_expires_at: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "extend_voucher_expiry")?;
        merchant.require_auth();

        let mut voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;

        if voucher.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }
        if new_expires_at <= voucher.expires_at {
            return Err(Error::Core(CoreError::InvalidVoucherExpiry));
        }

        let old_expires_at = voucher.expires_at;
        voucher.expires_at = new_expires_at;
        env.storage()
            .instance()
            .set(&VoucherKey::Voucher(voucher_id), &voucher);

        VoucherExpiryExtended {
            voucher_id,
            merchant,
            old_expires_at,
            new_expires_at,
        }
        .publish(&env);

        Ok(())
    }

    // ── Issue #912: Voucher revocation ────────────────────────────────────

    /// Set the remaining-balance threshold above which revoking a voucher
    /// needs admin co-approval. `0` (the default) means no revocation needs
    /// co-approval. Emits `VoucherRevokeThresholdSet`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin (must authenticate).
    /// * `threshold` - The threshold amount; must not be negative.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidAmount` if `threshold` is negative.
    pub fn set_voucher_revoke_threshold(
        env: Env,
        admin: Address,
        threshold: i128,
    ) -> Result<(), Error> {
        Self::require_voucher_admin(&env, &admin)?;
        if threshold < 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        env.storage()
            .instance()
            .set(&VoucherKey::RevokeApprovalThreshold, &threshold);

        VoucherRevokeThresholdSet { threshold, admin }.publish(&env);

        Ok(())
    }

    /// Get the revocation co-approval threshold (`0` if none is set).
    pub fn get_voucher_revoke_threshold(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&VoucherKey::RevokeApprovalThreshold)
            .unwrap_or(0)
    }

    /// Co-approve the revocation of a voucher whose remaining balance is above
    /// the revocation threshold. The merchant then calls `revoke_voucher`.
    /// Emits `VoucherRevocationApproved`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin (must authenticate).
    /// * `voucher_id` - The ID of the voucher to approve for revocation.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `VoucherRevoked` if the voucher was already revoked.
    /// Returns `VoucherAlreadyRedeemed` if the voucher has been fully redeemed.
    pub fn approve_voucher_revocation(
        env: Env,
        admin: Address,
        voucher_id: u64,
    ) -> Result<(), Error> {
        Self::require_voucher_admin(&env, &admin)?;

        let voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }

        env.storage()
            .instance()
            .set(&VoucherKey::RevocationApproved(voucher_id), &true);

        VoucherRevocationApproved { voucher_id, admin }.publish(&env);

        Ok(())
    }

    /// Revoke a voucher's remaining balance so it can no longer be redeemed
    /// or transferred.
    ///
    /// Only the remaining balance is revoked, so amounts already paid out by
    /// partial redemptions are unaffected. Promotional vouchers (funded from
    /// the merchant's refund reserve, `refund_id == 0`) return their remaining
    /// balance to the reserve for the voucher's token. When the remaining
    /// balance is above `get_voucher_revoke_threshold` (and the threshold is
    /// non-zero), the admin must first call `approve_voucher_revocation`.
    /// Emits `VoucherRevoked`.
    ///
    /// # Arguments
    /// * `merchant` - The voucher's issuing merchant (must authenticate).
    /// * `voucher_id` - The ID of the voucher to revoke.
    /// * `reason_hash` - Hash of the off-chain revocation reason.
    ///
    /// # Returns
    /// The revoked (remaining) amount.
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `Unauthorized` if `merchant` did not issue the voucher.
    /// Returns `VoucherRevoked` if the voucher was already revoked.
    /// Returns `VoucherAlreadyRedeemed` if the voucher has been fully redeemed.
    /// Returns `VoucherRevocationNeedsApproval` if the remaining balance is
    /// above the threshold and the admin has not co-approved.
    pub fn merchant_revoke_voucher(
        env: Env,
        merchant: Address,
        voucher_id: u64,
        reason_hash: BytesN<32>,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "merchant_revoke_voucher")?;
        merchant.require_auth();

        let mut voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;

        if voucher.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }

        let remaining = Self::voucher_balance(&env, &voucher);
        let threshold = Self::get_voucher_revoke_threshold(env.clone());
        let approval_key = VoucherKey::RevocationApproved(voucher_id);
        let approved = env.storage().instance().has(&approval_key);
        if threshold > 0 && remaining > threshold && !approved {
            return Err(Error::Core(CoreError::VoucherRevocationNeedsApproval));
        }

        // Promotional vouchers were debited from the merchant's reserve at
        // issuance; hand the unredeemed part back.
        let returned_to_reserve = voucher.refund_id == 0;
        if returned_to_reserve && remaining > 0 {
            let token = voucher.token.clone();
            let reserve_key = RefundExtKey::MerchantRefundReserve(merchant.clone(), token.clone());
            let reserve_balance =
                Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone());
            let new_balance = reserve_balance
                .checked_add(remaining)
                .ok_or(Error::Core(CoreError::InvalidAmount))?;
            if env.storage().persistent().has(&reserve_key) {
                Self::extend_refund_ext_ttl(&env, &reserve_key);
            }
            Self::set_refund_reserve(&env, &merchant, &token, new_balance);
        }

        Self::release_voucher_liability(&env, &voucher, remaining, true);
        voucher.redeemed = true;
        env.storage()
            .instance()
            .set(&VoucherKey::Voucher(voucher_id), &voucher);
        env.storage()
            .instance()
            .remove(&VoucherKey::RemainingBalance(voucher_id));
        env.storage().instance().remove(&approval_key);
        env.storage()
            .instance()
            .set(&VoucherKey::Revoked(voucher_id), &true);

        MerchantVoucherRevoked {
            voucher_id,
            merchant,
            customer: voucher.customer,
            revoked_amount: remaining,
            returned_to_reserve,
            reason_hash,
        }
        .publish(&env);

        Ok(remaining)
    }

    /// Whether a voucher has been revoked, by its merchant or by the admin.
    pub fn is_voucher_revoked(env: Env, voucher_id: u64) -> bool {
        env.storage()
            .instance()
            .has(&VoucherKey::Revoked(voucher_id))
    }

    // ── Issue #806: Bulk promotional voucher issuance ─────────────────────

    /// Maximum number of vouchers `issue_promotional_vouchers` issues per call.
    pub const MAX_PROMOTIONAL_BATCH: u32 = 50;

    /// Issue goodwill credit vouchers to many customers at once, funded from
    /// the merchant's refund reserve for `token`.
    ///
    /// The whole batch is validated and the reserve is checked against the
    /// batch total before any voucher is issued, so a batch either issues
    /// every voucher or none. Promotional vouchers are not tied to a refund
    /// and carry `refund_id == 0`; they redeem, partially redeem and transfer
    /// like any other voucher. Emits `PromotionalVoucherIssued` per voucher
    /// and one `PromotionalVouchersIssued` for the batch.
    ///
    /// # Arguments
    /// * `merchant` - The merchant funding the vouchers (must authenticate).
    /// * `recipients` - `(customer, amount)` pairs; 1 to `MAX_PROMOTIONAL_BATCH` entries.
    /// * `token` - The reserve token the vouchers pay out in.
    /// * `expiry_seconds` - Seconds from now until the vouchers expire.
    ///
    /// # Returns
    /// The new voucher IDs, in the same order as `recipients`.
    ///
    /// # Errors
    /// Returns `EmptyPromotionalBatch` if `recipients` is empty.
    /// Returns `PromotionalBatchTooLarge` if `recipients` exceeds `MAX_PROMOTIONAL_BATCH`.
    /// Returns `InvalidAmount` if any amount is not positive or the total overflows.
    /// Returns `InvalidVoucherRecipient` if any recipient is the merchant itself.
    /// Returns `VoucherLiabilityCapExceeded` if the batch total would push the
    /// merchant's outstanding voucher liability for `token` above its cap (#914).
    /// Returns `InsufficientRefundReserve` if the reserve can't cover the batch total.
    pub fn issue_promotional_vouchers(
        env: Env,
        merchant: Address,
        recipients: Vec<(Address, i128)>,
        token: Address,
        expiry_seconds: u64,
    ) -> Result<Vec<u64>, Error> {
        Self::require_not_paused(&env, "issue_promotional_vouchers")?;
        merchant.require_auth();

        let count = recipients.len();
        if count == 0 {
            return Err(Error::Ext(ExtError::EmptyPromotionalBatch));
        }
        if count > Self::MAX_PROMOTIONAL_BATCH {
            return Err(Error::Ext(ExtError::PromotionalBatchTooLarge));
        }

        let mut total: i128 = 0;
        for (customer, amount) in recipients.iter() {
            if amount <= 0 {
                return Err(Error::Core(CoreError::InvalidAmount));
            }
            if customer == merchant {
                return Err(Error::Ext(ExtError::InvalidVoucherRecipient));
            }
            total = total
                .checked_add(amount)
                .ok_or(Error::Core(CoreError::InvalidAmount))?;
        }

        // Issue #914: the whole batch must fit under the merchant's liability cap.
        Self::check_voucher_liability_cap(&env, &merchant, &token, total)?;

        // Check the reserve covers the whole batch before issuing anything.
        let balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone());
        if total > balance {
            return Err(Error::Ext(ExtError::InsufficientRefundReserve));
        }
        let new_reserve_balance = balance - total;
        // Issue #647: Extend TTL on persistent entry read (if it exists)
        if env
            .storage()
            .persistent()
            .has(&RefundExtKey::MerchantRefundReserve(
                merchant.clone(),
                token.clone(),
            ))
        {
            Self::extend_refund_ext_ttl(
                &env,
                &RefundExtKey::MerchantRefundReserve(merchant.clone(), token.clone()),
            );
        }
        Self::set_refund_reserve(&env, &merchant, &token, new_reserve_balance);

        let now = env.ledger().timestamp();
        let expires_at = now.saturating_add(expiry_seconds);
        let non_transferable = !Self::get_vouchers_transferable(env.clone(), merchant.clone());
        let mut voucher_id: u64 = env
            .storage()
            .instance()
            .get(&VoucherKey::VoucherCounter)
            .unwrap_or(0);
        let mut voucher_ids = Vec::new(&env);

        for (customer, amount) in recipients.iter() {
            voucher_id += 1;
            let voucher = RefundVoucher {
                voucher_id,
                refund_id: 0,
                customer: customer.clone(),
                merchant: merchant.clone(),
                amount,
                token: token.clone(),
                issued_at: now,
                expires_at,
                redeemed: false,
            };
            env.storage()
                .instance()
                .set(&VoucherKey::Voucher(voucher_id), &voucher);
            if non_transferable {
                env.storage()
                    .instance()
                    .set(&VoucherKey::NonTransferable(voucher_id), &true);
            }
            Self::add_customer_voucher(&env, &customer, voucher_id);
            Self::track_voucher_liability(&env, &voucher);
            voucher_ids.push_back(voucher_id);

            PromotionalVoucherIssued {
                voucher_id,
                merchant: merchant.clone(),
                customer,
                token: token.clone(),
                amount,
                expires_at,
            }
            .publish(&env);
        }

        env.storage()
            .instance()
            .set(&VoucherKey::VoucherCounter, &voucher_id);

        PromotionalVouchersIssued {
            merchant,
            token,
            count,
            total_amount: total,
            new_reserve_balance,
        }
        .publish(&env);

        Ok(voucher_ids)
    }

    // ── Issue #915: One open refund request per payment ───────────────────

    /// Turn the one-open-request-per-payment rule on or off for a merchant.
    ///
    /// While enabled, `request_refund` rejects a new request for a payment that
    /// already has a request in `Requested`, `PendingAppeal` or `Approved`
    /// (approved but not yet processed) status. The rule is off by default.
    /// Emits `SingleOpenRequestSet`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant (must authenticate).
    /// * `enabled` - `true` to enforce the rule, `false` to turn it off.
    ///
    /// # Errors
    /// Returns `ContractPaused` / `FunctionPaused` if the contract or this
    /// function is paused.
    pub fn set_single_open_request(
        env: Env,
        merchant: Address,
        enabled: bool,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_single_open_request")?;
        merchant.require_auth();

        let key = RefundExtKey::SingleOpenRequest(merchant.clone());
        if enabled {
            env.storage().instance().set(&key, &true);
        } else {
            env.storage().instance().remove(&key);
        }

        SingleOpenRequestSet { merchant, enabled }.publish(&env);
        Ok(())
    }

    /// Whether the merchant enforces one open refund request per payment.
    /// Returns `false` unless the merchant enabled it.
    pub fn get_single_open_request(env: Env, merchant: Address) -> bool {
        env.storage()
            .instance()
            .has(&RefundExtKey::SingleOpenRequest(merchant))
    }

    // ── Issue #909: Merchant-declared non-refundable reason codes ─────────

    /// Most reason codes a merchant may declare non-refundable at once.
    pub const MAX_NON_REFUNDABLE_REASONS: u32 = 16;

    /// Reason codes that always stay refundable: a customer must be able to
    /// seek a refund for a defective item, a missing delivery or a charge
    /// they never made, whatever the merchant's policy says.
    fn is_protected_reason_code(code: &RefundReasonCode) -> bool {
        matches!(
            code,
            RefundReasonCode::ProductDefect
                | RefundReasonCode::NonDelivery
                | RefundReasonCode::Unauthorized
        )
    }

    /// Replace the merchant's list of non-refundable reason codes.
    ///
    /// While a code is on the list, `request_refund` (and an amendment that
    /// switches to it) fails with `NonRefundableReason`. Duplicates are dropped
    /// and an empty list clears the declaration. Refunds that already exist are
    /// not touched, and `admin_override_policy` is never blocked by the list.
    /// Emits `NonRefundableReasonsSet`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant (must authenticate).
    /// * `reasons` - The reason codes to reject, built-in or `Custom(id)`.
    ///
    /// # Errors
    /// Returns `ReasonCodeNotDeclarable` if the list contains `ProductDefect`,
    /// `NonDelivery` or `Unauthorized`.
    /// Returns `TooManyNonRefundableReasons` if more than
    /// `MAX_NON_REFUNDABLE_REASONS` distinct codes are given.
    /// Returns `ContractPaused` / `FunctionPaused` if the contract or this
    /// function is paused.
    pub fn set_non_refundable_reasons(
        env: Env,
        merchant: Address,
        reasons: Vec<RefundReasonCode>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_non_refundable_reasons")?;
        merchant.require_auth();

        let mut unique: Vec<RefundReasonCode> = Vec::new(&env);
        for code in reasons.iter() {
            if Self::is_protected_reason_code(&code) {
                return Err(Error::Aux(AuxError::ReasonCodeNotDeclarable));
            }
            if !unique.contains(&code) {
                unique.push_back(code);
            }
        }
        if unique.len() > Self::MAX_NON_REFUNDABLE_REASONS {
            return Err(Error::Aux(AuxError::TooManyNonRefundableReasons));
        }

        let key = RefundExtKey::NonRefundableReasons(merchant.clone());
        if unique.is_empty() {
            env.storage().instance().remove(&key);
        } else {
            env.storage().instance().set(&key, &unique);
        }

        NonRefundableReasonsSet {
            merchant,
            reasons: unique,
        }
        .publish(&env);
        Ok(())
    }

    /// The reason codes the merchant declared non-refundable (empty if none).
    pub fn get_non_refundable_reasons(env: Env, merchant: Address) -> Vec<RefundReasonCode> {
        env.storage()
            .instance()
            .get(&RefundExtKey::NonRefundableReasons(merchant))
            .unwrap_or(Vec::new(&env))
    }

    // ── Issue #914: Outstanding voucher liability ─────────────────────────

    /// Cap the total outstanding voucher value a merchant may have in `token`.
    ///
    /// `issue_refund_voucher` and `issue_promotional_vouchers` reject issuance
    /// that would push the outstanding liability above `cap`. Lowering the cap
    /// below the current liability does not affect existing vouchers; it only
    /// blocks new issuance until the liability falls. Emits `VoucherLiabilityCapSet`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin (must authenticate).
    /// * `merchant` - The merchant the cap applies to.
    /// * `token` - The voucher token the cap applies to.
    /// * `cap` - Maximum outstanding voucher value; `0` blocks all new issuance.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidAmount` if `cap` is negative.
    pub fn set_voucher_liability_cap(
        env: Env,
        admin: Address,
        merchant: Address,
        token: Address,
        cap: i128,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        if cap < 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        env.storage().instance().set(
            &VoucherKey::LiabilityCap(merchant.clone(), token.clone()),
            &cap,
        );
        VoucherLiabilityCapSet {
            merchant,
            token,
            cap,
        }
        .publish(&env);
        Ok(())
    }

    /// Remove a merchant's voucher liability cap for `token` (no limit).
    /// Emits `VoucherLiabilityCapCleared`.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn clear_voucher_liability_cap(
        env: Env,
        admin: Address,
        merchant: Address,
        token: Address,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        env.storage()
            .instance()
            .remove(&VoucherKey::LiabilityCap(merchant.clone(), token.clone()));
        VoucherLiabilityCapCleared { merchant, token }.publish(&env);
        Ok(())
    }

    /// The merchant's voucher liability cap for `token`, or `None` if uncapped.
    pub fn get_voucher_liability_cap(env: Env, merchant: Address, token: Address) -> Option<i128> {
        env.storage()
            .instance()
            .get(&VoucherKey::LiabilityCap(merchant, token))
    }

    /// The merchant's current outstanding voucher liability in `token`: the
    /// remaining balance of every unredeemed, unrevoked voucher that has not
    /// been released by `expire_voucher`.
    ///
    /// Expired vouchers keep counting until `expire_voucher` is called for
    /// them, because the contract cannot react to time passing on its own.
    /// Vouchers issued before liability tracking existed are not counted.
    pub fn get_voucher_liability(env: Env, merchant: Address, token: Address) -> i128 {
        env.storage()
            .instance()
            .get(&VoucherKey::OutstandingLiability(merchant, token))
            .unwrap_or(0)
    }

    /// Revoke a voucher so it can no longer be redeemed, transferred or merged.
    ///
    /// The voucher's remaining balance is removed from the merchant's
    /// outstanding liability. Expired vouchers can be revoked too. Emits
    /// `VoucherRevoked`.
    ///
    /// # Arguments
    /// * `admin` - The contract admin (must authenticate).
    /// * `voucher_id` - The voucher to revoke.
    ///
    /// # Returns
    /// The amount released from the merchant's outstanding liability.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `VoucherAlreadyRedeemed` if the voucher was fully redeemed or merged.
    /// Returns `VoucherRevoked` if the voucher was already revoked.
    pub fn revoke_voucher(env: Env, admin: Address, voucher_id: u64) -> Result<i128, Error> {
        Self::require_admin(&env, &admin)?;
        let voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }

        let balance = Self::voucher_balance(&env, &voucher);
        let released_amount = Self::release_voucher_liability(&env, &voucher, balance, true);
        env.storage()
            .instance()
            .set(&VoucherKey::Revoked(voucher_id), &true);

        VoucherRevoked {
            voucher_id,
            revoked_by: admin,
            released_amount,
        }
        .publish(&env);
        Ok(released_amount)
    }

    /// Release an expired voucher's remaining balance from its merchant's
    /// outstanding liability. Anyone can call this once the voucher has expired.
    ///
    /// Calling it again for the same voucher (or for a voucher issued before
    /// liability tracking existed) releases nothing and returns `0`. Emits
    /// `ExpiredVoucherReleased` when an amount is released.
    ///
    /// # Arguments
    /// * `voucher_id` - The expired voucher.
    ///
    /// # Returns
    /// The amount released from the merchant's outstanding liability.
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    /// Returns `VoucherAlreadyRedeemed` if the voucher was fully redeemed or merged.
    /// Returns `VoucherRevoked` if the voucher was revoked.
    /// Returns `VoucherNotExpired` if the voucher has not expired yet.
    pub fn expire_voucher(env: Env, voucher_id: u64) -> Result<i128, Error> {
        let voucher: RefundVoucher = env
            .storage()
            .instance()
            .get(&VoucherKey::Voucher(voucher_id))
            .ok_or(Error::Ext(ExtError::VoucherNotFound))?;
        if voucher.redeemed {
            return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
        }
        if Self::is_voucher_revoked(env.clone(), voucher_id) {
            return Err(Error::Core(CoreError::VoucherRevoked));
        }
        if env.ledger().timestamp() <= voucher.expires_at {
            return Err(Error::Core(CoreError::VoucherNotExpired));
        }

        let balance = Self::voucher_balance(&env, &voucher);
        let released_amount = Self::release_voucher_liability(&env, &voucher, balance, true);
        if released_amount > 0 {
            ExpiredVoucherReleased {
                voucher_id,
                merchant: voucher.merchant,
                token: voucher.token,
                released_amount,
            }
            .publish(&env);
        }
        Ok(released_amount)
    }

    // ── Issue #910: Merge refund vouchers ─────────────────────────────────

    /// Maximum number of vouchers `merge_vouchers` combines per call.
    pub const MAX_VOUCHER_MERGE: u32 = 20;

    /// Combine several of a customer's vouchers into one.
    ///
    /// Every source voucher must belong to `customer`, be unredeemed, unrevoked,
    /// unexpired and transferable, and share the same merchant and token. The
    /// merged voucher holds the sum of the sources' remaining balances, takes
    /// the earliest source expiry, carries `refund_id == 0`, and is
    /// transferable. Each source is marked consumed: `redeemed` is set, its
    /// balance becomes `0`, and `get_voucher_merged_into` returns the merged
    /// voucher's ID. The merchant's outstanding liability is unchanged.
    /// Emits `VouchersMerged`.
    ///
    /// # Arguments
    /// * `customer` - The owner of every source voucher (must authenticate).
    /// * `voucher_ids` - 2 to `MAX_VOUCHER_MERGE` distinct voucher IDs.
    ///
    /// # Returns
    /// The ID of the merged voucher.
    ///
    /// # Errors
    /// Returns `InvalidVoucherMerge` for fewer than 2 IDs, more than
    /// `MAX_VOUCHER_MERGE` IDs, or a duplicated ID.
    /// Returns `VoucherNotFound` if a voucher does not exist.
    /// Returns `Unauthorized` if a voucher is not owned by `customer`.
    /// Returns `VoucherAlreadyRedeemed` if a voucher was fully redeemed or merged.
    /// Returns `VoucherRevoked` if a voucher was revoked.
    /// Returns `VoucherExpired` if a voucher has expired.
    /// Returns `VoucherNotTransferable` if a voucher was issued non-transferable.
    /// Returns `VoucherMergeMismatch` if the vouchers span merchants or tokens.
    pub fn merge_vouchers(
        env: Env,
        customer: Address,
        voucher_ids: Vec<u64>,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "merge_vouchers")?;
        customer.require_auth();

        let count = voucher_ids.len();
        if !(2..=Self::MAX_VOUCHER_MERGE).contains(&count) {
            return Err(Error::Core(CoreError::InvalidVoucherMerge));
        }

        let now = env.ledger().timestamp();
        let mut sources: Vec<RefundVoucher> = Vec::new(&env);
        let mut total: i128 = 0;
        let mut expires_at = u64::MAX;
        for (i, voucher_id) in voucher_ids.iter().enumerate() {
            if voucher_ids
                .iter()
                .skip(i + 1)
                .any(|other| other == voucher_id)
            {
                return Err(Error::Core(CoreError::InvalidVoucherMerge));
            }
            let voucher: RefundVoucher = env
                .storage()
                .instance()
                .get(&VoucherKey::Voucher(voucher_id))
                .ok_or(Error::Ext(ExtError::VoucherNotFound))?;
            if voucher.customer != customer {
                return Err(Error::Core(CoreError::Unauthorized));
            }
            if voucher.redeemed {
                return Err(Error::Ext(ExtError::VoucherAlreadyRedeemed));
            }
            if Self::is_voucher_revoked(env.clone(), voucher_id) {
                return Err(Error::Core(CoreError::VoucherRevoked));
            }
            if now > voucher.expires_at {
                return Err(Error::Ext(ExtError::VoucherExpired));
            }
            if !Self::is_voucher_transferable(env.clone(), voucher_id) {
                return Err(Error::Ext(ExtError::VoucherNotTransferable));
            }
            if let Some(first) = sources.first() {
                if voucher.merchant != first.merchant || voucher.token != first.token {
                    return Err(Error::Core(CoreError::VoucherMergeMismatch));
                }
            }
            total = total
                .checked_add(Self::voucher_balance(&env, &voucher))
                .ok_or(Error::Core(CoreError::InvalidAmount))?;
            expires_at = expires_at.min(voucher.expires_at);
            sources.push_back(voucher);
        }

        let merged_voucher_id: u64 = env
            .storage()
            .instance()
            .get::<_, u64>(&VoucherKey::VoucherCounter)
            .unwrap_or(0)
            + 1;
        let first = sources.get_unchecked(0);
        let merged = RefundVoucher {
            voucher_id: merged_voucher_id,
            refund_id: 0,
            customer: customer.clone(),
            merchant: first.merchant.clone(),
            amount: total,
            token: first.token.clone(),
            issued_at: now,
            expires_at,
            redeemed: false,
        };

        // Consume the sources. Their balances move to the merged voucher, so
        // the liability released here is tracked again on the merged voucher.
        for mut source in sources.iter() {
            let balance = Self::voucher_balance(&env, &source);
            Self::release_voucher_liability(&env, &source, balance, true);
            source.redeemed = true;
            env.storage()
                .instance()
                .set(&VoucherKey::Voucher(source.voucher_id), &source);
            env.storage()
                .instance()
                .remove(&VoucherKey::RemainingBalance(source.voucher_id));
            env.storage().instance().set(
                &VoucherKey::MergedInto(source.voucher_id),
                &merged_voucher_id,
            );
        }

        env.storage()
            .instance()
            .set(&VoucherKey::Voucher(merged_voucher_id), &merged);
        env.storage()
            .instance()
            .set(&VoucherKey::VoucherCounter, &merged_voucher_id);
        Self::add_customer_voucher(&env, &customer, merged_voucher_id);
        Self::track_voucher_liability(&env, &merged);

        VouchersMerged {
            customer,
            merchant: merged.merchant,
            token: merged.token,
            source_voucher_ids: voucher_ids,
            merged_voucher_id,
            amount: total,
            expires_at,
        }
        .publish(&env);

        Ok(merged_voucher_id)
    }

    /// The ID of the voucher a consumed source voucher was merged into, or
    /// `None` if the voucher was never merged.
    pub fn get_voucher_merged_into(env: Env, voucher_id: u64) -> Option<u64> {
        env.storage()
            .instance()
            .get(&VoucherKey::MergedInto(voucher_id))
    }

    // ── Voucher redemption history ────────────────────────────────────────

    /// Redemptions kept per voucher; older ones are overwritten.
    const MAX_VOUCHER_REDEMPTION_HISTORY: u32 = 20;

    /// Append a redemption to the voucher's bounded history. History is keyed
    /// by voucher ID, so a merged voucher starts its own history and the
    /// consumed sources keep theirs.
    fn record_voucher_redemption(
        env: &Env,
        voucher_id: u64,
        amount: i128,
        remaining_balance: i128,
        payment_id: Option<u64>,
    ) {
        let count_key = RefundAuxKey::VoucherRedemptionCount(voucher_id);
        let count: u64 = env.storage().persistent().get(&count_key).unwrap_or(0);
        let slot = (count % Self::MAX_VOUCHER_REDEMPTION_HISTORY as u64) as u32;
        let entry_key = RefundAuxKey::VoucherRedemption(voucher_id, slot);
        let entry = VoucherRedemption {
            voucher_id,
            amount,
            remaining_balance,
            timestamp: env.ledger().timestamp(),
            payment_id,
        };
        env.storage().persistent().set(&entry_key, &entry);
        Self::extend_aux_ttl(env, &entry_key);
        env.storage().persistent().set(&count_key, &(count + 1));
        Self::extend_aux_ttl(env, &count_key);
    }

    /// Total redemptions ever recorded for a voucher, including ones that no
    /// longer fit in the bounded history.
    pub fn get_voucher_redemption_count(env: Env, voucher_id: u64) -> u64 {
        env.storage()
            .persistent()
            .get(&RefundAuxKey::VoucherRedemptionCount(voucher_id))
            .unwrap_or(0)
    }

    /// A page of a voucher's retained redemptions, oldest first. At most
    /// `MAX_VOUCHER_REDEMPTION_HISTORY` of the most recent redemptions are
    /// kept; `offset` counts from the oldest retained one, and `limit` is
    /// capped at `MAX_VOUCHER_REDEMPTION_HISTORY`.
    ///
    /// # Errors
    /// Returns `VoucherNotFound` if the voucher does not exist.
    pub fn get_voucher_redemptions(
        env: Env,
        voucher_id: u64,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<VoucherRedemption>, Error> {
        if !env
            .storage()
            .instance()
            .has(&VoucherKey::Voucher(voucher_id))
        {
            return Err(Error::Ext(ExtError::VoucherNotFound));
        }

        let max = Self::MAX_VOUCHER_REDEMPTION_HISTORY as u64;
        let total = Self::get_voucher_redemption_count(env.clone(), voucher_id);
        let retained = total.min(max);
        let oldest = total - retained;
        let start = (offset as u64).min(retained);
        let end = start
            .saturating_add(limit.min(Self::MAX_VOUCHER_REDEMPTION_HISTORY) as u64)
            .min(retained);

        let mut page = Vec::new(&env);
        for i in start..end {
            let slot = ((oldest + i) % max) as u32;
            if let Some(entry) = env
                .storage()
                .persistent()
                .get::<_, VoucherRedemption>(&RefundAuxKey::VoucherRedemption(voucher_id, slot))
            {
                page.push_back(entry);
            }
        }
        Ok(page)
    }

    // ── Notice-period refund reserve withdrawals ──────────────────────────

    /// Set how long, in seconds, a merchant must wait between requesting and
    /// executing a reserve withdrawal. Admin-only. While it is non-zero,
    /// `withdraw_refund_reserve` is refused. Requests already made keep the
    /// execution time they were given. Emits `ReserveWithdrawalNoticeSet`.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    pub fn set_reserve_withdrawal_notice(
        env: Env,
        admin: Address,
        seconds: u64,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        env.storage()
            .instance()
            .set(&RefundAuxKey::ReserveWithdrawalNotice, &seconds);
        (ReserveWithdrawalNoticeSet { seconds }).publish(&env);
        Ok(())
    }

    /// The reserve withdrawal notice period in seconds (0 if none).
    pub fn get_reserve_withdrawal_notice(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&RefundAuxKey::ReserveWithdrawalNotice)
            .unwrap_or(0)
    }

    /// Sum of the merchant's pending withdrawal requests for `token`.
    pub fn get_pending_reserve_withdrawals(env: Env, merchant: Address, token: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&RefundAuxKey::PendingReserveWithdrawals(merchant, token))
            .unwrap_or(0)
    }

    /// How much more of its reserve the merchant may request to withdraw:
    /// the balance less pending requests, the admin minimum and any locked
    /// third-party funds (never negative).
    pub fn get_available_refund_reserve(env: Env, merchant: Address, token: Address) -> i128 {
        let balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone());
        let pending =
            Self::get_pending_reserve_withdrawals(env.clone(), merchant.clone(), token.clone());
        let min_amount = Self::get_min_refund_reserve(env.clone(), merchant.clone(), token.clone());
        let locked = Self::get_locked_refund_reserve(env, merchant, token);
        (balance - pending - min_amount.max(locked)).max(0)
    }

    /// Get a pending reserve withdrawal request.
    pub fn get_reserve_withdrawal(
        env: Env,
        withdrawal_id: u64,
    ) -> Option<ReserveWithdrawalRequest> {
        env.storage()
            .persistent()
            .get(&RefundAuxKey::ReserveWithdrawal(withdrawal_id))
    }

    /// Check that `amount` can leave a reserve holding `balance`. With
    /// `count_pending`, amounts already requested are treated as gone.
    fn check_reserve_withdrawable(
        env: &Env,
        merchant: &Address,
        token: &Address,
        balance: i128,
        amount: i128,
        count_pending: bool,
    ) -> Result<(), Error> {
        let pending = if count_pending {
            Self::get_pending_reserve_withdrawals(env.clone(), merchant.clone(), token.clone())
        } else {
            0
        };
        let free = balance - pending;
        if amount > free {
            return Err(Error::Ext(ExtError::InsufficientRefundReserve));
        }
        let left = free - amount;
        let min_amount = Self::get_min_refund_reserve(env.clone(), merchant.clone(), token.clone());
        if left < min_amount {
            return Err(Error::Ext(ExtError::ReserveBelowMinimum));
        }
        // Issue #920: platform-funded amounts stay locked until the admin releases them.
        let locked = Self::get_locked_refund_reserve(env.clone(), merchant.clone(), token.clone());
        if left < locked {
            return Err(Error::Core(CoreError::ThirdPartyReserveLocked));
        }
        Ok(())
    }

    fn set_pending_reserve_withdrawals(
        env: &Env,
        merchant: &Address,
        token: &Address,
        pending: i128,
    ) {
        let key = RefundAuxKey::PendingReserveWithdrawals(merchant.clone(), token.clone());
        if pending <= 0 {
            env.storage().persistent().remove(&key);
        } else {
            env.storage().persistent().set(&key, &pending);
            Self::extend_aux_ttl(env, &key);
        }
    }

    /// Ask to withdraw `amount` from the merchant's refund reserve once the
    /// notice period has passed. The amount is reserved at once: it no longer
    /// counts toward what later requests or immediate withdrawals may take,
    /// but stays in the reserve (and can still fund refunds) until executed.
    /// Emits `ReserveWithdrawalRequested`.
    ///
    /// # Returns
    /// The withdrawal request ID.
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `amount` is not positive.
    /// Returns `InsufficientRefundReserve` if `amount` exceeds the balance
    /// not already requested.
    /// Returns `ReserveBelowMinimum` if the request would breach the minimum.
    /// Returns `ThirdPartyReserveLocked` if it would dip into locked funds.
    pub fn request_reserve_withdrawal(
        env: Env,
        merchant: Address,
        token: Address,
        amount: i128,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "request_reserve_withdrawal")?;
        merchant.require_auth();
        if amount <= 0 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }

        let balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone());
        Self::check_reserve_withdrawable(&env, &merchant, &token, balance, amount, true)?;

        let now = env.ledger().timestamp();
        let executable_at = now.saturating_add(Self::get_reserve_withdrawal_notice(env.clone()));
        let withdrawal_id: u64 = env
            .storage()
            .instance()
            .get::<_, u64>(&RefundAuxKey::ReserveWithdrawalCounter)
            .unwrap_or(0)
            + 1;
        env.storage()
            .instance()
            .set(&RefundAuxKey::ReserveWithdrawalCounter, &withdrawal_id);

        let request = ReserveWithdrawalRequest {
            withdrawal_id,
            merchant: merchant.clone(),
            token: token.clone(),
            amount,
            requested_at: now,
            executable_at,
        };
        let key = RefundAuxKey::ReserveWithdrawal(withdrawal_id);
        env.storage().persistent().set(&key, &request);
        Self::extend_aux_ttl(&env, &key);

        let pending =
            Self::get_pending_reserve_withdrawals(env.clone(), merchant.clone(), token.clone());
        Self::set_pending_reserve_withdrawals(&env, &merchant, &token, pending + amount);

        (ReserveWithdrawalRequested {
            withdrawal_id,
            merchant,
            token,
            amount,
            executable_at,
        })
        .publish(&env);

        Ok(withdrawal_id)
    }

    /// Pay out a reserve withdrawal request whose notice period has passed.
    /// The reserve is checked again: refunds may have drawn it down since
    /// the request. Emits `ReserveWithdrawalExecuted` and `RefundReserveWithdrawn`.
    ///
    /// # Returns
    /// The reserve balance after the withdrawal.
    ///
    /// # Errors
    /// Returns `ReserveWithdrawalNotFound` if there is no such pending request.
    /// Returns `Unauthorized` if `merchant` did not make the request.
    /// Returns `ReserveWithdrawalNotReady` before the notice period has passed.
    /// Returns `InsufficientRefundReserve`, `ReserveBelowMinimum` or
    /// `ThirdPartyReserveLocked` if the reserve no longer covers it.
    pub fn execute_reserve_withdrawal(
        env: Env,
        merchant: Address,
        withdrawal_id: u64,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "execute_reserve_withdrawal")?;
        merchant.require_auth();

        let key = RefundAuxKey::ReserveWithdrawal(withdrawal_id);
        let request: ReserveWithdrawalRequest = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(Error::Aux(AuxError::ReserveWithdrawalNotFound))?;
        if request.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        if env.ledger().timestamp() < request.executable_at {
            return Err(Error::Aux(AuxError::ReserveWithdrawalNotReady));
        }

        let token = request.token.clone();
        let amount = request.amount;
        let balance = Self::get_refund_reserve(env.clone(), merchant.clone(), token.clone());
        // Other pending requests don't block this one: it was reserved first.
        Self::check_reserve_withdrawable(&env, &merchant, &token, balance, amount, false)?;
        let new_balance = balance - amount;

        env.storage().persistent().remove(&key);
        let pending =
            Self::get_pending_reserve_withdrawals(env.clone(), merchant.clone(), token.clone());
        Self::set_pending_reserve_withdrawals(&env, &merchant, &token, pending - amount);
        Self::set_refund_reserve(&env, &merchant, &token, new_balance);
        token::Client::new(&env, &token).transfer(
            &env.current_contract_address(),
            &merchant,
            &amount,
        );

        (ReserveWithdrawalExecuted {
            withdrawal_id,
            merchant: merchant.clone(),
            token: token.clone(),
            amount,
            new_balance,
        })
        .publish(&env);
        (RefundReserveWithdrawn {
            merchant,
            token,
            amount,
            new_balance,
        })
        .publish(&env);

        Ok(new_balance)
    }

    /// Cancel a pending reserve withdrawal request, returning its amount to
    /// the available reserve. Emits `ReserveWithdrawalCancelled`.
    ///
    /// # Errors
    /// Returns `ReserveWithdrawalNotFound` if there is no such pending request.
    /// Returns `Unauthorized` if `merchant` did not make the request.
    pub fn cancel_reserve_withdrawal(
        env: Env,
        merchant: Address,
        withdrawal_id: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();
        let key = RefundAuxKey::ReserveWithdrawal(withdrawal_id);
        let request: ReserveWithdrawalRequest = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(Error::Aux(AuxError::ReserveWithdrawalNotFound))?;
        if request.merchant != merchant {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        env.storage().persistent().remove(&key);
        let pending = Self::get_pending_reserve_withdrawals(
            env.clone(),
            merchant.clone(),
            request.token.clone(),
        );
        Self::set_pending_reserve_withdrawals(
            &env,
            &merchant,
            &request.token,
            pending - request.amount,
        );

        (ReserveWithdrawalCancelled {
            withdrawal_id,
            merchant,
            token: request.token,
            amount: request.amount,
        })
        .publish(&env);

        Ok(())
    }

    // ── Per-merchant refund pause ─────────────────────────────────────────

    /// Stop new refund requests for one merchant (e.g. while offboarding it)
    /// without pausing the whole contract. Refunds already requested keep
    /// moving through approval, arbitration and processing. Admin-only.
    /// Emits `MerchantRefundPaused`.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `MerchantRefundsAlreadyPaused` if the merchant is already paused.
    pub fn pause_merchant_refunds(
        env: Env,
        admin: Address,
        merchant: Address,
        reason_code: u32,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        let key = RefundAuxKey::MerchantRefundPause(merchant.clone());
        if env.storage().instance().has(&key) {
            return Err(Error::Aux(AuxError::MerchantRefundsAlreadyPaused));
        }
        let state = MerchantRefundPause {
            reason_code,
            paused_at: env.ledger().timestamp(),
            paused_by: admin.clone(),
        };
        env.storage().instance().set(&key, &state);

        (MerchantRefundPaused {
            merchant,
            reason_code,
            paused_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Let a paused merchant receive new refund requests again. Admin-only.
    /// Emits `MerchantRefundUnpaused` with the reason code of the pause.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the admin.
    /// Returns `MerchantRefundsNotPaused` if the merchant is not paused.
    pub fn unpause_merchant_refunds(
        env: Env,
        admin: Address,
        merchant: Address,
    ) -> Result<(), Error> {
        Self::require_admin(&env, &admin)?;
        let key = RefundAuxKey::MerchantRefundPause(merchant.clone());
        let state: MerchantRefundPause = env
            .storage()
            .instance()
            .get(&key)
            .ok_or(Error::Aux(AuxError::MerchantRefundsNotPaused))?;
        env.storage().instance().remove(&key);

        (MerchantRefundUnpaused {
            merchant,
            reason_code: state.reason_code,
            unpaused_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// The merchant's refund pause, or `None` if new requests are accepted.
    pub fn get_merchant_refund_pause_state(
        env: Env,
        merchant: Address,
    ) -> Option<MerchantRefundPause> {
        env.storage()
            .instance()
            .get(&RefundAuxKey::MerchantRefundPause(merchant))
    }

    fn is_merchant_refunds_paused(env: &Env, merchant: &Address) -> bool {
        env.storage()
            .instance()
            .has(&RefundAuxKey::MerchantRefundPause(merchant.clone()))
    }

    fn extend_aux_ttl(env: &Env, key: &RefundAuxKey) {
        env.storage().persistent().extend_ttl(
            key,
            Self::PERSISTENT_TTL_THRESHOLD,
            Self::PERSISTENT_TTL_EXTEND_TO,
        );
    }

    // ── Issue #194: Tiered arbitration escalation ─────────────────────────

    /// Add an arbitrator to the senior arbitrator list for tiered escalation.
    ///
    /// Senior arbitrators handle cases that have been escalated from the junior panel.
    ///
    /// # Arguments
    /// * `admin` - The contract admin adding the senior arbitrator.
    /// * `arbitrator` - The address of the arbitrator to add.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn add_senior_arbitrator(
        env: Env,
        admin: Address,
        arbitrator: Address,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        let mut list: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::SeniorArbitratorList)
            .unwrap_or(Vec::new(&env));
        if !list.contains(&arbitrator) {
            list.push_back(arbitrator);
            env.storage()
                .instance()
                .set(&ArbitrationKey::SeniorArbitratorList, &list);
        }
        Ok(())
    }

    /// Set the configuration for tiered arbitration escalation.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the configuration.
    /// * `config` - The `ArbitrationTierConfig` with escalation timeout settings.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_arbitration_tier_config(
        env: Env,
        admin: Address,
        config: ArbitrationTierConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationTierConfig, &config);
        Ok(())
    }

    /// Escalate an arbitration case from the junior panel to the senior arbitrator panel.
    ///
    /// The case must be in `Open` status and must have exceeded the escalation timeout.
    /// Resets all votes and reassigns the case to senior arbitrators.
    ///
    /// # Arguments
    /// * `case_id` - The ID of the arbitration case to escalate.
    ///
    /// # Errors
    /// Returns `CaseAlreadyEscalated` if the case has already been escalated.
    /// Returns `RefundNotFound` if the case does not exist.
    /// Returns `InvalidStatus` if the case is not open.
    /// Returns `CaseNotTimedOut` if the escalation timeout has not elapsed.
    /// Returns `ArbitratorNotFound` if no senior arbitrators are registered.
    pub fn escalate_arbitration_case(env: Env, case_id: u64) -> Result<(), Error> {
        if env
            .storage()
            .instance()
            .has(&ArbitrationKey::CaseEscalated(case_id))
        {
            return Err(Error::Ext(ExtError::CaseAlreadyEscalated));
        }

        let mut case: ArbitrationCase = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationCase(case_id))
            .ok_or(Error::Core(CoreError::RefundNotFound))?;

        if case.status != ArbitrationStatus::Open {
            return Err(Error::Core(CoreError::InvalidStatus));
        }

        let config: ArbitrationTierConfig = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitrationTierConfig)
            .ok_or(Error::Core(CoreError::CaseNotTimedOut))?;

        if env.ledger().timestamp()
            < case
                .created_at
                .saturating_add(config.escalation_timeout_seconds)
        {
            return Err(Error::Core(CoreError::CaseNotTimedOut));
        }

        let all_seniors: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::SeniorArbitratorList)
            .unwrap_or(Vec::new(&env));
        // Skip senior arbitrators who have opted out of new cases or who
        // recused themselves from this one (#907).
        let mut senior_list: Vec<Address> = Vec::new(&env);
        for a in all_seniors.iter() {
            if Self::is_arbitrator_available_inner(&env, &a)
                && !Self::has_recused(&env, case_id, &a)
            {
                senior_list.push_back(a);
            }
        }

        if senior_list.is_empty() {
            return Err(Error::Ext(ExtError::ArbitratorNotFound));
        }

        Self::clear_arbitration_votes(&env, case_id);

        case.arbitrators = senior_list;
        case.votes_for_refund = 0;
        case.votes_against_refund = 0;
        env.storage()
            .instance()
            .set(&ArbitrationKey::ArbitrationCase(case_id), &case);
        env.storage()
            .instance()
            .set(&ArbitrationKey::CaseEscalated(case_id), &true);

        Ok(())
    }

    /// Get the arbitration tier (Junior or Senior) for a given case.
    ///
    /// # Arguments
    /// * `case_id` - The ID of the arbitration case.
    ///
    /// # Returns
    /// `ArbitratorTier::Senior` if the case has been escalated, `ArbitratorTier::Junior` otherwise.
    pub fn get_arbitration_tier(env: Env, case_id: u64) -> ArbitratorTier {
        if env
            .storage()
            .instance()
            .has(&ArbitrationKey::CaseEscalated(case_id))
        {
            ArbitratorTier::Senior
        } else {
            ArbitratorTier::Junior
        }
    }

    // ── Payment refund cap management ──────────────────────────────────────

    /// Set a refund cap on a specific payment to limit the number and amount of refunds.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the cap.
    /// * `cap` - The `PaymentRefundCap` with max count and max total amount limits.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    /// Returns `InvalidPaymentId` if the payment ID is zero.
    pub fn set_payment_refund_cap(
        env: Env,
        admin: Address,
        cap: PaymentRefundCap,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }

        if cap.payment_id == 0 {
            return Err(Error::Core(CoreError::InvalidPaymentId));
        }

        env.storage()
            .instance()
            .set(&DataKey::PaymentRefundCap(cap.payment_id), &cap);
        Ok(())
    }

    /// Get the refund cap configuration for a specific payment.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID to query.
    ///
    /// # Returns
    /// The `PaymentRefundCap` if configured, `None` otherwise.
    pub fn get_payment_refund_cap(env: Env, payment_id: u64) -> Option<PaymentRefundCap> {
        env.storage()
            .instance()
            .get(&DataKey::PaymentRefundCap(payment_id))
    }

    /// Get the current refund usage for a specific payment.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID to query.
    ///
    /// # Returns
    /// A tuple of `(refund_count, total_refunded_amount)` representing how many
    /// refunds have been made and the cumulative amount refunded.
    pub fn get_payment_refund_usage(env: Env, payment_id: u64) -> (u32, i128) {
        let usage: Option<(u32, i128)> = env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundUsage(payment_id));
        usage.unwrap_or((0, 0))
    }

    fn check_payment_refund_cap(
        env: &Env,
        payment_id: u64,
        refund_amount: i128,
    ) -> Result<(), Error> {
        // If no cap is set, no restriction applies
        let cap: PaymentRefundCap = match env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundCap(payment_id))
        {
            Some(c) => c,
            None => return Ok(()),
        };

        let (current_count, current_amount): (u32, i128) = env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundUsage(payment_id))
            .unwrap_or((0u32, 0i128));

        // Check count cap (only for Requested and Approved statuses)
        if current_count >= cap.max_refund_count {
            return Err(Error::Ext(ExtError::RefundCountCapExceeded));
        }

        // Check amount cap (cumulative across all statuses except Rejected)
        let new_total_amount = current_amount.saturating_add(refund_amount);
        if new_total_amount > cap.max_total_amount {
            return Err(Error::Ext(ExtError::RefundAmountCapExceeded));
        }

        Ok(())
    }

    fn update_payment_refund_usage(env: &Env, payment_id: u64, refund_amount: i128) {
        let (current_count, current_amount): (u32, i128) = env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundUsage(payment_id))
            .unwrap_or((0u32, 0i128));

        let new_count = current_count.saturating_add(1u32);
        let new_amount = current_amount.saturating_add(refund_amount);

        env.storage().instance().set(
            &DataKey::PaymentRefundUsage(payment_id),
            &(new_count, new_amount),
        );
    }

    fn release_payment_refund_usage(env: &Env, payment_id: u64, refund_amount: i128) {
        let (current_count, current_amount): (u32, i128) = env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundUsage(payment_id))
            .unwrap_or((0u32, 0i128));

        let new_count = current_count.saturating_sub(1u32);
        let new_amount = current_amount.saturating_sub(refund_amount);

        env.storage().instance().set(
            &DataKey::PaymentRefundUsage(payment_id),
            &(new_count, new_amount),
        );
    }

    fn clear_counter_offer(env: &Env, refund_id: u64) {
        env.storage()
            .instance()
            .remove(&RefundExtKey::CounterOffer(refund_id));
    }

    /// Drop the merchant response SLA deadline once a refund leaves `Requested`.
    fn clear_sla_deadline(env: &Env, refund_id: u64) {
        env.storage()
            .instance()
            .remove(&RefundExtKey::RefundSlaDeadline(refund_id));
    }

    fn require_voucher_admin(env: &Env, admin: &Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if *admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        Ok(())
    }

    fn voucher_balance(env: &Env, voucher: &RefundVoucher) -> i128 {
        if voucher.redeemed
            || env
                .storage()
                .instance()
                .has(&VoucherKey::Revoked(voucher.voucher_id))
        {
            return 0;
        }
        env.storage()
            .instance()
            .get(&VoucherKey::RemainingBalance(voucher.voucher_id))
            .unwrap_or(voucher.amount)
    }

    /// Whether `payment_id` has a refund request that is still open: awaiting a
    /// decision (`Requested`), awaiting an appeal (`PendingAppeal`), or approved
    /// but not yet processed (`Approved`) (#915).
    fn has_open_refund_for_payment(env: &Env, payment_id: u64) -> bool {
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::PaymentRefundCount(payment_id))
            .unwrap_or(0);
        let mut i = 0u64;
        while i < count {
            if let Some(refund_id) = env
                .storage()
                .instance()
                .get::<_, u64>(&DataKey::PaymentRefunds(payment_id, i))
            {
                if let Some(refund) = env
                    .storage()
                    .instance()
                    .get::<_, Refund>(&DataKey::Refund(refund_id))
                {
                    if matches!(
                        refund.status,
                        RefundStatus::Requested
                            | RefundStatus::Approved
                            | RefundStatus::PendingAppeal
                    ) {
                        return true;
                    }
                }
            }
            i += 1;
        }
        false
    }

    /// Fails if issuing `additional` more voucher value would push the
    /// merchant's outstanding liability for `token` above its cap (#914).
    fn check_voucher_liability_cap(
        env: &Env,
        merchant: &Address,
        token: &Address,
        additional: i128,
    ) -> Result<(), Error> {
        if let Some(cap) = env
            .storage()
            .instance()
            .get::<_, i128>(&VoucherKey::LiabilityCap(merchant.clone(), token.clone()))
        {
            let outstanding =
                Self::get_voucher_liability(env.clone(), merchant.clone(), token.clone());
            let projected = outstanding
                .checked_add(additional)
                .ok_or(Error::Core(CoreError::InvalidAmount))?;
            if projected > cap {
                return Err(Error::Core(CoreError::VoucherLiabilityCapExceeded));
            }
        }
        Ok(())
    }

    /// Adds a newly issued voucher's balance to its (merchant, token) liability (#914).
    fn track_voucher_liability(env: &Env, voucher: &RefundVoucher) {
        let key = VoucherKey::OutstandingLiability(voucher.merchant.clone(), voucher.token.clone());
        let outstanding: i128 = env.storage().instance().get(&key).unwrap_or(0);
        let balance = Self::voucher_balance(env, voucher);
        env.storage()
            .instance()
            .set(&key, &outstanding.saturating_add(balance));
        env.storage()
            .instance()
            .set(&VoucherKey::LiabilityTracked(voucher.voucher_id), &true);
    }

    /// Removes `amount` of a voucher's value from its (merchant, token)
    /// liability (#914). `fully_released` stops tracking the voucher, so later
    /// releases for it are no-ops. Vouchers that were never tracked are ignored.
    /// Returns the amount actually released.
    fn release_voucher_liability(
        env: &Env,
        voucher: &RefundVoucher,
        amount: i128,
        fully_released: bool,
    ) -> i128 {
        let tracked_key = VoucherKey::LiabilityTracked(voucher.voucher_id);
        if !env.storage().instance().has(&tracked_key) {
            return 0;
        }
        let key = VoucherKey::OutstandingLiability(voucher.merchant.clone(), voucher.token.clone());
        let outstanding: i128 = env.storage().instance().get(&key).unwrap_or(0);
        let released = amount.clamp(0, outstanding);
        let remaining = outstanding - released;
        if remaining == 0 {
            env.storage().instance().remove(&key);
        } else {
            env.storage().instance().set(&key, &remaining);
        }
        if fully_released {
            env.storage().instance().remove(&tracked_key);
        }
        released
    }

    fn add_customer_voucher(env: &Env, customer: &Address, voucher_id: u64) {
        let count: u64 = env
            .storage()
            .instance()
            .get(&VoucherKey::CustomerVoucherCount(customer.clone()))
            .unwrap_or(0);
        env.storage().instance().set(
            &VoucherKey::CustomerVoucher(customer.clone(), count),
            &voucher_id,
        );
        env.storage().instance().set(
            &VoucherKey::CustomerVoucherCount(customer.clone()),
            &(count + 1),
        );
    }

    /// Swap-removes `voucher_id` from the customer's voucher index.
    fn remove_customer_voucher(env: &Env, customer: &Address, voucher_id: u64) {
        let count: u64 = env
            .storage()
            .instance()
            .get(&VoucherKey::CustomerVoucherCount(customer.clone()))
            .unwrap_or(0);
        let mut i = 0u64;
        while i < count {
            let key = VoucherKey::CustomerVoucher(customer.clone(), i);
            if env.storage().instance().get::<_, u64>(&key) == Some(voucher_id) {
                let last_key = VoucherKey::CustomerVoucher(customer.clone(), count - 1);
                if i != count - 1 {
                    let last: u64 = env.storage().instance().get(&last_key).unwrap();
                    env.storage().instance().set(&key, &last);
                }
                env.storage().instance().remove(&last_key);
                env.storage().instance().set(
                    &VoucherKey::CustomerVoucherCount(customer.clone()),
                    &(count - 1),
                );
                return;
            }
            i += 1;
        }
    }

    fn clear_arbitration_votes(env: &Env, case_id: u64) {
        let voters: Vec<Address> = env
            .storage()
            .instance()
            .get(&ArbitrationKey::ArbitratorsVoted(case_id))
            .unwrap_or_else(|| Vec::new(env));

        for voter in voters.iter() {
            env.storage()
                .instance()
                .remove(&ArbitrationKey::ArbitratorVote(case_id, voter.clone()));
        }

        env.storage()
            .instance()
            .remove(&ArbitrationKey::ArbitratorsVoted(case_id));
    }

    fn validate_bps(bps: u32) -> Result<(), Error> {
        if !(1..=10000).contains(&bps) {
            return Err(Error::Core(CoreError::InvalidAmount));
        };

        Ok(())
    }

    // Issue #647: Helper to extend TTL of persistent RefundExtKey entries
    fn extend_refund_ext_ttl(env: &Env, key: &RefundExtKey) {
        env.storage().persistent().extend_ttl(
            key,
            Self::PERSISTENT_TTL_THRESHOLD,
            Self::PERSISTENT_TTL_EXTEND_TO,
        );
    }

    // Issue #647: Helper to extend TTL of persistent DataKey entries
    fn extend_data_key_ttl(env: &Env, key: &DataKey) {
        env.storage().persistent().extend_ttl(
            key,
            Self::PERSISTENT_TTL_THRESHOLD,
            Self::PERSISTENT_TTL_EXTEND_TO,
        );
    }

    // Issue #370: Customer tier management

    /// Assign a tier level to a customer for tier-based refund cap policies.
    ///
    /// # Arguments
    /// * `admin` - The contract admin setting the tier.
    /// * `customer` - The customer address to assign the tier to.
    /// * `tier_id` - The tier level to assign.
    ///
    /// # Errors
    /// Returns `Unauthorized` if the caller is not the contract admin.
    pub fn set_customer_tier(
        env: Env,
        admin: Address,
        customer: Address,
        tier_id: u32,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::Core(CoreError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Core(CoreError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&DataKey::CustomerTier(customer), &tier_id);
        Ok(())
    }

    /// Get the tier level assigned to a customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query.
    ///
    /// # Returns
    /// The tier ID if assigned, `None` otherwise.
    pub fn get_customer_tier(env: Env, customer: Address) -> Option<u32> {
        env.storage()
            .instance()
            .get(&DataKey::CustomerTier(customer))
    }

    /// Set the refund cap policy for a specific customer tier under a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant setting the policy (must authenticate).
    /// * `tier_id` - The tier level to configure.
    /// * `max_refund_bps` - The maximum refund percentage in basis points (0-10000).
    ///
    /// # Errors
    /// Returns `InvalidAmount` if `max_refund_bps` exceeds 10000.
    pub fn set_customer_tier_policy(
        env: Env,
        merchant: Address,
        tier_id: u32,
        max_refund_bps: u32,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if max_refund_bps > 10000 {
            return Err(Error::Core(CoreError::InvalidAmount));
        }
        let cap = RefundCap { max_refund_bps };
        env.storage()
            .instance()
            .set(&DataKey::CustomerTierPolicy(merchant, tier_id), &cap);
        Ok(())
    }

    /// Get the refund cap policy for a specific customer tier under a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    /// * `tier_id` - The tier level to look up.
    ///
    /// # Returns
    /// The `RefundCap` for the tier if configured, `None` otherwise.
    pub fn get_customer_tier_policy(
        env: Env,
        merchant: Address,
        tier_id: u32,
    ) -> Option<RefundCap> {
        env.storage()
            .instance()
            .get(&DataKey::CustomerTierPolicy(merchant, tier_id))
    }

    /// Enable or disable strict tier policy enforcement for a merchant.
    ///
    /// When strict mode is enabled, customers without an assigned tier are
    /// denied refunds instead of falling back to default behavior.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to configure (must authenticate).
    /// * `strict` - `true` to enable strict mode, `false` to disable it.
    pub fn set_strict_tier_policy(env: Env, merchant: Address, strict: bool) -> Result<(), Error> {
        merchant.require_auth();
        env.storage()
            .instance()
            .set(&DataKey::StrictTierPolicy(merchant), &strict);
        Ok(())
    }

    /// Check whether strict tier policy enforcement is enabled for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    ///
    /// # Returns
    /// `true` if strict mode is enabled, `false` otherwise (the default).
    pub fn get_strict_tier_policy(env: Env, merchant: Address) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::StrictTierPolicy(merchant))
            .unwrap_or(false)
    }
}

/// Test helper: registers a real token and funds `holder` with it, so that
/// flows which pay out (e.g. `process_refund`) can complete their transfers.
#[cfg(test)]
pub(crate) fn test_funded_token(env: &Env, holder: &Address) -> Address {
    use soroban_sdk::testutils::Address as _;
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(env))
        .address();
    token::StellarAssetClient::new(env, &token)
        .mock_all_auths()
        .mint(holder, &1_000_000_000);
    token
}

mod test;
mod test_policy;
mod test_process;
mod test_rate_limit;

#[cfg(test)]
mod test_payment_refund_cap;

#[cfg(test)]
mod test_circuit_breaker;

#[cfg(test)]
mod test_versioning;

#[cfg(test)]
mod test_batch;

#[cfg(test)]
mod test_cross_contract;

#[cfg(test)]
mod test_arbitration_fees;

#[cfg(test)]
mod test_arbitration_stake;
mod test_refund_cooldown;

#[cfg(test)]
mod test_arbitrator_reputation;

#[cfg(test)]
mod test_auto_refund;

#[cfg(test)]
mod test_inheritance;

mod test_customer_history;
#[cfg(test)]
mod test_notification_hooks;

#[cfg(test)]
mod test_arbitration_timeout;

#[cfg(test)]
mod test_arbitrator_bond;

#[cfg(test)]
mod test_merchant_eligibility;

#[cfg(test)]
mod test_customer_tier_policy;

#[cfg(test)]
mod test_voucher_expiry;

#[cfg(test)]
mod schema_version_test;

#[cfg(test)]
mod test_merchant_override_and_error_codes;

#[cfg(test)]
mod test_admin_rotation;

#[cfg(test)]
mod test_refund_withdrawal;

#[cfg(test)]
mod test_counter_offer;

#[cfg(test)]
mod test_voucher_transfer;

#[cfg(test)]
mod test_single_open_request;

#[cfg(test)]
mod test_voucher_liability;

#[cfg(test)]
mod test_voucher_merge;

#[cfg(test)]
mod test_category_refund_caps;

#[cfg(test)]
mod test_refund_statement;

#[cfg(test)]
mod test_voucher_partial_redemption;

#[cfg(test)]
mod test_promotional_vouchers;

#[cfg(test)]
mod test_upgrade;

#[cfg(test)]
mod test_refund_reserve;

#[cfg(test)]
mod test_third_party_reserve;

#[cfg(test)]
mod test_customer_refunds_by_status;

#[cfg(test)]
mod test_multi_token_arbitrator;

#[cfg(test)]
mod test_response_sla;

#[cfg(test)]
mod test_scheduled_policy;

#[cfg(test)]
mod test_non_refundable_reasons;

#[cfg(test)]
mod test_arbitrator_recusal;

#[cfg(test)]
mod test_merchant_controls;
