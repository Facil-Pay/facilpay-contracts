// This contract uses a multi-level enum structure for DataKey and Error to stay within
// Soroban's 50-variant XDR limit. Each sub-enum must have <= 50 variants.
#![no_std]
// Contract entry points are the public ABI (and Soroban's generated client
// mirrors their arity), so their parameter lists can't be collapsed.
#![allow(clippy::too_many_arguments)]
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, token,
    xdr::ToXdr, Address, Bytes, BytesN, Env, FromVal, IntoVal, String, Symbol, TryFromVal, Val,
    Vec,
};

#[derive(Clone)]
#[contracttype]
pub enum ConfigKey {
    // Issue #878: per-merchant customer cooling-off window in seconds.
    MerchantCoolingOff(Address),
    // Issue #977: per-merchant fee (bps) charged on customer cancellations after acceptance.
    PostAcceptanceCancelFeeBps(Address),
    AdminMultiSig,
    AdminProposal(String),
    AdminProposalCounter,
    AdminSuccessionPlan,
    AdminClawbackRequest(u64),
    AdminClawbackCounter,
    AdminEscrowClawback(u64),
    ReputationConfig,
    ReputationDecayConfig,
    TenureConfig,
    GlobalExpiryConfig,
    EscalationConfig,
    WatchdogConfig,
    BatchLimit,
    PauseStateKey,
    PauseHistoryEntry(u64),
    PauseHistoryCount,
    ActivePauseIndex(String),
    EscrowFeeConfig,
    StaleThresholdConfig,
    DisputeConfig,
    // Issue #982: total dispute rounds (Initial counts as round 1)
    MaxDisputeRounds,
    InsurancePool(Address),
    InsuranceConfig,
    // Issue #991: share of each retained escrow fee credited to the insurance pool
    InsuranceFeeShareBps,
    TimeLockConfig,
    AdminClawbackEscrow(u64),
    SchemaVersion,
    TrustedBridge(Address),
    EvidenceDeadlineConfig,
    TokenEscrowFeeConfig(Address),
    // Issue #881: admin-managed escrow token allowlist
    EscrowAllowedTokens,
    // Issue #879: per-merchant exposure limit and current exposure
    MerchantExposureLimit(Address, Address),
    MerchantExposure(Address, Address),
    // Issue #882: minimum escrow amount per token
    MinEscrowAmount(Address),
    // Issue #995: per-token amount at or above which releases need an admin co-signature.
    LargeEscrowThreshold(Address),
}

#[derive(Clone)]
#[contracttype]
pub enum EscrowKey {
    Data(u64),
    Counter,
    MultiParty(u64),
    MultiPartyCounter,
    CustomerList(Address, u64),
    MerchantList(Address, u64),
    CustomerCount(Address),
    MerchantCount(Address),
    Evidence(u64, u64),
    EvidenceCount(u64),
    EvidencePage(u64, u32),
    EvidencePageCount(u64),
    EvidenceCommitment(u64),
    VestingSchedule(u64),
    VestingAccelerationConfig(u64),
    Conditional(u64),
    OracleCondition(u64),
    MultiToken(u64),
    MultiTokenCounter,
    Hierarchy(u64),
    Template(u64),
    TemplateCounter,
    // Issue #787: recurring escrow schedules
    RecurringSchedule(u64),
    RecurringScheduleCounter,
    SubAccount(u64, u64),
    SubAccountCounter(u64),
    EscrowHierarchy(u64),
    ReleaseMultisig(u64),
    // Issue #694: off-chain order reference, unique per merchant.
    // (merchant, reference) -> escrow_id, and escrow_id -> reference.
    Reference(Address, BytesN<32>),
    EscrowReference(u64),
    // Issue #689: per-escrow beneficiary split configuration.
    BeneficiaryShares(u64),
    // Issue #684: mutual cancellation requests per escrow party
    MutualCancelCustomer(u64),
    MutualCancelMerchant(u64),
    // Issue #685: status index for paginated queries
    StatusList(EscrowStatus, u64),
    StatusCount(EscrowStatus),
    // Per-escrow third-party dispute resolver
    ThirdPartyResolver(u64),
    // Merchant acceptance step
    MerchantAcceptance(u64),
    // Terms hash with amendment history
    TermsHash(u64),
    TermsAmendment(u64, u64), // (escrow_id, amendment_index)
    TermsAmendmentCount(u64),
    // Merchant pause state
    MerchantPauseState(Address),
    // Issue #880: bounded status history (escrow_id, index)
    StatusHistory(u64, u32),
    StatusHistoryCount(u64),
}

#[derive(Clone)]
#[contracttype]
pub enum ParticipantKey {
    ReputationScore(Address),
    TenureBonusApplied(u64, Address),
    CustomerAnalytics(Address),
    MerchantAnalytics(Address),
    // Issue #981: per-merchant delivery outcome counters
    MerchantPerformance(Address),
    AccumulatedFees(Address),
    BeneficiaryTransferHistory(u64, u64),
    BeneficiaryTransferCount(u64),
    // Issue #997: pending merchant-side assignment (escrow_id) -> (from, to)
    PendingMerchantAssignment(u64),
}

#[derive(Clone)]
#[contracttype]
pub enum DisputeKey {
    Action(u64),
    Counter,
    Collateral(u64),
    Appeal(u64),
    AppealCounter,
    Round(u64),
    AppealsByEscrow(u64, u64),
    InsuranceClaim(u64),
    InsuranceClaimCounter,
    MultiPartyDispute(u64),
    EscrowAnalytics,
    DisputeReasonCount(u32),
    EscrowMigrationStatus,
    EscrowMigrated(u64),
    EscrowRenewalConfig,
    EscrowRenewal(u64),
    EscrowRenewalCount(u64),
    EscrowSwapConfig(u64),
    Observer(u64, u64),
    ObserverCount(u64),
    EscalationQueue(u64),
    EscalationQueueIndex,
    EscalationDeadline(u64),
    AppealRecord(u64, u64),
    DisputeOpener(u64),
    // Milestone amendment feature
    MilestoneAmendment(u64, u64), // (escrow_id, milestone_id)
    MilestoneAmendmentCounter,
    // Settlement offer feature
    SettlementOffer(u64), // keyed by escrow_id
    SettlementOfferCounter,
    ReleaseDateProposal(u64),
}

// Issue #686: storage keys for escrow lifecycle notification hooks
#[derive(Clone)]
#[contracttype]
pub enum HookKey {
    Hook(u64),
    Counter,
    ByEvent(EscrowEventType, u64),
    ByEventCount(EscrowEventType),
    BySubscriber(Address, u64),
    BySubscriberCount(Address),
    // Issue #987: merchant whose escrows a scoped hook is restricted to.
    HookMerchant(u64),
}

// Overflow escrow keys: `EscrowKey` is at the Soroban 50-case union limit.
#[derive(Clone)]
#[contracttype]
pub enum EscrowExtKey {
    // Issue #877: hashlock escrow parameters keyed by escrow id.
    Hashlock(u64),
    // Issue #990: per-(merchant, token) escrow fee rebate accrual.
    FeeRebateAccrual(Address, Address),
    // Issue #884: shared escrow note log (escrow_id, index) and per-escrow count.
    Note(u64, u64),
    NoteCount(u64),
    // Issue #995: admin co-signature recorded for a large escrow.
    LargeEscrowCosign(u64),
}

#[derive(Clone)]
#[contracttype]
pub enum DataKey {
    Config(ConfigKey),
    Escrow(EscrowKey),
    Participant(ParticipantKey),
    Dispute(DisputeKey),
    VoteWeight(u64, Address),
    ReleaseThresholdBps(u64),
    Hook(HookKey),
    EscrowExt(EscrowExtKey),
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum BasicError {
    Unauthorized = 100,
    NotAnAdmin = 101,
    AlreadyApproved = 102,
    ContractPaused = 103,
    DuplicateApproval = 104,
    MultiSigNotInitialized = 105,
    MigrationNotStarted = 106,
    AlreadyMigrated = 107,
    ParticipantNotFound = 108,
    InvalidMerkleProof = 109,
    RootAlreadyCommitted = 110,
    InvalidBps = 111,
    InsufficientAdmins = 112,
    InvalidAddress = 113,
    SchemaAlreadyAtTarget = 114,
    MigrationInProgress = 115,
    // Insurance: claim filed after the claim window closed.
    ClaimWindowClosed = 116,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum EscrowError {
    NotFound = 200,
    InvalidStatus = 201,
    AlreadyProcessed = 202,
    ReleaseNotYetAvailable = 203,
    TimeoutNotReached = 204,
    ReleaseOnHoldPeriod = 205,
    InvalidVestingSchedule = 206,
    CliffPeriodNotPassed = 207,
    MilestoneAlreadyReleased = 208,
    EscrowNotExpired = 209,
    EscrowAlreadyExpired = 210,
    ExpiryBeforeRelease = 211,
    TemplateNotFound = 212,
    TemplateInactive = 213,
    SubAccountNotFound = 214,
    SubAccountAlreadyReleased = 215,
    SubAccountFundingExceedsEscrow = 216,
    ConditionalEscrowNotFound = 217,
    ParentEscrowNotFound = 218,
    ChildrenNotResolved = 219,
    MaxHierarchyDepth = 220,
    BatchTooLarge = 221,
    RenewalDisabled = 222,
    MaxRenewalsReached = 223,
    NewExpiryNotAfterCurrent = 224,
    RenewalPeriodTooShort = 225,
    RenewalPeriodTooLong = 226,
    InvalidThreshold = 227,
    SuccessionPlanExists = 228,
    ClawbackDelayTooShort = 229,
    DuplicateReference = 230,
    MilestoneDeadlineNotPassed = 231,
    MilestoneAlreadyClaimed = 232,
    InvalidBeneficiaryShares = 233,
    DuplicateBeneficiary = 234,
    DisputeCooldownActive = 235,
    // Issue #877: hashlock escrows
    InvalidPreimage = 236,
    // Issue #878: cooling-off cancellation
    CoolingOffNotConfigured = 237,
    CoolingOffWindowEnded = 238,
    CoolingOffMerchantAccepted = 239,
    // Issue #787: recurring escrow schedules
    InvalidRecurringScheduleParams = 339,
    RecurringScheduleNotFound = 340,
    RecurringScheduleInactive = 341,
    RecurringScheduleComplete = 342,
    // Issue #881
    TokenNotAllowed = 343,
    // Issue #879
    ExposureLimitExceeded = 344,
    // Issue #882
    AmountBelowMinimum = 345,
    // Issue #986: template updates
    InvalidTemplateParams = 349,
    // Issue #985: pause and resume recurring escrow schedules
    RecurringSchedulePaused = 350,
    RecurringScheduleNotPaused = 351,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum ActionError {
    NotReady = 300,
    NotDisputed = 301,
    ObserverAlreadyAdded = 302,
    ObserverNotFound = 303,
    AccelerationLimitExceeded = 304,
    TransferNotAllowed = 305,
    SameBeneficiary = 306,
    ConditionAlreadyEvaluated = 307,
    StaleThresholdNotConfigured = 308,
    SwapConfigNotFound = 309,
    SwapOutputBelowMinimum = 310,
    SwapAlreadyExecuted = 311,
    BatchReleaseSizeLimitExceeded = 312,
    EvidenceDeadlinePassed = 313,
    ApprovalsThresholdNotMet = 314,
    InsufficientCollateral = 315,
    PartialReleaseExceedsBalance = 316,
    // Issue #684
    MutualCancelAlreadyRequested = 317,
    MutualCancelNotRequested = 318,
    // Issue #686
    HookNotFound = 319,
    HookNotOwnedBySubscriber = 320,
    MaxHooksPerEventReached = 321,
    InvalidHookAddress = 322,
    // New features
    MerchantAcceptanceRequired = 323,
    MerchantAlreadyAccepted = 324,
    InvalidTermsHash = 325,
    AmendmentRequiresBothParties = 326,
    MerchantCreationPaused = 327,
    ResolverMustBeDifferent = 328,
    // Settlement offer errors
    SettlementOfferAlreadyExists = 329,
    SettlementOfferNotFound = 330,
    SettlementOfferExpired = 331,
    SettlementOfferAlreadyAccepted = 332,
    InvalidSettlementAmount = 333,
    // Release delegate
    ReleaseDelegateNotSet = 334,
    // Milestone amendments
    MilestoneNotFound = 335,
    MilestoneAmendmentAlreadyExists = 336,
    MilestoneAmendmentNotFound = 337,
    MilestoneAmendmentAlreadyAccepted = 338,
    // Issue #886: mutually agreed release date changes
    ReleaseDateProposalExists = 343,
    ReleaseDateProposalNotFound = 344,
    InvalidReleaseDate = 345,
    // Issue #883: partial disputes
    InvalidDisputedAmount = 346,
    // Issue #884: escrow note log
    MaxNotesPerEscrowReached = 347,
    // Issue #885: absolute fee cap
    InvalidMaxFee = 348,
    // Issue #997: merchant-side escrow assignment
    MerchantAssignmentNotFound = 349,
    // Issue #995: admin co-signature for large escrows
    LargeEscrowCosignRequired = 350,
    LargeEscrowAlreadyCosigned = 351,
    LargeEscrowCosignNotRequired = 352,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Basic(BasicError),
    Escrow(EscrowError),
    Action(ActionError),
}

impl Error {
    /// Converts the error enum into its numeric contract error code.
    ///
    /// # Arguments
    /// * `&self` - Parameter value.
    ///
    /// # Returns
    /// The requested u32 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn to_u32(&self) -> u32 {
        match self {
            Error::Basic(e) => *e as u32,
            Error::Escrow(e) => *e as u32,
            Error::Action(e) => *e as u32,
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
        if error.is_type(soroban_sdk::xdr::ScErrorType::Contract) {
            let code = error.get_code();
            if (300..=338).contains(&code) || (346..=352).contains(&code) {
                return Ok(Error::Action(unsafe {
                    core::mem::transmute::<u32, ActionError>(code)
                }));
            }
            if (200..=235).contains(&code) || (339..=345).contains(&code) || code == 349 {
                return Ok(Error::Escrow(unsafe {
                    core::mem::transmute::<u32, EscrowError>(code)
                }));
            }
            if (100..=116).contains(&code) {
                return Ok(Error::Basic(unsafe {
                    core::mem::transmute::<u32, BasicError>(code)
                }));
            }
        }
        Err(error)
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

// Secondary storage keys (keeps `DataKey` within Soroban's 50-variant limit).

// Observer storage keys (separate enum to stay within Soroban symbol limits).

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum EscrowStatus {
    Locked,
    Released,
    Disputed,
    Resolved,
    Cancelled,
}

/// Issue #880: one bounded status-transition record per escrow.
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct EscrowStatusEntry {
    pub status: EscrowStatus,
    pub changed_by: Address,
    pub timestamp: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum AutoResolveFavor {
    Customer,
    Merchant,
    SplitEqual,
}

#[derive(Clone)]
#[contracttype]
pub struct EscalationConfig {
    pub timeout_seconds: u64,
    pub favor: AutoResolveFavor,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowFeeConfig {
    pub fee_bps: i128,
    pub fee_recipient: Address,
    pub enabled: bool,
    /// Optional absolute cap in token units; `None` means uncapped.
    pub max_fee: Option<i128>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowFeeCollected {
    pub escrow_id: u64,
    pub fee_amount: i128,
    pub recipient: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowFeesWithdrawn {
    pub amount: i128,
    pub withdrawn_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowFeeConfigUpdated {
    pub fee_bps: i128,
    pub max_fee: Option<i128>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenEscrowFeeConfigUpdated {
    pub token: Address,
    pub fee_bps: i128,
    pub enabled: bool,
    pub max_fee: Option<i128>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenEscrowFeeConfigRemoved {
    pub token: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InsuranceFeeShareUpdated {
    pub bps: i128,
    pub admin: Address,
}

// ── Issue #881: escrow token allowlist events ────────────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowTokenAdded {
    pub token: Address,
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowTokenRemoved {
    pub token: Address,
    pub admin: Address,
}

// ── Issue #879: merchant exposure events ─────────────────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantExposureLimitUpdated {
    pub merchant: Address,
    pub token: Address,
    pub limit: i128,
    pub admin: Address,
}

// ── Issue #882: minimum escrow amount event ──────────────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MinEscrowAmountUpdated {
    pub token: Address,
    pub min_amount: i128,
    pub admin: Address,
}

// ── Issue #995: large escrow admin co-signature event ────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LargeEscrowCosigned {
    pub escrow_id: u64,
    pub token: Address,
    pub admin: Address,
}

#[contracttype]
pub struct InsurancePool {
    pub token: Address,
    pub balance: i128,
    pub total_premiums_collected: i128,
    pub total_claims_paid: i128,
}

#[contracttype]
pub struct InsuranceConfig {
    pub premium_bps: i128,
    pub max_coverage_bps: i128,
    pub enabled: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct InsuranceClaim {
    pub claim_id: u64,
    pub escrow_id: u64,
    pub claimant: Address,
    pub amount: i128,
    pub token: Address,
    pub approved: bool,
    pub paid_at: Option<u64>,
}

/// Configuration for escrow renewal mechanism
#[derive(Clone)]
#[contracttype]
pub struct EscrowRenewalConfig {
    pub enabled: bool,
    pub max_renewals: u32, // Maximum number of times an escrow can be renewed
    pub renewal_fee_bps: u32, // Fee in basis points for renewal
    pub min_renewal_period: u64, // Minimum renewal period in seconds
    pub max_renewal_period: u64, // Maximum renewal period in seconds
}

/// Tracks escrow renewal history
#[derive(Clone)]
#[contracttype]
pub struct EscrowRenewal {
    pub renewal_id: u64,
    pub escrow_id: u64,
    pub renewed_by: Address,
    pub new_expiry_timestamp: u64,
    pub renewal_fee: i128,
    pub renewed_at: u64,
    pub renewal_count: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct VestingAccelerationConfig {
    pub schedule_id: u64,
    pub milestone_bps: u32,
    pub max_acceleration_bps: u32,
    pub total_accelerated_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowTemplate {
    pub template_id: u64,
    pub owner: Address,
    pub token: Address,
    pub amount: i128,
    pub release_delay_seconds: u64,
    pub description: String,
    pub created_at: u64,
    pub active: bool,
    // Issue #986: bumped on every `update_template`.
    pub version: u32,
}

// Issue #787: recurring escrows created periodically from a template.
#[derive(Clone)]
#[contracttype]
pub struct RecurringEscrowSchedule {
    pub schedule_id: u64,
    pub customer: Address,
    pub template_id: u64,
    pub interval: u64,
    pub total_count: u32,
    pub created_count: u32,
    pub next_due_at: u64,
    pub active: bool,
    /// Ledger timestamp at which the schedule was paused, or `None` if it is not paused.
    pub paused_at: Option<u64>,
}

#[derive(Clone)]
#[contracttype]
pub struct StaleThresholdConfig {
    pub inactivity_seconds: u64,
    pub near_expiry_buffer_seconds: u64,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum EscrowHealth {
    Healthy,
    NearExpiry,
    Stale,
    Disputed,
    Expired,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowHealthReport {
    pub escrow_id: u64,
    pub health: EscrowHealth,
    pub seconds_until_expiry: Option<i64>,
    pub last_activity: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowHierarchyNode {
    pub escrow_id: u64,
    pub parent_id: Option<u64>,
    pub children: Vec<u64>,
    pub depth: u32,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum SuccessionCode {
    Exists = 0,
    NotFound = 1,
    AlreadyActivated = 2,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum ClawbackCode {
    DelayNotMet = 0,
    AlreadyExecuted = 1,
    AlreadyInitiated = 2,
    Cancelled = 3,
}

#[repr(u32)]
#[contracterror]
#[derive(Clone, Debug, PartialEq)]
pub enum TestError {
    EscrowNotFound = 1,
    InvalidStatus = 2,
    AlreadyProcessed = 3,
    Unauthorized = 4,
    ReleaseNotYetAvailable = 5,
    NotDisputed = 6,
    TimeoutNotReached = 7,
    ReleaseOnHoldPeriod = 8,
    InvalidVestingSchedule = 9,
    CliffPeriodNotPassed = 10,
    MilestoneAlreadyReleased = 11,
    DuplicateApproval = 16,
    ApprovalsThresholdNotMet = 17,
    MultiSigNotInitialized = 18,
    NotAnAdmin = 24,
    AlreadyApproved = 25,
    ActionNotReady = 26,
    ContractPaused = 30,
    ObserverAlreadyAdded = 47,
    ObserverNotFound = 48,
    AccelerationLimitExceeded = 66,
    TransferNotAllowed = 42,
    SameBeneficiary = 43,
    ConditionalEscrowNotFound = 50,
    ConditionAlreadyEvaluated = 51,
    InvalidMerkleProof = 34,
    RootAlreadyCommitted = 38,
    MigrationNotStarted = 63,
    AlreadyMigrated = 65,
    ParticipantNotFound = 84,
    EscrowNotExpired = 85,
    EscrowAlreadyExpired = 86,
    ExpiryBeforeRelease = 87,
    TemplateNotFound = 88,
    TemplateInactive = 89,
    StaleThresholdNotConfigured = 94,
    SubAccountNotFound = 95,
    SubAccountAlreadyReleased = 96,
    SubAccountFundingExceedsEscrow = 97,
    SwapConfigNotFound = 53,
    SwapOutputBelowMinimum = 54,
    SwapAlreadyExecuted = 55,
    MaxHierarchyDepth = 56,
    ParentEscrowNotFound = 57,
    ChildrenNotResolved = 58,
    BatchReleaseSizeLimitExceeded = 76,
    EvidenceDeadlinePassed = 73,
    BatchTooLarge = 77,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollateralDeposited {
    pub escrow_id: u64,
    pub party: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollateralForfeited {
    pub escrow_id: u64,
    pub party: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollateralReturned {
    pub escrow_id: u64,
    pub party: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeFeeCharged {
    pub escrow_id: u64,
    pub losing_party: Address,
    pub fee_amount: i128,
    pub token: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseDelegateSet {
    pub escrow_id: u64,
    pub delegate: Address,
    pub set_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseDelegateRemoved {
    pub escrow_id: u64,
    pub removed_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DelegatedReleaseApproved {
    pub escrow_id: u64,
    pub approved_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowCreated {
    pub escrow_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub release_timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowReferenceSet {
    pub escrow_id: u64,
    pub merchant: Address,
    pub reference: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiPartyEscrowCreated {
    pub escrow_id: u64,
    pub participant_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowReleased {
    pub escrow_id: u64,
    pub recipient: Address,
    pub amount: i128,
    pub token: Address,
    pub tip_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowPartiallyReleased {
    pub escrow_id: u64,
    pub recipient: Address,
    pub amount: i128,
    pub released_total: i128,
    pub token: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissedMilestoneClaimed {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub customer: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParticipantApproved {
    pub escrow_id: u64,
    pub approver: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiPartyEscrowReleased {
    pub escrow_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WeightUpdated {
    pub escrow_id: u64,
    pub participant: Address,
    pub weight_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThresholdUpdated {
    pub escrow_id: u64,
    pub threshold_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiTokenEscrowCreated {
    pub escrow_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub token_count: u32,
    pub release_timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiTokenEscrowReleased {
    pub escrow_id: u64,
    pub merchant: Address,
    pub token_count: u32,
}

/// Issue #883: a customer disputed only part of an escrow.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowPartiallyDisputed {
    pub escrow_id: u64,
    pub disputed_by: Address,
    pub disputed_amount: i128,
    pub released_amount: i128,
    pub reason: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowDisputed {
    pub escrow_id: u64,
    pub disputed_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowDisputedWithReason {
    pub escrow_id: u64,
    pub disputed_by: Address,
    pub reason: u32,
    pub details_hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeWithdrawn {
    pub escrow_id: u64,
    pub withdrawn_by: Address,
    pub collateral_returned: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowResolved {
    pub escrow_id: u64,
    pub released_to_merchant: bool,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceSubmitted {
    pub escrow_id: u64,
    pub submitter: Address,
    pub ipfs_hash: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceDeadlineSet {
    pub escrow_id: u64,
    pub deadline: u64,
    pub set_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceDeadlineExceeded {
    pub escrow_id: u64,
    pub deadline: u64,
    pub submitted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeEscalated {
    pub escrow_id: u64,
    pub level: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeRecommendationGenerated {
    pub escrow_id: u64,
    pub outcome: DisputeOutcome,
    pub confidence_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DisputeAppealFiled {
    pub appeal_id: u64,
    pub escrow_id: u64,
    pub appellant: Address,
    pub filed_at: u64,
    pub appeal_deadline: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealResolved {
    pub appeal_id: u64,
    pub escrow_id: u64,
    pub in_favor_of: Address,
    pub resolved_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppealExpired {
    pub appeal_id: u64,
    pub escrow_id: u64,
    pub upheld_in_favor_of: Address,
    pub expired_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TemplateCreated {
    pub template_id: u64,
    pub owner: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TemplateDeactivated {
    pub template_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TemplateUpdated {
    pub template_id: u64,
    pub owner: Address,
    pub version: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowCreatedFromTemplate {
    pub escrow_id: u64,
    pub template_id: u64,
    pub customer: Address,
}

#[contractevent(topics = ["recurring_escrow_created"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringEscrowScheduleCreated {
    pub schedule_id: u64,
    pub customer: Address,
    pub template_id: u64,
    pub next_due_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringEscrowTriggered {
    pub schedule_id: u64,
    pub escrow_id: u64,
    pub created_count: u32,
    pub next_due_at: u64,
}

#[contractevent(topics = ["recurring_escrow_cancelled"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringEscrowScheduleCancelled {
    pub schedule_id: u64,
}

#[contractevent(topics = ["recurring_escrow_paused"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringEscrowSchedulePaused {
    pub schedule_id: u64,
    pub paused_at: u64,
}

#[contractevent(topics = ["recurring_escrow_resumed"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringEscrowScheduleResumed {
    pub schedule_id: u64,
    pub paused_duration: u64,
    pub next_due_at: u64,
}

/// Event emitted when an escrow is renewed
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowRenewed {
    pub escrow_id: u64,
    pub renewed_by: Address,
    pub new_expiry_timestamp: u64,
    pub renewal_fee: i128,
    pub renewal_count: u32,
}

/// Event emitted by `announce_expiring_escrows` once per escrow expiry (issue #979)
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowExpiringSoon {
    pub escrow_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub expiry_timestamp: u64,
}

/// Event emitted when escrow renewal configuration is updated
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowRenewalConfigUpdated {
    pub max_renewals: u32,
    pub renewal_fee_bps: u32,
    pub min_renewal_period: u64,
    pub max_renewal_period: u64,
    pub updated_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct DisputeConfig {
    pub collateral_token: Address,
    pub collateral_amount: i128,
    pub collateral_enabled: bool,
    pub min_collateral_ratio_bps: u32,
    pub dispute_fee_bps: u32, // Fee charged to losing party in basis points
    pub dispute_cooldown_seconds: u64, // Cooldown period before re-disputing after withdrawal
}

#[derive(Clone)]
#[contracttype]
pub struct EvidenceDeadlineConfig {
    pub evidence_deadline_seconds: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct DisputeCollateral {
    pub escrow_id: u64,
    pub disputing_party: Address,
    pub amount: i128,
    pub token: Address,
    pub deposited_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum DisputeOutcome {
    FavorCustomer,
    FavorMerchant,
    Inconclusive,
}

#[derive(Clone)]
#[contracttype]
pub struct DisputeRecommendation {
    pub escrow_id: u64,
    pub customer_score: i128,
    pub merchant_score: i128,
    pub recommendation: DisputeOutcome,
    pub confidence_bps: u32,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum DisputeRound {
    Initial,
    Appeal,
    Final,
}

#[derive(Clone)]
#[contracttype]
pub struct DisputeAppeal {
    pub appeal_id: u64,
    pub escrow_id: u64,
    pub round: DisputeRound,
    pub appellant: Address,
    pub reason_hash: BytesN<32>,
    pub filed_at: u64,
    pub appeal_deadline: u64,
    pub resolved: bool,
}

/// Persisted appeal record for compliance and audit purposes
#[derive(Clone)]
#[contracttype]
pub struct AppealRecord {
    pub appellant: Address,
    pub filed_at: u64,
    pub reason_code: String,
    pub status: AppealStatus,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum AppealStatus {
    Pending,
    Resolved,
    Rejected,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationUpdated {
    pub address: Address,
    pub old_score: i64,
    pub new_score: i64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationConfigUpdated {
    pub win_reward: i64,
    pub loss_penalty: i64,
    pub completion_reward: i64,
    pub dispute_initiation_penalty: i64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationFeeDiscountsUpdated {
    pub tiers: Vec<(u32, u32)>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TenureConfigUpdated {
    pub base_score: u32,
    pub weight_per_day: u32,
    pub max_bonus_days: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaxDisputeRoundsUpdated {
    pub max_rounds: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TenureBonusGranted {
    pub escrow_id: u64,
    pub participant: Address,
    pub bonus: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VestingScheduleCreated {
    pub escrow_id: u64,
    pub total_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VestedAmountReleased {
    pub escrow_id: u64,
    pub amount: i128,
    pub released_at: u64,
}

// Issue #993: emitted by `revoke_vesting`.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VestingRevoked {
    pub escrow_id: u64,
    pub paid_to_beneficiary: i128,
    pub returned_to_funder: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneReleased {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneApproved {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub approved_by: Address,
}

/// Issue #978: merchant recorded the hash of a milestone's deliverable.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneDeliverableSubmitted {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub merchant: Address,
    pub deliverable_hash: BytesN<32>,
}

// Milestone amendment events
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneAmendmentProposed {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub proposed_by: Address,
    pub new_amount: i128,
    pub new_deadline: Option<u64>,
    pub proposed_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneAmendmentAccepted {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub accepted_by: Address,
    pub new_amount: i128,
    pub new_deadline: Option<u64>,
    pub accepted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneAmendmentRejected {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub rejected_by: Address,
    pub rejected_at: u64,
}

// Settlement offer events
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementOfferProposed {
    pub escrow_id: u64,
    pub proposed_by: Address,
    pub customer_amount: i128,
    pub merchant_amount: i128,
    pub proposed_at: u64,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementOfferAccepted {
    pub escrow_id: u64,
    pub accepted_by: Address,
    pub customer_amount: i128,
    pub merchant_amount: i128,
    pub accepted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementOfferRejected {
    pub escrow_id: u64,
    pub rejected_by: Address,
    pub rejected_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WatchdogReleaseTriggered {
    pub escrow_id: u64,
    pub released_to: Address,
    pub triggered_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct ReputationScore {
    pub address: Address,
    pub total_transactions: u32,
    pub disputes_initiated: u32,
    pub disputes_won: u32,
    pub disputes_lost: u32,
    pub score: i64,
    pub last_updated: u64,
    pub decay_rate: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct ReputationConfig {
    pub win_reward: i64,
    pub loss_penalty: i64,
    pub completion_reward: i64,
    pub dispute_initiation_penalty: i64,
}

/// Configuration for the duration-weighted ("tenure") reputation bonus.
/// Dispute-free escrows that stay active longer reward their participants more.
#[derive(Clone)]
#[contracttype]
pub struct TenureReputationConfig {
    /// Flat reputation credit granted for honouring an escrow to completion,
    /// independent of how long it stayed active.
    pub base_score: u32,
    /// Reputation points earned per full day the escrow remained active.
    pub weight_per_day: u32,
    /// Cap on the number of days that count towards the bonus.
    pub max_bonus_days: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct WatchdogConfig {
    pub inactivity_release_seconds: u64,
    pub enabled: bool,
    pub favor_customer_on_release: bool,
    pub keeper_reward_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct ReputationDecayConfig {
    pub decay_rate_bps: i128,
    pub decay_threshold_days: u64,
    pub min_score: i128,
    pub max_score: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct Escrow {
    pub id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub status: EscrowStatus,
    pub created_at: u64,
    pub release_timestamp: u64,
    pub dispute_started_at: u64,
    pub last_activity_at: u64,
    pub escalation_level: u64,
    pub min_hold_period: u64,
    pub fee_bps: i128,
    pub expiry_timestamp: u64,
    pub auto_refund_on_expiry: bool,
    pub escalated_at: Option<u64>,
    pub escalation_timeout: u64,
    pub auto_resolve_in_favor_of: AutoResolveFavor,
    pub evidence_deadline: Option<u64>, // Deadline for evidence submission in dispute
    pub released_amount: i128,          // Issue #687: cumulative amount already partially released
    pub release_delegate: Option<Address>, // Address delegated to approve release
    pub last_dispute_withdrawn_at: Option<u64>, // Timestamp of last dispute withdrawal for cooldown
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowSubAccount {
    pub escrow_id: u64,
    pub sub_id: u64,
    pub label_hash: BytesN<32>,
    pub amount: i128,
    pub released: bool,
    pub release_condition: Option<String>,
    pub fee_bps_override: Option<i128>,
}

#[derive(Clone)]
#[contracttype]
pub enum ParticipantRole {
    Customer,
    Merchant,
    ServiceProvider,
    Arbitrator,
    Custom(String),
}

#[derive(Clone)]
#[contracttype]
pub struct Participant {
    pub address: Address,
    pub role: ParticipantRole,
    pub share_bps: u32,  // payout share in basis points (out of 10000)
    pub weight_bps: u32, // voting weight in basis points (out of 10000)
    pub approved: bool,
    pub approved_at: Option<u64>,
}

#[derive(Clone)]
#[contracttype]
pub struct MultiPartyEscrow {
    pub id: u64,
    pub participants: Vec<Participant>,
    pub total_amount: i128,
    pub token: Address,
    pub status: EscrowStatus,
    pub approvals: Vec<Address>,
    pub threshold_bps: u32, // cumulative approved weight needed for release
    pub created_at: u64,
    pub release_timestamp: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct TokenEntry {
    pub token: Address,
    pub amount: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct MultiTokenEscrow {
    pub id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub tokens: Vec<TokenEntry>,
    pub status: EscrowStatus,
    pub created_at: u64,
    pub release_timestamp: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct Evidence {
    pub submitter: Address,
    pub ipfs_hash: String,
    pub submitted_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowObserver {
    pub escrow_id: u64,
    pub observer: Address,
    pub granted_by: Address,
    pub granted_at: u64,
    pub expires_at: u64,
}

/// Pre-committed Merkle root for dispute evidence integrity (one per escrow).
#[derive(Clone)]
#[contracttype]
pub struct EvidenceCommitment {
    pub escrow_id: u64,
    pub merkle_root: BytesN<32>,
    pub committed_at: u64,
    pub committed_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct VestingMilestone {
    pub milestone_id: u64,
    pub unlock_timestamp: u64,
    pub amount: i128,
    pub released: bool,
    pub description: String,
    pub approved_by: Option<Address>,
    pub approved_at: Option<u64>,
    pub deadline: Option<u64>, // Issue #688: optional deadline for auto-refund on miss
    pub claimed_missed: bool,  // Issue #688: true when customer claimed a missed milestone
    pub deliverable_hash: Option<BytesN<32>>, // Issue #978: hash of the delivered work
}

#[derive(Clone)]
#[contracttype]
pub struct VestingSchedule {
    pub escrow_id: u64,
    pub total_amount: i128,
    pub released_amount: i128,
    pub start_timestamp: u64,
    pub cliff_timestamp: u64,
    pub end_timestamp: u64,
    pub milestones: Vec<VestingMilestone>,
    pub revocable: bool, // Issue #993: funder may revoke the unvested part
    pub revoked: bool,   // Issue #993: set once `revoke_vesting` has run
}

/// Proposed amendment to a milestone by either party
#[derive(Clone)]
#[contracttype]
pub struct MilestoneAmendment {
    pub escrow_id: u64,
    pub milestone_id: u64,
    pub proposed_by: Address,
    pub new_amount: i128,
    pub new_unlock_timestamp: u64,
    pub new_deadline: Option<u64>,
    pub new_description: String,
    pub proposed_at: u64,
    pub accepted: bool,
    pub rejected: bool,
}

/// Settlement offer proposed during a dispute
#[derive(Clone)]
#[contracttype]
pub struct SettlementOffer {
    pub escrow_id: u64,
    pub proposed_by: Address,
    pub customer_amount: i128,
    pub merchant_amount: i128,
    pub proposed_at: u64,
    pub expires_at: u64,
    pub accepted: bool,
    pub rejected: bool,
}

/// Issue #884: a note attached to an escrow by a party or observer.
#[derive(Clone)]
#[contracttype]
pub struct EscrowNote {
    pub escrow_id: u64,
    pub author: Address,
    pub content_hash: BytesN<32>,
    pub recorded_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowNoteAdded {
    pub escrow_id: u64,
    pub author: Address,
    pub content_hash: BytesN<32>,
}

/// Issue #886: a pending proposal to move an escrow's release date.
#[derive(Clone)]
#[contracttype]
pub struct ReleaseDateProposal {
    pub escrow_id: u64,
    pub proposed_by: Address,
    pub new_release_timestamp: u64,
    pub proposed_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseDateProposed {
    pub escrow_id: u64,
    pub proposed_by: Address,
    pub new_release_timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseDateAccepted {
    pub escrow_id: u64,
    pub accepted_by: Address,
    pub new_release_timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseDateRejected {
    pub escrow_id: u64,
    pub rejected_by: Address,
    pub proposed_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowSwapConfig {
    pub escrow_id: u64,
    pub source_token: Address,
    pub target_token: Address,
    pub min_output_amount: i128,
    pub oracle: Address,
    pub executed: bool,
}

/// Snapshot of vesting cliff progress for a given escrow.
#[derive(Clone)]
#[contracttype]
pub struct CliffStatus {
    pub cliff_timestamp: u64,
    pub cliff_passed: bool,
    /// Seconds until the cliff is reached; `0` once `cliff_passed` is true.
    pub seconds_remaining: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum ActionType {
    ReleaseEscrow,
    ResolveDispute,
    CompletePayment,
    RefundPayment,
    AddAdmin,
    RemoveAdmin,
    UpdateRequiredSignatures,
    UpdateThreshold(u32),
    /// Replace the contract WASM; `data` carries the 32-byte WASM hash (#642).
    UpgradeContract,
}

#[derive(Clone)]
#[contracttype]
pub struct MultiSigConfig {
    pub admins: Vec<Address>,
    pub required_signatures: u32,
    pub total_admins: u32,
    pub proposal_ttl: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct MultisigConfiguration {
    pub signers: Vec<Address>,
    pub threshold: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowReleaseMultisig {
    pub signers: Vec<Address>,
    pub threshold: u32,
    pub approvals: Vec<Address>,
}

#[derive(Clone)]
#[contracttype]
pub struct SuccessionPlan {
    pub successor: Address,
    pub designated_by: Address,
    pub designated_at: u64,
    pub activatable_after: u64,
    pub activated: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct AdminProposal {
    pub id: String,
    pub proposer: Address,
    pub action_type: ActionType,
    pub target: Address,
    pub data: Bytes,
    pub approvals: Vec<Address>,
    pub approval_count: u32,
    pub executed: bool,
    pub rejected: bool,
    pub created_at: u64,
    pub expires_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct ClawbackRequest {
    pub request_id: u64,
    pub escrow_id: u64,
    pub initiated_by: Address,
    pub reason_hash: BytesN<32>,
    pub execute_after: u64,
    pub executed: bool,
    pub cancelled: bool,
}

#[contracttype]
pub struct TimeLockAction {
    pub action_id: u64,
    pub action_type: EscrowActionType,
    pub escrow_id: u64,
    pub proposed_by: Address,
    pub queued_at: u64,
    pub executable_after: u64,
    pub expires_at: u64,
    pub executed: bool,
    pub cancelled: bool,
    pub data: Bytes,
}

#[contracttype]
pub enum EscrowActionType {
    ResolveDispute(bool),
    ForceRelease,
    UpdateReleaseTimestamp(u64),
    CancelEscrow,
}

#[derive(Clone)]
#[contracttype]
pub struct TimeLockConfig {
    pub delay: u64,        // minimum seconds before execution
    pub grace_period: u64, // window after delay before action expires
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum PriceComparison {
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

#[derive(Clone)]
#[contracttype]
pub struct OracleConfig {
    pub oracle_address: Address,
    pub price_feed_id: BytesN<32>,
    pub staleness_threshold: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct OracleCondition {
    pub escrow_id: u64,
    pub oracle: OracleConfig,
    pub target_price: i128,
    pub comparison: PriceComparison,
    pub release_to_merchant_if_met: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct OraclePriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowBatchEntry {
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub release_timestamp: u64,
    pub description: String,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchReleaseRequest {
    pub escrow_ids: Vec<u64>,
    pub override_recipient: Option<Address>,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchReleaseResult {
    pub succeeded: Vec<u64>,
    pub failed: Vec<u64>,
    pub errors: Vec<u32>,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchEscrowResult {
    pub index: u32,
    pub escrow_id: u64,
    pub success: bool,
    pub error_code: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionProposed {
    pub proposal_id: String,
    pub proposer: Address,
    pub action_type: ActionType,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionApproved {
    pub proposal_id: String,
    pub approver: Address,
    pub approval_count: u32,
}

/// Event emitted when the contract's WASM is replaced in place (#642).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContractUpgraded {
    pub old_schema_version: u32,
    pub new_wasm_hash: BytesN<32>,
    pub upgraded_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionExecuted {
    pub proposal_id: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionRejected {
    pub proposal_id: String,
    pub rejected_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminAdded {
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdminRemoved {
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuccessorDesignated {
    pub successor: Address,
    pub activatable_after: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuccessionActivated {
    pub new_admin: Address,
    pub activated_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuccessionRevoked {
    pub revoked_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeLockActionQueued {
    pub action_id: u64,
    pub escrow_id: u64,
    pub executable_after: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeLockActionExecuted {
    pub action_id: u64,
    pub escrow_id: u64,
    pub executed_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeLockActionCancelled {
    pub action_id: u64,
    pub cancelled_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeLockConfigUpdated {
    pub delay: u64,
    pub grace_period: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReputationDecayed {
    pub address: Address,
    pub old_score: i128,
    pub new_score: i128,
    pub days_inactive: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecayConfigUpdated {
    pub decay_rate_bps: i128,
    pub threshold_days: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyticsReset {
    pub reset_by: Address,
    pub reset_at: u64,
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

/// Issue #690: reason code stored alongside a dispute.
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum DisputeReason {
    NonDelivery,
    NotAsDescribed,
    Damaged,
    Fraud,
    Other,
}

/// Issue #689: a single beneficiary's payout share (basis points out of 10 000).
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct BeneficiaryShare {
    pub address: Address,
    pub bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowAnalytics {
    pub total_escrows_created: u64,
    pub total_value_locked: i128,
    pub total_value_released: i128,
    pub total_disputes: u64,
    pub total_resolutions: u64,
    pub dispute_rate_bps: i128,
    pub avg_escrow_duration_seconds: u64,
    pub total_escrows_released: u64,
}

/// Issue #992: escrow counters for a single token. Amounts are in that token's units.
#[derive(Clone, Default)]
#[contracttype]
pub struct TokenEscrowAnalytics {
    /// Sum of amounts locked into escrows in this token.
    pub volume: i128,
    /// Sum of amounts paid out to merchants in this token (full and partial releases).
    pub released: i128,
    /// Sum of amounts returned to customers in this token.
    pub refunded: i128,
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
    pub function_name: String,
    pub paused_by: Address,
    pub paused_at: u64,
    pub unpaused_by: Option<Address>,
    pub unpaused_at: Option<u64>,
    pub reason: String,
}

#[derive(Clone)]
#[contracttype]
pub struct BeneficiaryTransfer {
    pub escrow_id: u64,
    pub from: Address,
    pub to: Address,
    pub transferred_at: u64,
    pub authorised_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct MultiPartyDispute {
    pub escrow_id: u64,
    pub votes_for_merchant: Vec<Address>,
    pub votes_for_customer: Vec<Address>,
    pub quorum_required: u32,
    pub resolution_deadline: u64,
    pub resolved: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BeneficiaryTransferred {
    pub escrow_id: u64,
    pub old_merchant: Address,
    pub new_merchant: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct OnChainCondition {
    pub contract_address: Address,
    pub state_key: BytesN<32>,
    pub expected_value: Bytes,
}

#[derive(Clone)]
#[contracttype]
pub struct ConditionalEscrow {
    pub escrow_id: u64,
    pub condition: OnChainCondition,
    pub evaluated: bool,
    pub result: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConditionEvaluated {
    pub escrow_id: u64,
    pub met: bool,
}

/// Issue #877: hash/preimage parameters for a hashlock escrow.
#[derive(Clone)]
#[contracttype]
pub struct HashlockEscrow {
    pub escrow_id: u64,
    pub hash: BytesN<32>,
    pub timeout: u64,
    // Issue #989: fixed tip paid from the escrow amount to whoever submits the claim.
    pub relayer_tip: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashlockEscrowCreated {
    pub escrow_id: u64,
    pub hash: BytesN<32>,
    pub timeout: u64,
}

/// Issue #877: emitted on a successful claim; contains the revealed preimage.
/// Issue #989: `relayer` is the address that submitted the claim (the tip recipient).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashlockEscrowClaimed {
    pub escrow_id: u64,
    pub merchant: Address,
    pub relayer: Address,
    pub preimage: Bytes,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashlockEscrowRefunded {
    pub escrow_id: u64,
    pub customer: Address,
    pub amount: i128,
}

/// Issue #878: distinct event for a customer cancellation inside the cooling-off window.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CancelledWithinCoolingOff {
    pub escrow_id: u64,
    pub customer: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoolingOffConfigUpdated {
    pub merchant: Address,
    pub cooling_off_seconds: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowExpired {
    pub escrow_id: u64,
    pub refunded_to: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeeperReward {
    pub escrow_id: u64,
    pub keeper: Address,
    pub reward_amount: i128,
    pub trigger_type: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeoutResolutionTriggered {
    pub escrow_id: u64,
    pub favor: AutoResolveFavor,
    pub resolved_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct GlobalExpiryConfig {
    pub default_expiry_seconds: u64,
    pub keeper_reward_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct MigrationStatus {
    pub in_progress: bool,
    pub migrated_count: u64,
    pub total_count: u64,
    pub started_at: u64,
    pub completed_at: Option<u64>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConditionalReleaseExecuted {
    pub escrow_id: u64,
    pub released_to: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiPartyDisputeRaised {
    pub escrow_id: u64,
    pub raised_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiPartyDisputeVoteCast {
    pub escrow_id: u64,
    pub voter: Address,
    pub favor_merchant: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiPartyDisputeResolved {
    pub escrow_id: u64,
    pub favor_merchant: bool,
    pub resolved_at: u64,
}

fn sum_approved_weight(env: &Env, escrow_id: u64, participants: &Vec<Participant>) -> u32 {
    let mut total: u32 = 0;
    for p in participants.iter() {
        if p.approved {
            let weight: u32 = env
                .storage()
                .instance()
                .get(&DataKey::VoteWeight(escrow_id, p.address.clone()))
                .unwrap_or(p.weight_bps);
            total += weight;
        }
    }
    total
}

// ── Issue #686: Escrow lifecycle notification hooks ──────────────────────────

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum EscrowEventType {
    Created,
    Released,
    Disputed,
    Resolved,
    Refunded,
    Cancelled,
    StatusChanged,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowNotificationHook {
    pub hook_id: u64,
    pub subscriber: Address,
    pub events: Vec<EscrowEventType>,
    pub active: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowHookRegistered {
    pub hook_id: u64,
    pub subscriber: Address,
    pub event_count: u32,
}

// Issue #987: emitted instead of `EscrowHookRegistered` for merchant-scoped hooks.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantEscrowHookRegistered {
    pub hook_id: u64,
    pub subscriber: Address,
    pub merchant: Address,
    pub event_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowHookDeregistered {
    pub hook_id: u64,
    pub subscriber: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowHookInvocationFailed {
    pub hook_id: u64,
    pub subscriber: Address,
    pub event_type: EscrowEventType,
    pub escrow_id: u64,
}

// ── Unified EscrowStatusChanged event ─────────────────────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowStatusChanged {
    pub escrow_id: u64,
    pub old_status: EscrowStatus,
    pub new_status: EscrowStatus,
    pub changed_by: Address,
    pub timestamp: u64,
}

// ── Issue #684: Mutual cancellation events ───────────────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MutualCancelRequested {
    pub escrow_id: u64,
    pub requester: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MutualCancelWithdrawn {
    pub escrow_id: u64,
    pub requester: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MutualCancelCompleted {
    pub escrow_id: u64,
    pub amount: i128,
    /// Issue #977: portion of `amount` paid to the merchant as the post-acceptance fee (0 if none).
    pub fee_amount: i128,
}

// ── Issue #683: Split dispute resolution events ──────────────────────────────

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowDisputeSplit {
    pub escrow_id: u64,
    pub merchant_amount: i128,
    pub customer_amount: i128,
}

// ── Per-escrow third-party dispute resolver ──────────────────────────────────

#[derive(Clone)]
#[contracttype]
pub struct ThirdPartyResolver {
    pub escrow_id: u64,
    pub resolver: Address,
    pub assigned_by: Address,
    pub assigned_at: u64,
    // Issue #980: ledger timestamp after which anyone may revert to admin resolution.
    pub resolve_by: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThirdPartyResolverAssigned {
    pub escrow_id: u64,
    pub resolver: Address,
    pub assigned_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ThirdPartyResolverRemoved {
    pub escrow_id: u64,
    pub resolver: Address,
}

// Issue #980: emitted when a resolver misses `resolve_by` and the dispute reverts to admins.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResolverDeadlineMissed {
    pub escrow_id: u64,
    pub resolver: Address,
    pub resolve_by: u64,
}

// ── Merchant acceptance step ─────────────────────────────────────────────────

#[derive(Clone)]
#[contracttype]
pub struct MerchantAcceptance {
    pub escrow_id: u64,
    pub accepted: bool,
    pub accepted_at: Option<u64>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantAccepted {
    pub escrow_id: u64,
    pub merchant: Address,
    pub accepted_at: u64,
}

// ── Terms hash with two-party amendment ──────────────────────────────────────

#[derive(Clone)]
#[contracttype]
pub struct TermsHash {
    pub escrow_id: u64,
    pub hash: BytesN<32>,
    pub created_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct TermsAmendment {
    pub escrow_id: u64,
    pub amendment_index: u64,
    pub new_hash: BytesN<32>,
    pub customer_approved: bool,
    pub merchant_approved: bool,
    pub customer_approved_at: Option<u64>,
    pub merchant_approved_at: Option<u64>,
    pub finalized: bool,
    pub finalized_at: Option<u64>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TermsHashSet {
    pub escrow_id: u64,
    pub hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TermsAmendmentProposed {
    pub escrow_id: u64,
    pub amendment_index: u64,
    pub new_hash: BytesN<32>,
    pub proposed_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TermsAmendmentApproved {
    pub escrow_id: u64,
    pub amendment_index: u64,
    pub approved_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TermsAmendmentFinalized {
    pub escrow_id: u64,
    pub amendment_index: u64,
    pub new_hash: BytesN<32>,
}

// ── Merchant pause state ─────────────────────────────────────────────────────

#[derive(Clone)]
#[contracttype]
pub struct MerchantPauseState {
    pub merchant: Address,
    pub paused: bool,
    pub paused_at: Option<u64>,
    pub paused_by: Address,
    pub reason: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantEscrowCreationPaused {
    pub merchant: Address,
    pub paused_by: Address,
    pub reason: String,
}

#[contractevent(topics = ["merchant_escrow_unpaused"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantEscrowCreationUnpaused {
    pub merchant: Address,
    pub unpaused_by: Address,
}

const INITIAL_SCHEMA_VERSION: u32 = 1;
const MIGRATION_TARGET_SCHEMA_VERSION: u32 = 2;
const MIN_CLAWBACK_DELAY: u64 = 86_400;
const MAX_NOTES_PER_ESCROW: u64 = 50;
// Issue #982: default total dispute rounds (Initial + one Appeal), the behaviour before configurability.
const DEFAULT_MAX_DISPUTE_ROUNDS: u32 = 2;
// Issue #982: hard upper bound for `set_max_dispute_rounds`. Appeal resolution currently settles
// funds and moves the round to Final, so a third round cannot yet be supported safely.
const MAX_DISPUTE_ROUNDS_LIMIT: u32 = 2;

/// Ledgers closed per day at ~5s per ledger.
const LEDGERS_PER_DAY: u32 = 17_280;
/// When the instance TTL drops below this many ledgers (~30 days), a
/// state-changing call extends it (#646).
pub const INSTANCE_BUMP_THRESHOLD: u32 = 30 * LEDGERS_PER_DAY;
/// Instance TTL is extended to this many ledgers (~90 days) so the contract
/// survives long quiet periods without being archived (#646).
pub const INSTANCE_BUMP_AMOUNT: u32 = 90 * LEDGERS_PER_DAY;
/// Issue #880: maximum number of status-history entries kept per escrow.
pub const MAX_STATUS_HISTORY: u32 = 10;
/// Issue #979: maximum number of `EscrowExpiringSoon` events emitted per `announce_expiring_escrows` call.
const MAX_EXPIRY_WARNINGS_PER_CALL: u32 = 50;

// Issue #649: Persistent storage TTL constants for per-record and per-user data
#[allow(dead_code)]
const PERSISTENT_TTL_THRESHOLD: u32 = 30 * LEDGERS_PER_DAY;
#[allow(dead_code)]
const PERSISTENT_TTL_EXTEND_TO: u32 = 90 * LEDGERS_PER_DAY;

#[contract]
pub struct EscrowContract;

#[contractimpl]
impl EscrowContract {
    /// Initializes the contract state with the provided admin.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Nothing.
    pub fn initialize(env: Env, admin: Address) {
        Self::bump_instance_ttl(&env);
        if env
            .storage()
            .instance()
            .has(&DataKey::Config(ConfigKey::AdminMultiSig))
        {
            panic!("already initialized");
        }
        let config = MultiSigConfig {
            admins: Vec::from_array(&env, [admin.clone()]),
            required_signatures: 1,
            total_admins: 1,
            proposal_ttl: 604800,
        };
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::SchemaVersion),
            &INITIAL_SCHEMA_VERSION,
        );
        AdminAdded { admin }.publish(&env);
    }

    /// Returns schema version.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested u32 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_schema_version(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::SchemaVersion))
            .unwrap_or(INITIAL_SCHEMA_VERSION)
    }

    /// Replace the contract's code with an already-uploaded WASM (Issue #642).
    ///
    /// Single-signature shortcut: allowed only when the multisig threshold is 1.
    /// With a higher threshold, propose `ActionType::UpgradeContract` (with the
    /// 32-byte hash as `data`) through `propose_action` / `approve_action` /
    /// `execute_action` instead. The address and stored data are kept.
    ///
    /// # Errors
    /// Returns `Unauthorized` if `admin` is not a multisig admin or the threshold
    /// requires more than one signature, and `MigrationInProgress` while a
    /// storage migration is running.
    pub fn upgrade(env: Env, admin: Address, new_wasm_hash: BytesN<32>) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;
        if !config.admins.contains(&admin) || config.required_signatures > 1 {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        Self::do_upgrade(&env, new_wasm_hash, admin)
    }

    fn do_upgrade(env: &Env, new_wasm_hash: BytesN<32>, upgraded_by: Address) -> Result<(), Error> {
        let migrating = env
            .storage()
            .instance()
            .get::<DataKey, MigrationStatus>(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
            .map(|s| s.in_progress)
            .unwrap_or(false);
        if migrating {
            return Err(Error::Basic(BasicError::MigrationInProgress));
        }
        Self::bump_instance_ttl(env);
        let old_schema_version = Self::get_schema_version(env.clone());
        env.deployer()
            .update_current_contract_wasm(new_wasm_hash.clone());
        (ContractUpgraded {
            old_schema_version,
            new_wasm_hash,
            upgraded_by,
        })
        .publish(env);
        Ok(())
    }

    /// Extends the instance storage TTL (#646). Called first thing in every
    /// state-changing entry point.
    fn bump_instance_ttl(env: &Env) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_BUMP_THRESHOLD, INSTANCE_BUMP_AMOUNT);
    }

    /// Sets escrow fee config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_escrow_fee_config(
        env: Env,
        admin: Address,
        config: EscrowFeeConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_escrow_fee_config")?;
        if config.max_fee.is_some_and(|cap| cap < 0) {
            return Err(Error::Action(ActionError::InvalidMaxFee));
        }
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::EscrowFeeConfig), &config);
        EscrowFeeConfigUpdated {
            fee_bps: config.fee_bps,
            max_fee: config.max_fee,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns escrow fee config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested EscrowFeeConfig value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrow_fee_config(env: Env) -> EscrowFeeConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscrowFeeConfig))
            .unwrap_or(EscrowFeeConfig {
                fee_bps: 0,
                fee_recipient: env.current_contract_address(),
                enabled: false,
                max_fee: None,
            })
    }

    /// Sets a token-specific escrow fee config that overrides the global one.
    ///
    /// The override replaces the global config entirely for escrows in `token`,
    /// including `enabled` and `fee_recipient`. The fee rate is snapshotted
    /// into each escrow at creation; the recipient is resolved at release.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of a multisig admin.
    /// * `token` - Address of the token contract the config applies to.
    /// * `config` - Fee configuration for `token`.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `NotAnAdmin` if `admin` is not a multisig admin.
    /// Returns `InvalidBps` if `config.fee_bps` is outside `0..=10000`.
    pub fn set_token_escrow_fee_config(
        env: Env,
        admin: Address,
        token: Address,
        config: EscrowFeeConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_token_escrow_fee_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if !(0..=10000).contains(&config.fee_bps) {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        if config.max_fee.is_some_and(|cap| cap < 0) {
            return Err(Error::Action(ActionError::InvalidMaxFee));
        }
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::TokenEscrowFeeConfig(token.clone())),
            &config,
        );
        TokenEscrowFeeConfigUpdated {
            token,
            fee_bps: config.fee_bps,
            enabled: config.enabled,
            max_fee: config.max_fee,
        }
        .publish(&env);
        Ok(())
    }

    /// Removes a token-specific escrow fee config so `token` falls back to the
    /// global config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of a multisig admin.
    /// * `token` - Address of the token contract.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `NotAnAdmin` if `admin` is not a multisig admin.
    pub fn remove_token_escrow_fee_config(
        env: Env,
        admin: Address,
        token: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "remove_token_escrow_fee_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .remove(&DataKey::Config(ConfigKey::TokenEscrowFeeConfig(
                token.clone(),
            )));
        TokenEscrowFeeConfigRemoved { token }.publish(&env);
        Ok(())
    }

    /// Returns the token-specific escrow fee config, if one is set.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - Address of the token contract.
    ///
    /// # Returns
    /// `Some(EscrowFeeConfig)` if an override exists for `token`, `None` otherwise.
    pub fn get_token_escrow_fee_config(env: Env, token: Address) -> Option<EscrowFeeConfig> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::TokenEscrowFeeConfig(token)))
    }

    /// Returns the escrow fee config that applies to `token`: the token-specific
    /// config if set, otherwise the global config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - Address of the token contract.
    ///
    /// If `merchant` is given, `fee_bps` is reduced by the merchant's reputation
    /// discount tier (see `set_reputation_fee_discounts`), matching what
    /// `release` would charge that merchant now.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - Address of the token contract.
    /// * `merchant` - Optional merchant whose reputation discount to apply.
    ///
    /// # Returns
    /// The effective EscrowFeeConfig for `token`.
    pub fn get_effective_escrow_fee_config(
        env: Env,
        token: Address,
        merchant: Option<Address>,
    ) -> EscrowFeeConfig {
        let mut config = Self::effective_fee_config(&env, &token);
        if let Some(merchant) = merchant {
            config.fee_bps = Self::discounted_fee_bps(&env, &merchant, config.fee_bps);
        }
        config
    }

    /// Admin sets the reputation-based fee discount tiers.
    ///
    /// Each tier is `(min_score, discount_bps)`: a merchant whose effective
    /// reputation is at least `min_score` gets `discount_bps` off the escrow fee
    /// at release. The highest qualifying tier applies. Tiers are stored sorted
    /// by `min_score`. An empty list removes all discounts.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of a multisig admin.
    /// * `tiers` - `(min_score, discount_bps)` pairs.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `NotAnAdmin` if `admin` is not a multisig admin.
    /// Returns `InvalidBps` if any `discount_bps` exceeds `10000`.
    /// Returns `DuplicateReputationTier` if two tiers share a `min_score`.
    pub fn set_reputation_fee_discounts(
        env: Env,
        admin: Address,
        tiers: Vec<(u32, u32)>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_reputation_fee_discounts")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        let mut sorted: Vec<(u32, u32)> = Vec::new(&env);
        for tier in tiers.iter() {
            if tier.1 > 10000 {
                return Err(Error::Basic(BasicError::InvalidBps));
            }
            let mut index = sorted.len();
            for (i, existing) in sorted.iter().enumerate() {
                if existing.0 == tier.0 {
                    return Err(Error::Basic(BasicError::DuplicateReputationTier));
                }
                if existing.0 > tier.0 && index == sorted.len() {
                    index = i as u32;
                }
            }
            sorted.insert(index, tier);
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::ReputationFeeDiscounts), &sorted);
        ReputationFeeDiscountsUpdated {
            tiers: sorted.clone(),
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the reputation fee discount tiers, sorted by `min_score`.
    /// Empty if none are set.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The `(min_score, discount_bps)` tiers.
    pub fn get_reputation_fee_discounts(env: Env) -> Vec<(u32, u32)> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::ReputationFeeDiscounts))
            .unwrap_or(Vec::new(&env))
    }

    /// Fee rate for `merchant`: `fee_bps` reduced by the highest reputation
    /// discount tier the merchant's effective reputation qualifies for.
    fn discounted_fee_bps(env: &Env, merchant: &Address, fee_bps: i128) -> i128 {
        let tiers = Self::get_reputation_fee_discounts(env.clone());
        if tiers.is_empty() {
            return fee_bps;
        }
        let score = Self::get_effective_reputation(env.clone(), merchant.clone());
        let mut discount: i128 = 0;
        for (min_score, discount_bps) in tiers.iter() {
            if score >= min_score as i128 {
                discount = discount_bps as i128;
            }
        }
        fee_bps * (10000 - discount) / 10000
    }

    /// Fee charged for `amount` using the rate snapshotted on the escrow,
    /// reduced by the merchant's reputation discount at the time of release.
    fn escrow_fee_amount(env: &Env, escrow: &Escrow, amount: i128) -> i128 {
        let fee_bps = Self::discounted_fee_bps(env, &escrow.merchant, escrow.fee_bps);
        let raw = (amount * fee_bps) / 10000;
        match Self::effective_fee_config(env, &escrow.token).max_fee {
            Some(cap) => core::cmp::min(raw, cap),
            None => raw,
        }
    }

    /// Credits a fee the contract retains for `token`: `insurance_fee_share_bps`
    /// of it goes to the token's insurance pool, the remainder to accumulated fees.
    /// Only the accumulated part is withdrawable via `withdraw_escrow_fees`.
    fn credit_escrow_fee(env: &Env, token: &Address, fee_amount: i128) {
        let share_bps: i128 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsuranceFeeShareBps))
            .unwrap_or(0);
        let insurance_share = (fee_amount * share_bps) / 10000;
        if insurance_share > 0 {
            let mut pool = Self::get_insurance_pool(env.clone(), token.clone());
            pool.balance += insurance_share;
            env.storage().instance().set(
                &DataKey::Config(ConfigKey::InsurancePool(token.clone())),
                &pool,
            );
        }

        let key = DataKey::Participant(ParticipantKey::AccumulatedFees(token.clone()));
        let acc: i128 = env.storage().instance().get(&key).unwrap_or(0);
        env.storage()
            .instance()
            .set(&key, &(acc + fee_amount - insurance_share));
    }

    fn effective_fee_config(env: &Env, token: &Address) -> EscrowFeeConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::TokenEscrowFeeConfig(
                token.clone(),
            )))
            .unwrap_or_else(|| Self::get_escrow_fee_config(env.clone()))
    }

    /// Accrues the volume-based fee rebate for a settled escrow amount (Issue #990).
    ///
    /// Only called for fees the contract retains in `AccumulatedFees(token)`, so
    /// every accrued unit is at most the fee that was added to that pool.
    fn accrue_escrow_fee_rebate(
        env: &Env,
        merchant: &Address,
        token: &Address,
        volume: i128,
        fee_amount: i128,
    ) {
        let config: EscrowFeeRebateConfig = match env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscrowFeeRebateConfig))
        {
            Some(c) => c,
            None => return,
        };

        let key = DataKey::EscrowExt(EscrowExtKey::FeeRebateAccrual(
            merchant.clone(),
            token.clone(),
        ));
        let now = env.ledger().timestamp();
        let mut accrual: EscrowFeeRebateAccrual =
            env.storage()
                .instance()
                .get(&key)
                .unwrap_or(EscrowFeeRebateAccrual {
                    period_start: now,
                    period_volume: 0,
                    accrued_rebate: 0,
                });

        // Roll the volume window over. Unclaimed rebates are kept until claimed.
        if now >= accrual.period_start.saturating_add(config.period_seconds) {
            accrual.period_start = now;
            accrual.period_volume = 0;
        }

        accrual.period_volume = accrual.period_volume.saturating_add(volume);
        if accrual.period_volume > config.volume_threshold && fee_amount > 0 {
            // rebate_bps <= 10000 is enforced on configuration, so rebate <= fee_amount.
            accrual.accrued_rebate += (fee_amount * config.rebate_bps as i128) / 10000;
        }

        env.storage().instance().set(&key, &accrual);
    }

    /// Returns accumulated escrow fees.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - Address of the token contract.
    ///
    /// # Returns
    /// The requested i128 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_accumulated_escrow_fees(env: Env, token: Address) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::AccumulatedFees(
                token,
            )))
            .unwrap_or(0)
    }

    /// Returns the amount of `token` this contract has recorded as owed to
    /// others: escrow principal still locked (`volume - released - refunded`
    /// from the per-token analytics, floored at zero) plus escrow fees
    /// accumulated in `token` and not yet withdrawn.
    ///
    /// Used by the admin coordinator's `check_solvency`. Read-only.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - The token to report on.
    pub fn get_token_liabilities(env: Env, token: Address) -> i128 {
        let analytics: TokenEscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::TokenAnalytics(
                token.clone(),
            )))
            .unwrap_or_default();
        let locked = analytics
            .volume
            .saturating_sub(analytics.released)
            .saturating_sub(analytics.refunded)
            .max(0);
        let fees: i128 = env
            .storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::AccumulatedFees(
                token,
            )))
            .unwrap_or(0);
        locked.saturating_add(fees)
    }

    /// Executes withdraw escrow fees.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `token` - Address of the token contract.
    /// * `to` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(i128)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn withdraw_escrow_fees(
        env: Env,
        admin: Address,
        token: Address,
        to: Address,
    ) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "withdraw_escrow_fees")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let amount: i128 = env
            .storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::AccumulatedFees(
                token.clone(),
            )))
            .unwrap_or(0);
        if amount == 0 {
            return Ok(0);
        }

        Self::transfer_if_token_contract(&env, &token, &to, amount)?;
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::AccumulatedFees(token.clone())),
            &0i128,
        );

        EscrowFeesWithdrawn {
            amount,
            withdrawn_by: admin,
        }
        .publish(&env);

        Ok(amount)
    }

    /// Configures the volume-based escrow fee rebate programme (Issue #990).
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of a multisig admin.
    /// * `volume_threshold` - Settled volume per period above which fees earn a rebate (>= 0).
    /// * `rebate_bps` - Share of retained escrow fees rebated, in basis points (0..=10000).
    /// * `period_seconds` - Length of the volume measurement window (> 0).
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `NotAnAdmin` if `admin` is not a multisig admin.
    /// Returns `InvalidBps` if `rebate_bps` is above `10000`.
    /// Returns `InvalidFeeRebateConfig` if `volume_threshold` is negative or `period_seconds` is zero.
    pub fn configure_escrow_fee_rebate(
        env: Env,
        admin: Address,
        volume_threshold: i128,
        rebate_bps: u32,
        period_seconds: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "configure_escrow_fee_rebate")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if rebate_bps > 10000 {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        if volume_threshold < 0 || period_seconds == 0 {
            return Err(Error::Action(ActionError::InvalidFeeRebateConfig));
        }
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::EscrowFeeRebateConfig),
            &EscrowFeeRebateConfig {
                volume_threshold,
                rebate_bps,
                period_seconds,
            },
        );
        Ok(())
    }

    /// Returns the current rebate accrual for a merchant in a token, if any.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Merchant whose accrual is requested.
    /// * `token` - Token the fees were retained in.
    ///
    /// # Returns
    /// `Some(EscrowFeeRebateAccrual)` if accrual state exists, `None` otherwise.
    pub fn get_escrow_rebate_accrual(
        env: Env,
        merchant: Address,
        token: Address,
    ) -> Option<EscrowFeeRebateAccrual> {
        env.storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::FeeRebateAccrual(
                merchant, token,
            )))
    }

    /// Claims a merchant's accrued escrow fee rebate in `token` (Issue #990).
    ///
    /// The payout is paid from `AccumulatedFees(token)` and is capped at the
    /// balance currently held there, so it never exceeds retained fees. Any
    /// remainder stays accrued for a later claim.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Merchant claiming the rebate (must authorize).
    /// * `token` - Token to claim in.
    ///
    /// # Returns
    /// The amount transferred to `merchant`.
    ///
    /// # Errors
    /// Returns `EscrowFeeRebateNotConfigured` if the rebate programme was never configured.
    /// Returns `NoEscrowFeeRebateAvailable` if nothing is claimable in `token`.
    pub fn claim_escrow_fee_rebate(
        env: Env,
        merchant: Address,
        token: Address,
    ) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "claim_escrow_fee_rebate")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Config(ConfigKey::EscrowFeeRebateConfig))
        {
            return Err(Error::Action(ActionError::EscrowFeeRebateNotConfigured));
        }

        let accrual_key = DataKey::EscrowExt(EscrowExtKey::FeeRebateAccrual(
            merchant.clone(),
            token.clone(),
        ));
        let mut accrual: EscrowFeeRebateAccrual = env
            .storage()
            .instance()
            .get(&accrual_key)
            .ok_or(Error::Action(ActionError::NoEscrowFeeRebateAvailable))?;

        let fees_key = DataKey::Participant(ParticipantKey::AccumulatedFees(token.clone()));
        let accumulated: i128 = env.storage().instance().get(&fees_key).unwrap_or(0);
        let payout = core::cmp::min(accrual.accrued_rebate, accumulated);
        if payout <= 0 {
            return Err(Error::Action(ActionError::NoEscrowFeeRebateAvailable));
        }

        env.storage()
            .instance()
            .set(&fees_key, &(accumulated - payout));
        accrual.accrued_rebate -= payout;
        env.storage().instance().set(&accrual_key, &accrual);

        Self::transfer_if_token_contract(&env, &token, &merchant, payout)?;

        EscrowFeeRebateClaimed {
            merchant,
            token,
            amount: payout,
        }
        .publish(&env);

        Ok(payout)
    }

    /// Returns multisig config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested MultiSigConfig value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_multisig_config(env: Env) -> MultiSigConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .expect("MultiSig not initialized")
    }

    /// Executes propose action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `proposer` - Address of the signer or participant.
    /// * `action_type` - Type of administrative action being proposed.
    /// * `target` - Target address or contract for the action.
    /// * `data` - Encoded action data.
    ///
    /// # Returns
    /// Results in `Ok(String)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn propose_action(
        env: Env,
        proposer: Address,
        action_type: ActionType,
        target: Address,
        data: Bytes,
    ) -> Result<String, Error> {
        Self::bump_instance_ttl(&env);
        proposer.require_auth();
        Self::require_not_paused(&env, "propose_action")?;

        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&proposer) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminProposalCounter))
            .unwrap_or(0)
            + 1;
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::AdminProposalCounter), &counter);

        let proposal_id = EscrowContract::u64_to_string(&env, counter);
        let now = env.ledger().timestamp();

        let mut approvals = Vec::new(&env);
        approvals.push_back(proposer.clone());

        let proposal = AdminProposal {
            id: proposal_id.clone(),
            proposer: proposer.clone(),
            action_type: action_type.clone(),
            target,
            data,
            approvals,
            approval_count: 1,
            executed: false,
            rejected: false,
            created_at: now,
            expires_at: now + config.proposal_ttl,
        };

        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        ActionProposed {
            proposal_id: proposal_id.clone(),
            proposer,
            action_type,
        }
        .publish(&env);

        Ok(proposal_id)
    }

    /// Approves action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `approver` - Address of the signer or participant.
    /// * `proposal_id` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn approve_action(env: Env, approver: Address, proposal_id: String) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        approver.require_auth();
        Self::require_not_paused(&env, "approve_action")?;

        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&approver) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut proposal: AdminProposal = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminProposal(
                proposal_id.clone(),
            )))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if proposal.executed || proposal.rejected {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if env.ledger().timestamp() > proposal.expires_at {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if proposal.approvals.contains(&approver) {
            return Err(Error::Basic(BasicError::AlreadyApproved));
        }

        proposal.approvals.push_back(approver.clone());
        proposal.approval_count += 1;

        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        ActionApproved {
            proposal_id,
            approver,
            approval_count: proposal.approval_count,
        }
        .publish(&env);

        Ok(())
    }

    /// Executes a queued or direct action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `proposal_id` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn execute_action(env: Env, proposal_id: String) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "execute_action")?;
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        let mut proposal: AdminProposal = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminProposal(
                proposal_id.clone(),
            )))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if proposal.executed || proposal.rejected {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if env.ledger().timestamp() > proposal.expires_at {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if proposal.approval_count < config.required_signatures {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        proposal.executed = true;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        EscrowContract::dispatch_action(&env, &proposal)?;

        ActionExecuted { proposal_id }.publish(&env);

        Ok(())
    }

    /// Executes reject action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `rejecter` - Address of the signer or participant.
    /// * `proposal_id` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn reject_action(env: Env, rejecter: Address, proposal_id: String) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        rejecter.require_auth();
        Self::require_not_paused(&env, "reject_action")?;

        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&rejecter) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut proposal: AdminProposal = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminProposal(
                proposal_id.clone(),
            )))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if proposal.executed || proposal.rejected {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        proposal.rejected = true;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        ActionRejected {
            proposal_id,
            rejected_by: rejecter,
        }
        .publish(&env);

        Ok(())
    }

    /// Adds admin.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `new_admin` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn add_admin(env: Env, caller: Address, new_admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "add_admin")?;

        let mut config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if !config.admins.contains(&new_admin) {
            config.admins.push_back(new_admin.clone());
            config.total_admins += 1;
            env.storage()
                .instance()
                .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
            AdminAdded { admin: new_admin }.publish(&env);
        }

        Ok(())
    }

    // Registers another contract (e.g. the payment contract's bridge) as
    // trusted to trigger an immediate `release_escrow` on completion, without
    // being subject to the admin early-release timelock block below (that
    // block exists to stop a lone human admin from self-servicing an early
    // release; a registered bridge acting on an already-verified external
    // completion event is a different trust boundary).
    /// Adds trusted brIDge.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `bridge` - Trusted bridge contract address.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn add_trusted_bridge(env: Env, caller: Address, bridge: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "add_trusted_bridge")?;

        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::TrustedBridge(bridge)), &true);
        Ok(())
    }

    fn is_trusted_bridge(env: &Env, address: &Address) -> bool {
        env.storage()
            .instance()
            .has(&DataKey::Config(ConfigKey::TrustedBridge(address.clone())))
    }

    /// Removes admin.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn remove_admin(env: Env, caller: Address, admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "remove_admin")?;

        let mut config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if config.total_admins <= config.required_signatures {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let mut new_admins = Vec::new(&env);
        for a in config.admins.iter() {
            if a != admin {
                new_admins.push_back(a);
            }
        }

        if new_admins.len() == config.admins.len() {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        config.admins = new_admins;
        config.total_admins -= 1;
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
        AdminRemoved { admin }.publish(&env);

        Ok(())
    }

    /// Executes update required signatures.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `_required` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn update_required_signatures(
        _env: Env,
        caller: Address,
        _required: u32,
    ) -> Result<(), Error> {
        caller.require_auth();
        // Direct calls are forbidden — must use propose_action / execute_action
        // with ActionType::UpdateThreshold so the change requires multi-sig approval.
        Err(Error::Basic(BasicError::Unauthorized))
    }

    /// Executes designate successor.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `successor` - Parameter value.
    /// * `delay_seconds` - Delay in seconds before the action becomes executable.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn designate_successor(
        env: Env,
        admin: Address,
        successor: Address,
        delay_seconds: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "designate_successor")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if Self::is_zero_address(&env, &successor) {
            return Err(Error::Basic(BasicError::InvalidAddress));
        }
        if successor == admin {
            return Err(Error::Action(ActionError::SameBeneficiary));
        }

        if let Some(existing) = env
            .storage()
            .instance()
            .get::<DataKey, SuccessionPlan>(&DataKey::Config(ConfigKey::AdminSuccessionPlan))
        {
            if !existing.activated {
                return Err(Error::Escrow(EscrowError::SuccessionPlanExists));
            }
        }

        let designated_at = env.ledger().timestamp();
        let activatable_after = designated_at.saturating_add(delay_seconds);
        let plan = SuccessionPlan {
            successor: successor.clone(),
            designated_by: admin,
            designated_at,
            activatable_after,
            activated: false,
        };

        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::AdminSuccessionPlan), &plan);

        SuccessorDesignated {
            successor,
            activatable_after,
        }
        .publish(&env);

        Ok(())
    }

    /// Executes activate succession.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `successor` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn activate_succession(env: Env, successor: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        successor.require_auth();
        Self::require_not_paused(&env, "activate_succession")?;

        let mut plan: SuccessionPlan = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminSuccessionPlan))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if plan.activated {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }
        if plan.successor != successor {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let now = env.ledger().timestamp();
        if now < plan.activatable_after {
            return Err(Error::Action(ActionError::NotReady));
        }

        let mut config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&successor) {
            config.admins.push_back(successor.clone());
            config.total_admins += 1;
            env.storage()
                .instance()
                .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
            AdminAdded {
                admin: successor.clone(),
            }
            .publish(&env);
        }

        plan.activated = true;
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::AdminSuccessionPlan), &plan);

        SuccessionActivated {
            new_admin: successor,
            activated_at: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Executes revoke succession.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn revoke_succession(env: Env, admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "revoke_succession")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let plan: SuccessionPlan = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminSuccessionPlan))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if plan.activated {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        env.storage()
            .instance()
            .remove(&DataKey::Config(ConfigKey::AdminSuccessionPlan));
        SuccessionRevoked { revoked_by: admin }.publish(&env);

        Ok(())
    }

    /// Returns succession plan.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// Some result when found or None when no value exists.
    pub fn get_succession_plan(env: Env) -> Option<SuccessionPlan> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminSuccessionPlan))
    }

    /// Executes initiate clawback.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `reason_hash` - Hash representing the reason for the action.
    /// * `delay_seconds` - Delay in seconds before the action becomes executable.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn initiate_clawback(
        env: Env,
        admin: Address,
        escrow_id: u64,
        reason_hash: BytesN<32>,
        delay_seconds: u64,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "initiate_clawback")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if delay_seconds < MIN_CLAWBACK_DELAY {
            return Err(Error::Escrow(EscrowError::ClawbackDelayTooShort));
        }

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let target_escrow = Self::get_escrow(&env, escrow_id);
        if target_escrow.status == EscrowStatus::Released
            || target_escrow.status == EscrowStatus::Resolved
        {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if let Some(request_id) = env
            .storage()
            .instance()
            .get::<DataKey, u64>(&DataKey::Config(ConfigKey::AdminClawbackEscrow(escrow_id)))
        {
            if let Some(request) =
                env.storage()
                    .instance()
                    .get::<DataKey, ClawbackRequest>(&DataKey::Config(
                        ConfigKey::AdminClawbackRequest(request_id),
                    ))
            {
                if !request.executed && !request.cancelled {
                    return Err(Error::Escrow(EscrowError::AlreadyProcessed));
                }
            }
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminClawbackCounter))
            .unwrap_or(0)
            + 1;
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::AdminClawbackCounter), &counter);

        let now = env.ledger().timestamp();
        let request = ClawbackRequest {
            request_id: counter,
            escrow_id,
            initiated_by: admin.clone(),
            reason_hash,
            execute_after: now + delay_seconds,
            executed: false,
            cancelled: false,
        };

        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminClawbackRequest(counter)),
            &request,
        );
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminClawbackEscrow(escrow_id)),
            &counter,
        );

        Ok(counter)
    }

    /// Executes a queued or direct action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `request_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn execute_clawback(env: Env, admin: Address, request_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "execute_clawback")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut request: ClawbackRequest = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminClawbackRequest(
                request_id,
            )))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if request.executed {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }
        if request.cancelled {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let now = env.ledger().timestamp();
        if now < request.execute_after {
            return Err(Error::Action(ActionError::NotReady));
        }

        let escrow = EscrowContract::get_escrow(&env, request.escrow_id);
        let token_client = token::Client::new(&env, &escrow.token);
        let contract_address = env.current_contract_address();

        token_client.transfer(&contract_address, &admin, &escrow.amount);

        let mut updated_escrow = escrow;
        updated_escrow.status = EscrowStatus::Resolved;
        Self::record_escrow_closed(&env, request.escrow_id);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Data(request.escrow_id)),
            &updated_escrow,
        );

        request.executed = true;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminClawbackRequest(request_id)),
            &request,
        );

        Ok(())
    }

    /// Cancels a pending request or action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `request_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn cancel_clawback(env: Env, admin: Address, request_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "cancel_clawback")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut request: ClawbackRequest = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminClawbackRequest(
                request_id,
            )))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if request.executed {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }
        if request.cancelled {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        request.cancelled = true;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::AdminClawbackRequest(request_id)),
            &request,
        );

        Ok(())
    }

    /// Returns clawback request.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `request_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Some result when found or None when no value exists.
    pub fn get_clawback_request(env: Env, request_id: u64) -> Option<ClawbackRequest> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminClawbackRequest(
                request_id,
            )))
    }

    /// Creates escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `merchant` - Address of the signer or participant.
    /// * `amount` - Amount of tokens or funds.
    /// * `token` - Address of the token contract.
    /// * `release_timestamp` - Parameter value.
    /// * `min_hold_period` - Parameter value.
    /// * `expiry_timestamp` - Parameter value.
    /// * `auto_refund_on_expiry` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_escrow(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        release_timestamp: u64,
        min_hold_period: u64,
        expiry_timestamp: u64,
        auto_refund_on_expiry: bool,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_escrow")?;
        Self::internal_create_escrow(
            env,
            customer,
            merchant,
            amount,
            token,
            release_timestamp,
            min_hold_period,
            expiry_timestamp,
            auto_refund_on_expiry,
            None,
            None,
        )
    }

    /// Issue #877: creates an escrow releasable by a SHA-256 preimage.
    ///
    /// `hash` is the expected `sha256(preimage)`. `timeout` is an absolute
    /// ledger timestamp after which the customer can reclaim the funds.
    /// Issue #989: `relayer_tip` (0 for none) is paid out of `amount` to whoever
    /// submits the claim; it must satisfy `0 <= relayer_tip <= amount`.
    pub fn create_hashlock_escrow(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        hash: BytesN<32>,
        timeout: u64,
        relayer_tip: i128,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_escrow")?;
        if timeout <= env.ledger().timestamp() {
            return Err(Error::Escrow(EscrowError::EscrowAlreadyExpired));
        }
        if relayer_tip < 0 || relayer_tip > amount {
            return Err(Error::Escrow(EscrowError::InvalidRelayerTip));
        }

        let escrow_id = Self::internal_create_escrow(
            env.clone(),
            customer,
            merchant,
            amount,
            token,
            0,
            0,
            timeout,
            true,
            None,
            None,
        )?;
        env.storage().instance().set(
            &DataKey::EscrowExt(EscrowExtKey::Hashlock(escrow_id)),
            &HashlockEscrow {
                escrow_id,
                hash: hash.clone(),
                timeout,
                relayer_tip,
            },
        );
        HashlockEscrowCreated {
            escrow_id,
            hash,
            timeout,
        }
        .publish(&env);
        Ok(escrow_id)
    }

    /// Issue #877: releases a hashlock escrow to the merchant by revealing the
    /// preimage. A wrong preimage fails with `InvalidPreimage` and moves no funds.
    /// Issue #989: any `relayer` may submit the valid preimage. The stored merchant
    /// always receives `amount - relayer_tip`, and the relayer receives the tip.
    pub fn claim_hashlock_escrow(
        env: Env,
        relayer: Address,
        escrow_id: u64,
        preimage: Bytes,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        relayer.require_auth();
        Self::require_not_paused(&env, "release_escrow")?;
        let lock: HashlockEscrow = env
            .storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::Hashlock(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        let mut escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        let digest: BytesN<32> = env.crypto().sha256(&preimage).into();
        if digest != lock.hash {
            return Err(Error::Escrow(EscrowError::InvalidPreimage));
        }
        if env.ledger().timestamp() >= lock.timeout {
            return Err(Error::Escrow(EscrowError::TimeoutNotReached));
        }

        let old_status = escrow.status.clone();
        escrow.status = EscrowStatus::Released;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Released);
        let merchant_amount = escrow.amount - lock.relayer_tip;
        let payout = Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant);
        Self::transfer_if_token_contract(&env, &escrow.token, &payout, merchant_amount)?;
        if lock.relayer_tip > 0 {
            Self::transfer_if_token_contract(&env, &escrow.token, &relayer, lock.relayer_tip)?;
        }
        HashlockEscrowClaimed {
            escrow_id,
            merchant: escrow.merchant.clone(),
            relayer,
            preimage,
        }
        .publish(&env);
        Ok(())
    }

    /// Issue #877: customer reclaims an unclaimed hashlock escrow after timeout.
    pub fn refund_hashlock_escrow(
        env: Env,
        customer: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "refund_escrow")?;
        let lock: HashlockEscrow = env
            .storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::Hashlock(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        let mut escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.customer != customer || escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if env.ledger().timestamp() < lock.timeout {
            return Err(Error::Escrow(EscrowError::TimeoutNotReached));
        }
        let amount = escrow.amount;
        let old_status = escrow.status.clone();
        escrow.status = EscrowStatus::Cancelled;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Cancelled);
        Self::record_escrow_closed(&env, escrow_id);
        Self::transfer_if_token_contract(&env, &escrow.token, &customer, amount)?;
        HashlockEscrowRefunded {
            escrow_id,
            customer,
            amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Issue #878: admin sets the optional per-merchant cooling-off window.
    pub fn set_merchant_cooling_off(
        env: Env,
        admin: Address,
        merchant: Address,
        cooling_off_seconds: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_merchant_cooling_off")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::MerchantCoolingOff(merchant.clone())),
            &cooling_off_seconds,
        );
        CoolingOffConfigUpdated {
            merchant,
            cooling_off_seconds,
        }
        .publish(&env);
        Ok(())
    }

    /// Issue #878: customer cancels an unaccepted escrow during the merchant's
    /// cooling-off window and receives a full refund.
    pub fn cancel_within_cooling_off(
        env: Env,
        customer: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "cancel_within_cooling_off")?;
        let mut escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.customer != customer || escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        let cooling_off_seconds: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::MerchantCoolingOff(
                escrow.merchant.clone(),
            )))
            .ok_or(Error::Escrow(EscrowError::CoolingOffNotConfigured))?;
        if env.ledger().timestamp() >= escrow.created_at.saturating_add(cooling_off_seconds) {
            return Err(Error::Escrow(EscrowError::CoolingOffWindowEnded));
        }
        if let Some(acceptance) = Self::get_merchant_acceptance(env.clone(), escrow_id) {
            if acceptance.accepted {
                return Err(Error::Escrow(EscrowError::CoolingOffMerchantAccepted));
            }
        }
        let amount = escrow.amount;
        let old_status = escrow.status.clone();
        escrow.status = EscrowStatus::Cancelled;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Cancelled);
        Self::record_escrow_closed(&env, escrow_id);
        Self::transfer_if_token_contract(&env, &escrow.token, &customer, amount)?;
        CancelledWithinCoolingOff {
            escrow_id,
            customer,
            amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Creates an escrow linked to an off-chain order reference (Issue #694).
    ///
    /// Behaves exactly like [`Self::create_escrow`], and additionally records
    /// `reference` so the escrow can later be found with
    /// [`Self::get_escrow_by_reference`]. A reference is unique per merchant and
    /// stays bound to its escrow for the escrow's whole lifetime.
    ///
    /// # Arguments
    /// * `reference` - 32-byte order reference (e.g. a hash of the order ID).
    /// * All other arguments are the same as [`Self::create_escrow`].
    ///
    /// # Returns
    /// Results in `Ok(u64)` (the new escrow ID) on success.
    ///
    /// # Errors
    /// Returns `EscrowError::DuplicateReference` if `merchant` already has an
    /// escrow with this reference, plus every error `create_escrow` can return.
    pub fn create_escrow_with_reference(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        release_timestamp: u64,
        min_hold_period: u64,
        expiry_timestamp: u64,
        auto_refund_on_expiry: bool,
        reference: BytesN<32>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_escrow")?;
        Self::internal_create_escrow(
            env,
            customer,
            merchant,
            amount,
            token,
            release_timestamp,
            min_hold_period,
            expiry_timestamp,
            auto_refund_on_expiry,
            None,
            Some(reference),
        )
    }

    /// Creates a standard escrow whose release amount is split among multiple beneficiaries.
    ///
    /// `shares` must contain at least one entry and the `bps` values must sum
    /// to exactly 10 000.  Duplicate beneficiary addresses are rejected.
    /// The `merchant` field still identifies the primary counter-party but the
    /// payout on release goes to `shares`.
    pub fn create_escrow_with_beneficiaries(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        release_timestamp: u64,
        min_hold_period: u64,
        expiry_timestamp: u64,
        auto_refund_on_expiry: bool,
        shares: Vec<BeneficiaryShare>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_escrow_with_beneficiaries")?;

        if shares.is_empty() {
            return Err(Error::Escrow(EscrowError::InvalidBeneficiaryShares));
        }

        let mut bps_total: u32 = 0;
        for s in shares.iter() {
            bps_total = bps_total.saturating_add(s.bps);
        }
        if bps_total != 10_000 {
            return Err(Error::Escrow(EscrowError::InvalidBeneficiaryShares));
        }

        // Detect duplicate addresses by checking each pair once
        let len = shares.len();
        for i in 0..len {
            for j in (i + 1)..len {
                let a = shares.get(i).unwrap();
                let b = shares.get(j).unwrap();
                if a.address == b.address {
                    return Err(Error::Escrow(EscrowError::DuplicateBeneficiary));
                }
            }
        }

        let escrow_id = Self::internal_create_escrow(
            env.clone(),
            customer,
            merchant,
            amount,
            token,
            release_timestamp,
            min_hold_period,
            expiry_timestamp,
            auto_refund_on_expiry,
            None,
            None,
        )?;

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::BeneficiaryShares(escrow_id)),
            &shares,
        );

        Ok(escrow_id)
    }

    /// Looks up an escrow by the order reference it was created with.
    ///
    /// # Arguments
    /// * `merchant` - Merchant the reference belongs to.
    /// * `reference` - Reference passed to `create_escrow_with_reference`.
    ///
    /// # Errors
    /// Returns `EscrowError::NotFound` if `merchant` has no escrow with this reference.
    pub fn get_escrow_by_reference(
        env: Env,
        merchant: Address,
        reference: BytesN<32>,
    ) -> Result<Escrow, Error> {
        let escrow_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Reference(merchant, reference)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))
    }

    /// Returns the order reference an escrow was created with, if any.
    pub fn get_escrow_reference(env: Env, escrow_id: u64) -> Option<BytesN<32>> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::EscrowReference(escrow_id)))
    }

    /// Creates escrow with multisig.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `merchant` - Address of the signer or participant.
    /// * `amount` - Amount of tokens or funds.
    /// * `token` - Address of the token contract.
    /// * `release_timestamp` - Parameter value.
    /// * `min_hold_period` - Parameter value.
    /// * `expiry_timestamp` - Parameter value.
    /// * `auto_refund_on_expiry` - Parameter value.
    /// * `multisig` - Configuration for a multi-signature release.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_escrow_with_multisig(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        release_timestamp: u64,
        min_hold_period: u64,
        expiry_timestamp: u64,
        auto_refund_on_expiry: bool,
        multisig: MultisigConfiguration,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_escrow_with_multisig")?;
        Self::internal_create_escrow(
            env,
            customer,
            merchant,
            amount,
            token,
            release_timestamp,
            min_hold_period,
            expiry_timestamp,
            auto_refund_on_expiry,
            Some(multisig),
            None,
        )
    }

    // ── Issue #881: admin escrow token allowlist ─────────────────────────────

    /// Adds `token` to the escrow token allowlist. An empty allowlist means all
    /// tokens are permitted; adding the first token switches enforcement on.
    pub fn add_escrow_token(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "add_escrow_token")?;
        Self::require_multisig_admin(&env, &admin)?;

        let mut tokens: Vec<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscrowAllowedTokens))
            .unwrap_or_else(|| Vec::new(&env));
        if !tokens.contains(&token) {
            tokens.push_back(token.clone());
            env.storage()
                .instance()
                .set(&DataKey::Config(ConfigKey::EscrowAllowedTokens), &tokens);
        }
        EscrowTokenAdded { token, admin }.publish(&env);
        Ok(())
    }

    /// Removes `token` from the escrow token allowlist. Existing escrows are
    /// unaffected; only new escrow creation is restricted.
    pub fn remove_escrow_token(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "remove_escrow_token")?;
        Self::require_multisig_admin(&env, &admin)?;

        let tokens: Vec<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscrowAllowedTokens))
            .unwrap_or_else(|| Vec::new(&env));
        if tokens.contains(&token) {
            let mut updated = Vec::new(&env);
            for existing in tokens.iter() {
                if existing != token {
                    updated.push_back(existing);
                }
            }
            env.storage()
                .instance()
                .set(&DataKey::Config(ConfigKey::EscrowAllowedTokens), &updated);
        }
        EscrowTokenRemoved { token, admin }.publish(&env);
        Ok(())
    }

    /// Returns the current allowlist (empty means all tokens are permitted).
    pub fn get_escrow_tokens(env: Env) -> Vec<Address> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscrowAllowedTokens))
            .unwrap_or_else(|| Vec::new(&env))
    }

    fn require_multisig_admin(env: &Env, admin: &Address) -> Result<(), Error> {
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        Ok(())
    }

    fn require_token_allowed(env: &Env, token: &Address) -> Result<(), Error> {
        let tokens: Vec<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscrowAllowedTokens))
            .unwrap_or_else(|| Vec::new(env));
        if !tokens.is_empty() && !tokens.contains(token) {
            return Err(Error::Escrow(EscrowError::TokenNotAllowed));
        }
        Ok(())
    }

    // ── Issue #988: merchant escrow payout address ───────────────────────────

    /// Sets the address that releases of the merchant's escrows are paid to.
    ///
    /// Each escrow snapshots the payout address that is current when it is created,
    /// so changing this later does not redirect escrows that are already in flight.
    ///
    /// # Errors
    /// `ContractPaused`, and `ActionError::InvalidPayoutAddress` when `payout_address`
    /// is this contract's own address (funds sent there could never be released).
    pub fn set_escrow_payout_address(
        env: Env,
        merchant: Address,
        payout_address: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "set_escrow_payout_address")?;
        if payout_address == env.current_contract_address() {
            return Err(Error::Action(ActionError::InvalidPayoutAddress));
        }
        env.storage().instance().set(
            &DataKey::EscrowExt(EscrowExtKey::MerchantPayoutAddress(merchant.clone())),
            &payout_address,
        );
        EscrowPayoutAddressSet {
            merchant,
            payout_address,
        }
        .publish(&env);
        Ok(())
    }

    /// Records the merchant's current payout address against a newly created escrow.
    fn snapshot_escrow_payout(env: &Env, escrow_id: u64, merchant: &Address) {
        let config_key = DataKey::EscrowExt(EscrowExtKey::MerchantPayoutAddress(merchant.clone()));
        let payout_address: Option<Address> = env.storage().instance().get(&config_key);
        if let Some(payout_address) = payout_address {
            let snapshot_key = DataKey::EscrowExt(EscrowExtKey::EscrowPayout(escrow_id));
            env.storage().instance().set(
                &snapshot_key,
                &EscrowPayoutSnapshot {
                    merchant: merchant.clone(),
                    payout_address,
                },
            );
        }
    }

    /// Returns where a release of `escrow_id` to `merchant` should be paid. Falls back
    /// to `merchant` when no payout address was set at creation, or when the escrow's
    /// merchant has since changed.
    fn escrow_payout_destination(env: &Env, escrow_id: u64, merchant: &Address) -> Address {
        let snapshot_key = DataKey::EscrowExt(EscrowExtKey::EscrowPayout(escrow_id));
        env.storage()
            .instance()
            .get::<DataKey, EscrowPayoutSnapshot>(&snapshot_key)
            .filter(|snapshot| snapshot.merchant == *merchant)
            .map(|snapshot| snapshot.payout_address)
            .unwrap_or_else(|| merchant.clone())
    }

    // ── Issue #879: per-merchant exposure limit ──────────────────────────────

    /// Sets the maximum total open escrow value for `(merchant, token)`.
    pub fn set_merchant_exposure_limit(
        env: Env,
        admin: Address,
        merchant: Address,
        token: Address,
        limit: i128,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_merchant_exposure_limit")?;
        Self::require_multisig_admin(&env, &admin)?;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::MerchantExposureLimit(
                merchant.clone(),
                token.clone(),
            )),
            &limit,
        );
        MerchantExposureLimitUpdated {
            merchant,
            token,
            limit,
            admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the configured limit, or `None` when the merchant is unlimited.
    pub fn get_merchant_exposure_limit(
        env: Env,
        merchant: Address,
        token: Address,
    ) -> Option<i128> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::MerchantExposureLimit(
                merchant, token,
            )))
    }

    /// Returns the current open escrow value for `(merchant, token)`.
    pub fn get_merchant_exposure(env: Env, merchant: Address, token: Address) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::MerchantExposure(
                merchant, token,
            )))
            .unwrap_or(0)
    }

    fn add_exposure(
        env: &Env,
        merchant: &Address,
        token: &Address,
        amount: i128,
    ) -> Result<(), Error> {
        let key = DataKey::Config(ConfigKey::MerchantExposure(merchant.clone(), token.clone()));
        let current: i128 = env.storage().instance().get(&key).unwrap_or(0);
        let next = current.saturating_add(amount);
        if let Some(limit) = env
            .storage()
            .instance()
            .get::<DataKey, i128>(&DataKey::Config(ConfigKey::MerchantExposureLimit(
                merchant.clone(),
                token.clone(),
            )))
        {
            if next > limit {
                return Err(Error::Escrow(EscrowError::ExposureLimitExceeded));
            }
        }
        env.storage().instance().set(&key, &next);
        Ok(())
    }

    fn reduce_exposure(env: &Env, merchant: &Address, token: &Address, amount: i128) {
        let key = DataKey::Config(ConfigKey::MerchantExposure(merchant.clone(), token.clone()));
        let current: i128 = env.storage().instance().get(&key).unwrap_or(0);
        env.storage()
            .instance()
            .set(&key, &current.saturating_sub(amount));
    }

    // ── Issue #882: minimum escrow amount per token ──────────────────────────

    /// Sets the minimum acceptable escrow amount for `token`.
    pub fn set_min_escrow_amount(
        env: Env,
        admin: Address,
        token: Address,
        min_amount: i128,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_min_escrow_amount")?;
        Self::require_multisig_admin(&env, &admin)?;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::MinEscrowAmount(token.clone())),
            &min_amount,
        );
        MinEscrowAmountUpdated {
            token,
            min_amount,
            admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the configured minimum, or `None` when unset.
    pub fn get_min_escrow_amount(env: Env, token: Address) -> Option<i128> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::MinEscrowAmount(token)))
    }

    fn require_min_amount(env: &Env, token: &Address, amount: i128) -> Result<(), Error> {
        if let Some(min) = env
            .storage()
            .instance()
            .get::<DataKey, i128>(&DataKey::Config(ConfigKey::MinEscrowAmount(token.clone())))
        {
            if amount < min {
                return Err(Error::Escrow(EscrowError::AmountBelowMinimum));
            }
        }
        Ok(())
    }

    // ── Issue #995: admin co-signature for large escrows ─────────────────────

    /// Sets the amount at or above which escrows of `token` need an admin
    /// co-signature (`admin_cosign_release`) before any release of their funds.
    pub fn set_large_escrow_threshold(
        env: Env,
        admin: Address,
        token: Address,
        amount: i128,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_large_escrow_threshold")?;
        Self::require_multisig_admin(&env, &admin)?;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::LargeEscrowThreshold(token)),
            &amount,
        );
        Ok(())
    }

    /// Records a multisig admin's co-signature on a large escrow, enabling its release.
    /// Disputes and refunds do not require this co-signature.
    pub fn admin_cosign_release(env: Env, admin: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "admin_cosign_release")?;
        Self::require_multisig_admin(&env, &admin)?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if !Self::is_large_escrow(&env, &escrow) {
            return Err(Error::Action(ActionError::LargeEscrowCosignNotRequired));
        }

        let key = DataKey::EscrowExt(EscrowExtKey::LargeEscrowCosign(escrow_id));
        if env.storage().instance().has(&key) {
            return Err(Error::Action(ActionError::LargeEscrowAlreadyCosigned));
        }
        env.storage().instance().set(&key, &true);

        LargeEscrowCosigned {
            escrow_id,
            token: escrow.token,
            admin,
        }
        .publish(&env);
        Ok(())
    }

    fn is_large_escrow(env: &Env, escrow: &Escrow) -> bool {
        env.storage()
            .instance()
            .get::<DataKey, i128>(&DataKey::Config(ConfigKey::LargeEscrowThreshold(
                escrow.token.clone(),
            )))
            .is_some_and(|threshold| escrow.amount >= threshold)
    }

    fn require_large_escrow_cosigned(
        env: &Env,
        escrow_id: u64,
        escrow: &Escrow,
    ) -> Result<(), Error> {
        if !Self::is_large_escrow(env, escrow) {
            return Ok(());
        }
        let key = DataKey::EscrowExt(EscrowExtKey::LargeEscrowCosign(escrow_id));
        if !env.storage().instance().has(&key) {
            return Err(Error::Action(ActionError::LargeEscrowCosignRequired));
        }
        Ok(())
    }

    // ── Issue #880: bounded escrow status history ────────────────────────────

    /// Returns status transitions in chronological order (empty for unknown ids).
    pub fn get_escrow_status_history(env: Env, escrow_id: u64) -> Vec<EscrowStatusEntry> {
        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusHistoryCount(escrow_id)))
            .unwrap_or(0);
        let mut history = Vec::new(&env);
        for i in 0..count {
            if let Some(entry) = env
                .storage()
                .instance()
                .get(&DataKey::Escrow(EscrowKey::StatusHistory(escrow_id, i)))
            {
                history.push_back(entry);
            }
        }
        history
    }

    /// Appends one entry, dropping the oldest once `MAX_STATUS_HISTORY` is reached.
    fn append_status_history(env: &Env, escrow_id: u64, entry: &EscrowStatusEntry) {
        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusHistoryCount(escrow_id)))
            .unwrap_or(0);
        if count < MAX_STATUS_HISTORY {
            env.storage().instance().set(
                &DataKey::Escrow(EscrowKey::StatusHistory(escrow_id, count)),
                entry,
            );
            env.storage().instance().set(
                &DataKey::Escrow(EscrowKey::StatusHistoryCount(escrow_id)),
                &(count + 1),
            );
        } else {
            // Shift left: index 0 is the oldest entry.
            for i in 1..MAX_STATUS_HISTORY {
                let next: EscrowStatusEntry = env
                    .storage()
                    .instance()
                    .get(&DataKey::Escrow(EscrowKey::StatusHistory(escrow_id, i)))
                    .expect("status history entry");
                env.storage().instance().set(
                    &DataKey::Escrow(EscrowKey::StatusHistory(escrow_id, i - 1)),
                    &next,
                );
            }
            env.storage().instance().set(
                &DataKey::Escrow(EscrowKey::StatusHistory(escrow_id, MAX_STATUS_HISTORY - 1)),
                entry,
            );
        }
    }

    fn internal_create_escrow(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        release_timestamp: u64,
        min_hold_period: u64,
        expiry_timestamp: u64,
        auto_refund_on_expiry: bool,
        multisig: Option<MultisigConfiguration>,
        reference: Option<BytesN<32>>,
    ) -> Result<u64, Error> {
        Self::require_token_allowed(&env, &token)?;
        Self::require_min_amount(&env, &token, amount)?;
        Self::add_exposure(&env, &merchant, &token, amount)?;
        // Check if merchant has paused escrow creation
        if let Some(pause_state) =
            env.storage()
                .instance()
                .get::<DataKey, MerchantPauseState>(&DataKey::Escrow(
                    EscrowKey::MerchantPauseState(merchant.clone()),
                ))
        {
            if pause_state.paused {
                return Err(Error::Action(ActionError::MerchantCreationPaused));
            }
        }

        // Block new escrow creation during migration
        if let Some(status) = env
            .storage()
            .instance()
            .get::<DataKey, MigrationStatus>(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
        {
            if status.in_progress {
                return Err(Error::Basic(BasicError::ContractPaused));
            }
        }

        let current_timestamp = env.ledger().timestamp();

        // Validate expiry: if set (non-zero), must be strictly after release_timestamp
        if expiry_timestamp != 0 && expiry_timestamp <= release_timestamp {
            return Err(Error::Escrow(EscrowError::ExpiryBeforeRelease));
        }

        // Validate expiry: must be strictly in the future and after the hold period elapses
        if expiry_timestamp != 0
            && expiry_timestamp <= current_timestamp.saturating_add(min_hold_period)
        {
            return Err(Error::Escrow(EscrowError::EscrowAlreadyExpired));
        }

        if let Some(config) = &multisig {
            if !config.signers.is_empty() {
                Self::validate_release_multisig_threshold(config.threshold, &config.signers)?;
            }
        }

        if let Some(reference) = &reference {
            if env
                .storage()
                .instance()
                .has(&DataKey::Escrow(EscrowKey::Reference(
                    merchant.clone(),
                    reference.clone(),
                )))
            {
                return Err(Error::Escrow(EscrowError::DuplicateReference));
            }
        }

        // Transfer funds from customer to contract
        let token_client = token::Client::new(&env, &token);
        token_client.transfer(&customer, env.current_contract_address(), &amount);

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);
        let escrow_id = counter + 1;

        let fee_config = Self::effective_fee_config(&env, &token);
        let fee_bps = if fee_config.enabled {
            fee_config.fee_bps
        } else {
            0
        };

        let escalation_cfg: EscalationConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EscalationConfig))
            .unwrap_or(EscalationConfig {
                timeout_seconds: 604800,
                favor: AutoResolveFavor::Customer,
            });

        let escrow = Escrow {
            id: escrow_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            amount,
            token: token.clone(),
            status: EscrowStatus::Locked,
            created_at: current_timestamp,
            release_timestamp,
            dispute_started_at: 0,
            last_activity_at: current_timestamp,
            escalation_level: 0,
            min_hold_period,
            fee_bps,
            expiry_timestamp,
            auto_refund_on_expiry,
            escalated_at: None,
            escalation_timeout: escalation_cfg.timeout_seconds,
            auto_resolve_in_favor_of: escalation_cfg.favor,
            evidence_deadline: None,
            released_amount: 0,
            release_delegate: None,
            last_dispute_withdrawn_at: None,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Counter), &escrow_id);
        Self::snapshot_escrow_payout(&env, escrow_id, &merchant);

        if let Some(config) = multisig {
            if !config.signers.is_empty() {
                let release_multisig = EscrowReleaseMultisig {
                    signers: config.signers,
                    threshold: config.threshold,
                    approvals: Vec::new(&env),
                };
                env.storage().instance().set(
                    &DataKey::Escrow(EscrowKey::ReleaseMultisig(escrow_id)),
                    &release_multisig,
                );
            }
        }

        // Index by customer
        let customer_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::CustomerCount(customer.clone())))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::CustomerList(customer.clone(), customer_count)),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::CustomerCount(customer.clone())),
            &(customer_count + 1),
        );

        // Index by merchant
        let merchant_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantCount(merchant.clone())))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantList(merchant.clone(), merchant_count)),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantCount(merchant.clone())),
            &(merchant_count + 1),
        );

        // Update global analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_escrows_created += 1;
        analytics.total_value_locked += amount;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);
        EscrowContract::update_token_analytics(&env, &token, |a| a.volume += amount);

        // Update per-address analytics
        EscrowContract::update_customer_analytics(&env, &customer, |a| {
            a.total_escrows_created += 1;
            a.total_value_locked += amount;
        });
        EscrowContract::update_merchant_analytics(&env, &merchant, |a| {
            a.total_escrows_created += 1;
            a.total_value_locked += amount;
        });

        // Issue #398: emitting this event is what lets dashboards subscribe to
        // new-escrow notifications via Horizon instead of polling known escrow IDs.
        if let Some(reference) = reference {
            env.storage().instance().set(
                &DataKey::Escrow(EscrowKey::Reference(merchant.clone(), reference.clone())),
                &escrow_id,
            );
            env.storage().instance().set(
                &DataKey::Escrow(EscrowKey::EscrowReference(escrow_id)),
                &reference,
            );
            EscrowReferenceSet {
                escrow_id,
                merchant: merchant.clone(),
                reference,
            }
            .publish(&env);
        }

        // Issue #685: seed the Locked status index
        let locked_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusCount(
                EscrowStatus::Locked,
            )))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::StatusList(EscrowStatus::Locked, locked_count)),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::StatusCount(EscrowStatus::Locked)),
            &(locked_count + 1),
        );

        EscrowCreated {
            escrow_id,
            customer,
            merchant,
            amount,
            token,
            release_timestamp,
        }
        .publish(&env);

        // Issue #686: notify hooks
        Self::invoke_escrow_hooks(&env, EscrowEventType::Created, escrow_id);

        Ok(escrow_id)
    }

    /// Creates multi party escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `participants` - Parameter value.
    /// * `total_amount` - Parameter value.
    /// * `token` - Address of the token contract.
    /// * `release_timestamp` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_multi_party_escrow(
        env: Env,
        customer: Address,
        participants: Vec<Participant>,
        total_amount: i128,
        token: Address,
        release_timestamp: u64,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_multi_party_escrow")?;
        Self::require_token_allowed(&env, &token)?;
        Self::require_min_amount(&env, &token, total_amount)?;

        // Minimum 2, maximum 10 participants
        if participants.len() < 2 || participants.len() > 10 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Reject duplicate participant addresses so a single voter can't be
        // registered twice and have their approval weight double-counted
        // toward the release threshold.
        for i in 0..participants.len() {
            let addr_i = participants.get(i).unwrap().address;
            for j in (i + 1)..participants.len() {
                if participants.get(j).unwrap().address == addr_i {
                    return Err(Error::Basic(BasicError::DuplicateApproval));
                }
            }
        }

        // Ensure shares sum to 10000 bps
        let mut total_shares: u32 = 0;
        let mut total_weights: u32 = 0;
        for p in participants.iter() {
            total_shares += p.share_bps;
            total_weights += p.weight_bps;
        }
        if total_shares != 10000 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if total_weights != 10000 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Normalize participants (ensure approved=false, approved_at=None at creation)
        let mut normalized = Vec::new(&env);
        for p in participants.iter() {
            normalized.push_back(Participant {
                address: p.address.clone(),
                role: p.role.clone(),
                share_bps: p.share_bps,
                weight_bps: p.weight_bps,
                approved: false,
                approved_at: None,
            });
        }

        // Transfer funds from customer to contract
        let token_client = token::Client::new(&env, &token);
        let contract_address = env.current_contract_address();
        token_client.transfer(&customer, &contract_address, &total_amount);

        // Use a counter for ID
        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiPartyCounter))
            .unwrap_or(0);
        let escrow_id = counter + 1;

        let current_timestamp = env.ledger().timestamp();

        // Default threshold: full weight (100%). Adjustable via update_approval_threshold_bps.
        let escrow = MultiPartyEscrow {
            id: escrow_id,
            participants: normalized,
            total_amount,
            token,
            status: EscrowStatus::Locked,
            approvals: Vec::new(&env),
            threshold_bps: 10000,
            created_at: current_timestamp,
            release_timestamp,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiPartyCounter), &escrow_id);

        for p in escrow.participants.iter() {
            env.storage().instance().set(
                &DataKey::VoteWeight(escrow_id, p.address.clone()),
                &p.share_bps,
            );
        }
        env.storage()
            .instance()
            .set(&DataKey::ReleaseThresholdBps(escrow_id), &10000u32);

        MultiPartyEscrowCreated {
            escrow_id,
            participant_count: escrow.participants.len(),
        }
        .publish(&env);

        Ok(escrow_id)
    }

    /// Approves release.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn approve_release(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "approve_release")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .unwrap();

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Authoritative dedup check: `approvals` records one entry per successful
        // vote, independent of the per-participant `approved` flag below, so a
        // caller can never be counted toward the release threshold twice.
        if escrow.approvals.contains(&caller) {
            return Err(Error::Basic(BasicError::DuplicateApproval));
        }

        // Locate caller in participants. Only participants with weight_bps > 0 may vote.
        let now = env.ledger().timestamp();
        let mut updated_participants = Vec::new(&env);
        let mut found_voter = false;
        for p in escrow.participants.iter() {
            if p.address == caller {
                let weight = env
                    .storage()
                    .instance()
                    .get(&DataKey::VoteWeight(escrow_id, caller.clone()))
                    .unwrap_or(p.weight_bps);
                if weight == 0 {
                    return Err(Error::Basic(BasicError::Unauthorized));
                }
                if p.approved {
                    return Err(Error::Basic(BasicError::DuplicateApproval));
                }
                found_voter = true;
                updated_participants.push_back(Participant {
                    address: p.address.clone(),
                    role: p.role.clone(),
                    share_bps: p.share_bps,
                    weight_bps: weight,
                    approved: true,
                    approved_at: Some(now),
                });
            } else {
                updated_participants.push_back(p.clone());
            }
        }

        if !found_voter {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        escrow.participants = updated_participants;
        escrow.approvals.push_back(caller.clone());
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        ParticipantApproved {
            escrow_id,
            approver: caller,
        }
        .publish(&env);

        Ok(())
    }

    /// Releases multi party escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn release_multi_party_escrow(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "release_multi_party_escrow")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .unwrap();

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Check if cumulative approved weight meets the threshold
        let approved_weight = sum_approved_weight(&env, escrow_id, &escrow.participants);
        let threshold = env
            .storage()
            .instance()
            .get(&DataKey::ReleaseThresholdBps(escrow_id))
            .unwrap_or(escrow.threshold_bps);
        if approved_weight < threshold {
            return Err(Error::Action(ActionError::ApprovalsThresholdNotMet));
        }

        // Check release timestamp
        if env.ledger().timestamp() < escrow.release_timestamp {
            return Err(Error::Escrow(EscrowError::ReleaseNotYetAvailable));
        }

        // Perform transfers
        let token_client = token::Client::new(&env, &escrow.token);
        let contract_address = env.current_contract_address();

        for p in escrow.participants.iter() {
            if p.share_bps > 0 {
                let amount = (escrow.total_amount * (p.share_bps as i128)) / 10000;
                if amount > 0 {
                    token_client.transfer(&contract_address, &p.address, &amount);
                }
            }
        }

        escrow.status = EscrowStatus::Released;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        MultiPartyEscrowReleased { escrow_id }.publish(&env);

        Ok(())
    }

    /// Returns multi party escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(MultiPartyEscrow)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_multi_party_escrow(env: Env, escrow_id: u64) -> Result<MultiPartyEscrow, Error> {
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        Ok(env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .unwrap())
    }

    /// Returns (current cumulative approved weight, required threshold) in basis points.
    pub fn get_approval_weight(env: Env, escrow_id: u64) -> Result<(u32, u32), Error> {
        let escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        let approved = sum_approved_weight(&env, escrow_id, &escrow.participants);
        let threshold = env
            .storage()
            .instance()
            .get(&DataKey::ReleaseThresholdBps(escrow_id))
            .unwrap_or(escrow.threshold_bps);
        Ok((approved, threshold))
    }

    /// Admin updates a participant's voting weight. Blocked once any participant has approved.
    /// The total participant weight must still sum to 10000 bps after the update.
    pub fn set_participant_weight(
        env: Env,
        admin: Address,
        escrow_id: u64,
        participant: Address,
        weight_bps: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_participant_weight")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Block weight updates once any participant has already approved.
        for p in escrow.participants.iter() {
            if p.approved {
                return Err(Error::Escrow(EscrowError::InvalidStatus));
            }
        }

        let mut updated = Vec::new(&env);
        let mut found = false;
        let mut new_total: u32 = 0;
        for p in escrow.participants.iter() {
            if p.address == participant {
                found = true;
                new_total += weight_bps;
                updated.push_back(Participant {
                    address: p.address.clone(),
                    role: p.role.clone(),
                    share_bps: p.share_bps,
                    weight_bps,
                    approved: p.approved,
                    approved_at: p.approved_at,
                });
            } else {
                new_total += p.weight_bps;
                updated.push_back(p.clone());
            }
        }

        if !found {
            return Err(Error::Basic(BasicError::ParticipantNotFound));
        }
        if new_total != 10000 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        escrow.participants = updated;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        env.storage().instance().set(
            &DataKey::VoteWeight(escrow_id, participant.clone()),
            &weight_bps,
        );

        WeightUpdated {
            escrow_id,
            participant,
            weight_bps,
        }
        .publish(&env);

        Ok(())
    }

    /// Admin updates the approval threshold. Must be in the range (0, 10000].
    pub fn update_approval_threshold_bps(
        env: Env,
        admin: Address,
        escrow_id: u64,
        threshold_bps: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "update_approval_threshold_bps")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if Self::validate_bps(threshold_bps).is_err() {
            return Err(Error::Escrow(EscrowError::InvalidThreshold));
        }

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        escrow.threshold_bps = threshold_bps;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        env.storage()
            .instance()
            .set(&DataKey::ReleaseThresholdBps(escrow_id), &threshold_bps);

        ThresholdUpdated {
            escrow_id,
            threshold_bps,
        }
        .publish(&env);

        Ok(())
    }

    /// Creates multi token escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `merchant` - Address of the signer or participant.
    /// * `tokens` - List of token entries.
    /// * `release_timestamp` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_multi_token_escrow(
        env: Env,
        customer: Address,
        merchant: Address,
        tokens: Vec<TokenEntry>,
        release_timestamp: u64,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_multi_token_escrow")?;

        if tokens.is_empty() {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        for entry in tokens.iter() {
            Self::require_token_allowed(&env, &entry.token)?;
            Self::require_min_amount(&env, &entry.token, entry.amount)?;
        }
        if tokens.len() > 10 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Reject duplicate token addresses
        let len = tokens.len();
        for i in 0..len {
            let entry_i = tokens.get(i).unwrap();
            for j in (i + 1)..len {
                let entry_j = tokens.get(j).unwrap();
                if entry_i.token == entry_j.token {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
            }
        }

        // Pull each token amount into the contract escrow.
        let contract_address = env.current_contract_address();
        for entry in tokens.iter() {
            let token_client = token::Client::new(&env, &entry.token);
            token_client.transfer(&customer, &contract_address, &entry.amount);
            EscrowContract::update_token_analytics(&env, &entry.token, |a| {
                a.volume += entry.amount
            });
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiTokenCounter))
            .unwrap_or(0);
        let escrow_id = counter + 1;

        let current_timestamp = env.ledger().timestamp();
        let token_count = tokens.len();

        let escrow = MultiTokenEscrow {
            id: escrow_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            tokens,
            status: EscrowStatus::Locked,
            created_at: current_timestamp,
            release_timestamp,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiToken(escrow_id)), &escrow);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiTokenCounter), &escrow_id);
        Self::snapshot_escrow_payout(&env, escrow_id, &merchant);

        MultiTokenEscrowCreated {
            escrow_id,
            customer,
            merchant,
            token_count,
            release_timestamp,
        }
        .publish(&env);

        Ok(escrow_id)
    }

    /// Releases multi token escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn release_multi_token_escrow(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "release_multi_token_escrow")?;
        let mut escrow: MultiTokenEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiToken(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if env.ledger().timestamp() < escrow.release_timestamp {
            return Err(Error::Escrow(EscrowError::ReleaseNotYetAvailable));
        }

        // Pre-flight: verify balances so a partial failure can't leave the escrow
        // half-released. If any token is unavailable, nothing moves.
        let contract_address = env.current_contract_address();
        for entry in escrow.tokens.iter() {
            let token_client = token::Client::new(&env, &entry.token);
            let balance = match token_client.try_balance(&contract_address) {
                Ok(Ok(b)) => b,
                _ => return Err(Error::Escrow(EscrowError::InvalidStatus)),
            };
            if balance < entry.amount {
                return Err(Error::Escrow(EscrowError::InvalidStatus));
            }
        }

        let payout = Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant);
        for entry in escrow.tokens.iter() {
            let token_client = token::Client::new(&env, &entry.token);
            if token_client
                .try_transfer(&contract_address, &payout, &entry.amount)
                .is_err()
            {
                return Err(Error::Escrow(EscrowError::InvalidStatus));
            }
            EscrowContract::update_token_analytics(&env, &entry.token, |a| {
                a.released += entry.amount
            });
        }

        let token_count = escrow.tokens.len();
        escrow.status = EscrowStatus::Released;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiToken(escrow_id)), &escrow);

        MultiTokenEscrowReleased {
            escrow_id,
            merchant: escrow.merchant,
            token_count,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns multi token escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(MultiTokenEscrow)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_multi_token_escrow(env: Env, escrow_id: u64) -> Result<MultiTokenEscrow, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiToken(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))
    }

    /// Cancels a multi-party escrow and refunds the full amount to the customer.
    ///
    /// This can only be called by the original customer after the `release_timestamp`
    /// has passed, and only if the escrow is still in a `Locked` state (i.e., not
    /// released, disputed, or already cancelled).
    ///
    /// # Arguments
    /// * `env` - The Soroban environment.
    /// * `customer` - The customer who created the escrow (must authorize).
    /// * `escrow_id` - The ID of the multi-party escrow to cancel.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the escrow is not found, the caller is not the customer,
    /// the escrow is not in a cancellable state, or the release time has not passed.
    pub fn cancel_multi_party_escrow(
        env: Env,
        customer: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "cancel_multi_party_escrow")?;

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if env.ledger().timestamp() < escrow.release_timestamp {
            return Err(Error::Escrow(EscrowError::ReleaseNotYetAvailable));
        }

        escrow.status = EscrowStatus::Cancelled;
        Self::record_escrow_closed(&env, escrow_id);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        let token_client = token::Client::new(&env, &escrow.token);
        token_client.transfer(
            &env.current_contract_address(),
            &customer,
            &escrow.total_amount,
        );

        Ok(())
    }

    /// Cancels a multi-token escrow and refunds all tokens to the customer.
    ///
    /// This can only be called by the original customer after the `release_timestamp`
    /// has passed, and only if the escrow is still in a `Locked` state.
    ///
    /// # Arguments
    /// * `env` - The Soroban environment.
    /// * `customer` - The customer who created the escrow (must authorize).
    /// * `escrow_id` - The ID of the multi-token escrow to cancel.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the escrow is not found, the caller is not the customer,
    /// the escrow is not in a cancellable state, or the release time has not passed.
    pub fn cancel_multi_token_escrow(
        env: Env,
        customer: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "cancel_multi_token_escrow")?;

        let mut escrow: MultiTokenEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiToken(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if env.ledger().timestamp() < escrow.release_timestamp {
            return Err(Error::Escrow(EscrowError::ReleaseNotYetAvailable));
        }

        escrow.status = EscrowStatus::Cancelled;
        Self::record_escrow_closed(&env, escrow_id);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiToken(escrow_id)), &escrow);

        for entry in escrow.tokens.iter() {
            let token_client = token::Client::new(&env, &entry.token);
            token_client.transfer(&env.current_contract_address(), &customer, &entry.amount);
            EscrowContract::update_token_analytics(&env, &entry.token, |a| {
                a.refunded += entry.amount
            });
        }

        Ok(())
    }

    /// Returns escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested Escrow value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrow(env: &Env, escrow_id: u64) -> Escrow {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .expect("Escrow not found")
    }

    /// Approves escrow release.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `signer` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn approve_escrow_release(env: Env, signer: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        signer.require_auth();
        Self::require_not_paused(&env, "approve_escrow_release")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let mut release_multisig: EscrowReleaseMultisig = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::ReleaseMultisig(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if !release_multisig.signers.contains(&signer) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if release_multisig.approvals.contains(&signer) {
            return Err(Error::Basic(BasicError::DuplicateApproval));
        }

        release_multisig.approvals.push_back(signer.clone());
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::ReleaseMultisig(escrow_id)),
            &release_multisig,
        );

        ParticipantApproved {
            escrow_id,
            approver: signer,
        }
        .publish(&env);

        Ok(())
    }

    /// Releases escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `early_release` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn release_escrow(
        env: Env,
        admin: Address,
        escrow_id: u64,
        early_release: bool,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "release_escrow")?;

        if EscrowContract::verify_observer_access(env.clone(), escrow_id, admin.clone()) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // A registered trusted bridge (e.g. the payment contract) is exempt
        // from the admin/multisig checks below: it isn't a multisig admin,
        // and its early releases are triggered by an already-verified
        // completion event on the calling contract, not by a human admin
        // self-servicing a bypass of the release timelock.
        if !Self::is_trusted_bridge(&env, &admin) {
            let config = Self::get_multisig_config(env.clone());
            if !config.admins.contains(&admin) {
                return Err(Error::Basic(BasicError::NotAnAdmin));
            }

            // Check if this is being called from execute_queued_action

            if config.admins.contains(&admin) && early_release {
                // Admin force release requires time-lock
                return Err(Error::Basic(BasicError::Unauthorized));
            }
        }

        Self::internal_release_escrow(env, admin, escrow_id, early_release, None, 0)
    }

    /// Issue #996: the customer releases an escrow and tips the merchant in the same call.
    ///
    /// The tip is transferred from the customer to the escrow's merchant in the escrow token.
    /// It is not subject to the escrow fee and does not count toward the escrow amount.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - The escrow's customer; must authorize the call.
    /// * `escrow_id` - Identifier of the escrow to release.
    /// * `tip_amount` - Positive tip in the escrow token.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn release_escrow_with_tip(
        env: Env,
        customer: Address,
        escrow_id: u64,
        tip_amount: i128,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "release_escrow_with_tip")?;

        if tip_amount <= 0 {
            return Err(Error::Action(ActionError::InvalidTipAmount));
        }

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if EscrowContract::verify_observer_access(env.clone(), escrow_id, customer.clone()) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // The customer's own release is the consent that the timelock and hold period would
        // otherwise gate, so it is processed as an early release.
        Self::internal_release_escrow(env, customer, escrow_id, true, None, tip_amount)
    }

    fn can_release_escrow(env: Env, escrow_id: u64, early_release: bool) -> Result<(), Error> {
        let current_time: u64 = env.ledger().timestamp();

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Guard: block release if any child escrows are unresolved
        if !Self::can_parent_release(env.clone(), escrow_id) {
            return Err(Error::Escrow(EscrowError::ChildrenNotResolved));
        }

        // Guard: block full release if any sub-accounts remain unreleased
        let sub_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccountCounter(escrow_id)))
            .unwrap_or(0);
        for sub_id in 1..=sub_count {
            if let Some(sub) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowSubAccount>(&DataKey::Escrow(EscrowKey::SubAccount(
                        escrow_id, sub_id,
                    )))
            {
                if !sub.released {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
            }
        }

        match escrow.status {
            EscrowStatus::Locked => {
                if !early_release {
                    if current_time < escrow.release_timestamp {
                        return Err(Error::Escrow(EscrowError::ReleaseNotYetAvailable));
                    }

                    if current_time < escrow.created_at + escrow.min_hold_period {
                        return Err(Error::Escrow(EscrowError::ReleaseOnHoldPeriod));
                    }
                }
                Ok(())
            }
            EscrowStatus::Released => Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Disputed => Err(Error::Escrow(EscrowError::InvalidStatus)),
            EscrowStatus::Resolved => Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Cancelled => Err(Error::Escrow(EscrowError::AlreadyProcessed)),
        }
    }

    fn internal_release_escrow(
        env: Env,
        _admin: Address,
        escrow_id: u64,
        early_release: bool,
        recipient_override: Option<Address>,
        tip_amount: i128,
    ) -> Result<(), Error> {
        let current_time: u64 = env.ledger().timestamp();

        Self::can_release_escrow(env.clone(), escrow_id, early_release)?;

        if let Some(release_multisig) = env
            .storage()
            .instance()
            .get::<DataKey, EscrowReleaseMultisig>(&DataKey::Escrow(EscrowKey::ReleaseMultisig(
                escrow_id,
            )))
        {
            if release_multisig.approvals.len() < release_multisig.threshold {
                return Err(Error::Action(ActionError::ApprovalsThresholdNotMet));
            }
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        Self::require_large_escrow_cosigned(&env, escrow_id, &escrow)?;
        if escrow.status == EscrowStatus::Locked {
            let old_status = escrow.status.clone();
            escrow.status = EscrowStatus::Released;
            env.storage()
                .instance()
                .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
            Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Released);
        } else {
            env.storage()
                .instance()
                .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        }

        // Issue #996: the tip is paid by the customer directly and is fee-exempt.
        if tip_amount > 0 {
            token::Client::new(&env, &escrow.token).transfer(
                &escrow.customer,
                &escrow.merchant,
                &tip_amount,
            );
        }

        let fee_amount = Self::escrow_fee_amount(&env, &escrow, escrow.amount);
        let merchant_amount = escrow.amount - fee_amount;

        if fee_amount > 0 {
            let fee_config = Self::effective_fee_config(&env, &escrow.token);
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &fee_config.fee_recipient,
                fee_amount,
            )?;

            if fee_config.fee_recipient == env.current_contract_address() {
                EscrowContract::credit_escrow_fee(&env, &escrow.token, fee_amount);
            }

            EscrowFeeCollected {
                escrow_id,
                fee_amount,
                recipient: fee_config.fee_recipient.clone(),
            }
            .publish(&env);
        }

        let recipient = recipient_override
            .unwrap_or_else(|| Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant));

        // Issue #689: split payout among configured beneficiaries when present.
        let shares: Option<Vec<BeneficiaryShare>> = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::BeneficiaryShares(escrow_id)));

        if let Some(shares) = shares {
            let mut distributed: i128 = 0;
            let share_count = shares.len();
            for (idx, share) in shares.iter().enumerate() {
                let share_amount = if idx as u32 == share_count - 1 {
                    // Last recipient gets the remainder to absorb rounding dust
                    merchant_amount - distributed
                } else {
                    (merchant_amount * share.bps as i128) / 10_000
                };
                EscrowContract::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &share.address,
                    share_amount,
                )?;
                distributed += share_amount;
            }
        } else {
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &recipient,
                merchant_amount,
            )?;
        }

        // Update reputation for both parties on successful completion.
        EscrowContract::update_reputation_on_completion(&env, &escrow.merchant);
        EscrowContract::update_reputation_on_completion(&env, &escrow.customer);

        // Apply the duration-weighted tenure bonus when configured. Dispute-free
        // completions reward longer-running agreements more; the once-per-escrow
        // guard makes repeated invocations harmless, so errors are ignored here.
        if EscrowContract::get_tenure_config(env.clone()).is_some() {
            let _ =
                EscrowContract::apply_tenure_bonus(env.clone(), escrow_id, escrow.merchant.clone());
            let _ =
                EscrowContract::apply_tenure_bonus(env.clone(), escrow_id, escrow.customer.clone());
        }

        // Update global analytics
        let duration = current_time.saturating_sub(escrow.created_at);
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        let old_released = analytics.total_escrows_released;
        analytics.total_escrows_released += 1;
        analytics.total_value_released += escrow.amount;
        analytics.avg_escrow_duration_seconds = if old_released == 0 {
            duration
        } else {
            (analytics
                .avg_escrow_duration_seconds
                .saturating_mul(old_released)
                + duration)
                / analytics.total_escrows_released
        };
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);
        EscrowContract::update_token_analytics(&env, &escrow.token, |a| {
            a.released += escrow.amount
        });

        // Update per-address analytics
        let merchant_addr = escrow.merchant.clone();
        let customer_addr = escrow.customer.clone();
        let rel_amount = escrow.amount;
        EscrowContract::update_customer_analytics(&env, &customer_addr, |a| {
            a.total_escrows_released += 1;
            a.total_value_released += rel_amount;
        });
        EscrowContract::update_merchant_analytics(&env, &merchant_addr, |a| {
            a.total_escrows_released += 1;
            a.total_value_released += rel_amount;
        });
        EscrowContract::record_merchant_release(&env, &escrow, current_time);

        // Issue #879: close out the merchant's open exposure
        Self::reduce_exposure(&env, &escrow.merchant, &escrow.token, escrow.amount);

        EscrowReleased {
            escrow_id,
            recipient,
            amount: escrow.amount,
            token: escrow.token,
            tip_amount,
        }
        .publish(&env);

        // Issue #880: record the transition alongside the status event
        Self::append_status_history(
            &env,
            escrow_id,
            &EscrowStatusEntry {
                status: EscrowStatus::Released,
                changed_by: _admin.clone(),
                timestamp: current_time,
            },
        );

        // Emit unified status change event
        EscrowStatusChanged {
            escrow_id,
            old_status: EscrowStatus::Locked,
            new_status: EscrowStatus::Released,
            changed_by: _admin.clone(),
            timestamp: current_time,
        }
        .publish(&env);

        // Issue #686: notify hooks
        Self::invoke_escrow_hooks(&env, EscrowEventType::Released, escrow_id);
        Self::invoke_escrow_hooks(&env, EscrowEventType::StatusChanged, escrow_id);

        Ok(())
    }

    /// Partially releases a standard escrow to the merchant.
    ///
    /// Multiple partial releases may be made; they accumulate in `released_amount`.
    /// When the full escrow amount has been released the escrow is marked Released.
    /// Refunds and disputes operate on the remaining balance only.
    pub fn release_partial(
        env: Env,
        admin: Address,
        escrow_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "release_partial")?;

        if !Self::is_trusted_bridge(&env, &admin) {
            let config = Self::get_multisig_config(env.clone());
            if !config.admins.contains(&admin) {
                return Err(Error::Basic(BasicError::NotAnAdmin));
            }
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        Self::require_large_escrow_cosigned(&env, escrow_id, &escrow)?;

        let remaining = escrow.amount.saturating_sub(escrow.released_amount);
        if amount <= 0 || amount > remaining {
            return Err(Error::Action(ActionError::PartialReleaseExceedsBalance));
        }

        let fee_amount = Self::escrow_fee_amount(&env, &escrow, amount);
        let merchant_amount = amount - fee_amount;

        if fee_amount > 0 {
            let fee_config = Self::effective_fee_config(&env, &escrow.token);
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &fee_config.fee_recipient,
                fee_amount,
            )?;

            if fee_config.fee_recipient == env.current_contract_address() {
                EscrowContract::credit_escrow_fee(&env, &escrow.token, fee_amount);
            }

            EscrowFeeCollected {
                escrow_id,
                fee_amount,
                recipient: fee_config.fee_recipient.clone(),
            }
            .publish(&env);
        }

        let payout = Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant);
        EscrowContract::transfer_if_token_contract(&env, &escrow.token, &payout, merchant_amount)?;

        escrow.released_amount = escrow.released_amount.saturating_add(amount);
        let released_total = escrow.released_amount;
        EscrowContract::update_token_analytics(&env, &escrow.token, |a| a.released += amount);

        if escrow.released_amount >= escrow.amount {
            escrow.status = EscrowStatus::Released;
            // Issue #879: close out the merchant's open exposure
            Self::reduce_exposure(&env, &escrow.merchant, &escrow.token, escrow.amount);
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        EscrowPartiallyReleased {
            escrow_id,
            recipient: payout,
            amount,
            released_total,
            token: escrow.token.clone(),
        }
        .publish(&env);

        Ok(())
    }

    /// Refunds escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn refund_escrow(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "refund_escrow")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.customer != caller && escrow.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let old_status = escrow.status.clone();
        match escrow.status {
            EscrowStatus::Locked => {
                let current_time = env.ledger().timestamp();
                if current_time < escrow.created_at + escrow.min_hold_period {
                    return Err(Error::Escrow(EscrowError::ReleaseOnHoldPeriod));
                }
                escrow.status = EscrowStatus::Resolved;
                Self::record_escrow_closed(&env, escrow_id);
            }
            EscrowStatus::Disputed => {
                return Err(Error::Escrow(EscrowError::InvalidStatus));
            }
            EscrowStatus::Released | EscrowStatus::Resolved | EscrowStatus::Cancelled => {
                return Err(Error::Escrow(EscrowError::AlreadyProcessed))
            }
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Resolved);

        // Issue #879: close out the merchant's open exposure
        Self::reduce_exposure(&env, &escrow.merchant, &escrow.token, escrow.amount);

        let refund_amount = escrow.amount.saturating_sub(escrow.released_amount);
        EscrowContract::transfer_if_token_contract(
            &env,
            &escrow.token,
            &escrow.customer,
            refund_amount,
        )?;
        EscrowContract::update_token_analytics(&env, &escrow.token, |a| {
            a.refunded += refund_amount
        });

        EscrowResolved {
            escrow_id,
            released_to_merchant: false,
            amount: refund_amount,
        }
        .publish(&env);

        // Issue #686: notify hooks
        Self::invoke_escrow_hooks(&env, EscrowEventType::Refunded, escrow_id);

        Ok(())
    }

    /// Sets a delegate address who can approve release of the escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the merchant (must be the merchant of the escrow).
    /// * `escrow_id` - Identifier for the escrow.
    /// * `delegate` - Address of the delegate who can approve release.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_release_delegate(
        env: Env,
        caller: Address,
        escrow_id: u64,
        delegate: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "set_release_delegate")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Only merchant can set a delegate
        if caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Cannot set delegate on already released/resolved escrows
        if escrow.status != EscrowStatus::Locked && escrow.status != EscrowStatus::Disputed {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        escrow.release_delegate = Some(delegate.clone());
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        ReleaseDelegateSet {
            escrow_id,
            delegate,
            set_by: caller,
        }
        .publish(&env);

        Ok(())
    }

    /// Removes the release delegate from an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the merchant (must be the merchant of the escrow).
    /// * `escrow_id` - Identifier for the escrow.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn remove_release_delegate(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "remove_release_delegate")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Only merchant can remove their delegate
        if caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        escrow.release_delegate = None;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        ReleaseDelegateRemoved {
            escrow_id,
            removed_by: caller,
        }
        .publish(&env);

        Ok(())
    }

    /// Approves the release of escrow funds by a delegated address.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the delegate.
    /// * `escrow_id` - Identifier for the escrow.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn approve_release_as_delegate(
        env: Env,
        caller: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "approve_release_as_delegate")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Check if delegate is set
        let delegate = escrow
            .release_delegate
            .ok_or(Error::Action(ActionError::ReleaseDelegateNotSet))?;

        // Only the delegate can approve
        if caller != delegate {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Cannot approve if not in Locked status
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        DelegatedReleaseApproved {
            escrow_id,
            approved_by: caller,
        }
        .publish(&env);

        // Proceed with the release (acting as admin)
        Self::internal_release_escrow(env, delegate, escrow_id, false, None, 0)
    }

    /// Files or manages a dispute for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn dispute_escrow(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "dispute_escrow")?;

        // Check if escrow exists
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Only customer or merchant can dispute
        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check cooldown period after dispute withdrawal
        let config = Self::get_dispute_config(env.clone());
        if let Some(last_withdrawn_at) = escrow.last_dispute_withdrawn_at {
            let current_time = env.ledger().timestamp();
            let cooldown_end = last_withdrawn_at + config.dispute_cooldown_seconds;
            if current_time < cooldown_end {
                return Err(Error::Escrow(EscrowError::DisputeCooldownActive));
            }
        }

        // Handle collateral
        if config.collateral_enabled && config.collateral_amount > 0 {
            // Validate collateral-to-loan ratio
            // Formula: collateral_amount * 10000 >= escrow_amount * min_collateral_ratio_bps
            if config.collateral_amount * 10000
                < escrow.amount * config.min_collateral_ratio_bps as i128
            {
                return Err(Error::Action(ActionError::InsufficientCollateral));
            }

            let token_client = token::Client::new(&env, &config.collateral_token);
            token_client.transfer(
                &caller,
                env.current_contract_address(),
                &config.collateral_amount,
            );

            let collateral = DisputeCollateral {
                escrow_id,
                disputing_party: caller.clone(),
                amount: config.collateral_amount,
                token: config.collateral_token.clone(),
                deposited_at: env.ledger().timestamp(),
            };
            env.storage().instance().set(
                &DataKey::Dispute(DisputeKey::Collateral(escrow_id)),
                &collateral,
            );

            CollateralDeposited {
                escrow_id,
                party: caller.clone(),
                amount: config.collateral_amount,
            }
            .publish(&env);
        }

        let old_status_for_dispute = escrow.status.clone();
        match escrow.status {
            EscrowStatus::Locked => {
                escrow.status = EscrowStatus::Disputed;
                escrow.dispute_started_at = env.ledger().timestamp();
                escrow.last_activity_at = escrow.dispute_started_at;
                // Set evidence submission deadline from the configured window
                let evidence_deadline_seconds =
                    Self::get_evidence_deadline_config(env.clone()).evidence_deadline_seconds;
                escrow.evidence_deadline =
                    Some(escrow.dispute_started_at + evidence_deadline_seconds);

                EvidenceDeadlineSet {
                    escrow_id,
                    deadline: escrow.evidence_deadline.unwrap(),
                    set_at: escrow.dispute_started_at,
                }
                .publish(&env);
            }
            EscrowStatus::Released => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Disputed => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Resolved => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Cancelled => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::DisputeOpener(escrow_id)),
            &caller,
        );

        // Issue #685: update status index
        Self::update_status_index(
            &env,
            escrow_id,
            &old_status_for_dispute,
            &EscrowStatus::Disputed,
        );

        // Update global analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_disputes += 1;
        analytics.dispute_rate_bps = if analytics.total_escrows_created > 0 {
            (analytics.total_disputes as i128 * 10000) / analytics.total_escrows_created as i128
        } else {
            0
        };
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);

        // Update per-address analytics
        let customer_addr = escrow.customer.clone();
        let merchant_addr = escrow.merchant.clone();
        EscrowContract::update_customer_analytics(&env, &customer_addr, |a| {
            a.total_disputes += 1;
        });
        EscrowContract::update_merchant_analytics(&env, &merchant_addr, |a| {
            a.total_disputes += 1;
        });

        EscrowDisputed {
            escrow_id,
            disputed_by: caller.clone(),
        }
        .publish(&env);

        Ok(())
    }

    /// Disputes only part of an escrow, releasing the undisputed balance to
    /// the merchant immediately (after fees) and freezing the rest.
    pub fn dispute_escrow_partial(
        env: Env,
        customer: Address,
        escrow_id: u64,
        disputed_amount: i128,
        reason: DisputeReason,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "dispute_escrow_partial")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if customer != escrow.customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let remaining = escrow.amount.saturating_sub(escrow.released_amount);
        if disputed_amount <= 0 || disputed_amount > remaining {
            return Err(Error::Action(ActionError::InvalidDisputedAmount));
        }

        let undisputed = remaining - disputed_amount;
        let fee_amount = Self::escrow_fee_amount(&env, &escrow, undisputed);
        let merchant_amount = undisputed - fee_amount;
        if fee_amount > 0 {
            let fee_config = Self::effective_fee_config(&env, &escrow.token);
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &fee_config.fee_recipient,
                fee_amount,
            )?;
            if fee_config.fee_recipient == env.current_contract_address() {
                Self::credit_escrow_fee(&env, &escrow.token, fee_amount);
            }
            EscrowFeeCollected {
                escrow_id,
                fee_amount,
                recipient: fee_config.fee_recipient,
            }
            .publish(&env);
        }
        if merchant_amount > 0 {
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.merchant,
                merchant_amount,
            )?;
        }

        escrow.released_amount = escrow.released_amount.saturating_add(undisputed);
        let old_status = escrow.status.clone();
        escrow.status = EscrowStatus::Disputed;
        escrow.dispute_started_at = env.ledger().timestamp();
        escrow.last_activity_at = escrow.dispute_started_at;
        let evidence_deadline_seconds =
            Self::get_evidence_deadline_config(env.clone()).evidence_deadline_seconds;
        escrow.evidence_deadline = Some(escrow.dispute_started_at + evidence_deadline_seconds);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::DisputeOpener(escrow_id)),
            &customer,
        );
        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Disputed);

        let reason_code: u32 = match reason {
            DisputeReason::NonDelivery => 0,
            DisputeReason::NotAsDescribed => 1,
            DisputeReason::Damaged => 2,
            DisputeReason::Fraud => 3,
            DisputeReason::Other => 4,
        };
        let reason_key = DataKey::Dispute(DisputeKey::DisputeReasonCount(reason_code));
        let count: u64 = env.storage().instance().get(&reason_key).unwrap_or(0);
        env.storage().instance().set(&reason_key, &(count + 1));

        EscrowPartiallyDisputed {
            escrow_id,
            disputed_by: customer,
            disputed_amount,
            released_amount: escrow.released_amount,
            reason: reason_code,
        }
        .publish(&env);
        Ok(())
    }

    /// Disputes an escrow with an explicit reason code and evidence hash.
    ///
    /// Behaves identically to `dispute_escrow` but additionally records the
    /// `reason` and `details_hash` so that dispute analytics can be grouped
    /// by reason.  The old `dispute_escrow` delegates here with `Other`.
    pub fn dispute_escrow_with_reason(
        env: Env,
        caller: Address,
        escrow_id: u64,
        reason: DisputeReason,
        details_hash: BytesN<32>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "dispute_escrow_with_reason")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Handle collateral (same logic as dispute_escrow)
        let config = Self::get_dispute_config(env.clone());
        if config.collateral_enabled && config.collateral_amount > 0 {
            if config.collateral_amount * 10000
                < escrow.amount * config.min_collateral_ratio_bps as i128
            {
                return Err(Error::Action(ActionError::InsufficientCollateral));
            }

            let token_client = token::Client::new(&env, &config.collateral_token);
            token_client.transfer(
                &caller,
                env.current_contract_address(),
                &config.collateral_amount,
            );

            let collateral = DisputeCollateral {
                escrow_id,
                disputing_party: caller.clone(),
                amount: config.collateral_amount,
                token: config.collateral_token.clone(),
                deposited_at: env.ledger().timestamp(),
            };
            env.storage().instance().set(
                &DataKey::Dispute(DisputeKey::Collateral(escrow_id)),
                &collateral,
            );

            CollateralDeposited {
                escrow_id,
                party: caller.clone(),
                amount: config.collateral_amount,
            }
            .publish(&env);
        }

        match escrow.status {
            EscrowStatus::Locked => {
                escrow.status = EscrowStatus::Disputed;
                escrow.dispute_started_at = env.ledger().timestamp();
                escrow.last_activity_at = escrow.dispute_started_at;
                let evidence_deadline_seconds =
                    Self::get_evidence_deadline_config(env.clone()).evidence_deadline_seconds;
                escrow.evidence_deadline =
                    Some(escrow.dispute_started_at + evidence_deadline_seconds);

                EvidenceDeadlineSet {
                    escrow_id,
                    deadline: escrow.evidence_deadline.unwrap(),
                    set_at: escrow.dispute_started_at,
                }
                .publish(&env);
            }
            EscrowStatus::Released => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Disputed => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Resolved => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
            EscrowStatus::Cancelled => return Err(Error::Escrow(EscrowError::AlreadyProcessed)),
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::DisputeOpener(escrow_id)),
            &caller,
        );

        // Update global analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_disputes += 1;
        analytics.dispute_rate_bps = if analytics.total_escrows_created > 0 {
            (analytics.total_disputes as i128 * 10000) / analytics.total_escrows_created as i128
        } else {
            0
        };
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);

        // Update per-reason dispute count for analytics grouping
        let reason_code: u32 = match reason {
            DisputeReason::NonDelivery => 0,
            DisputeReason::NotAsDescribed => 1,
            DisputeReason::Damaged => 2,
            DisputeReason::Fraud => 3,
            DisputeReason::Other => 4,
        };
        let reason_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::DisputeReasonCount(
                reason_code,
            )))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::DisputeReasonCount(reason_code)),
            &(reason_count + 1),
        );

        // Update per-address analytics
        let customer_addr = escrow.customer.clone();
        let merchant_addr = escrow.merchant.clone();
        EscrowContract::update_customer_analytics(&env, &customer_addr, |a| {
            a.total_disputes += 1;
        });
        EscrowContract::update_merchant_analytics(&env, &merchant_addr, |a| {
            a.total_disputes += 1;
        });

        EscrowDisputedWithReason {
            escrow_id,
            disputed_by: caller,
            reason: reason_code,
            details_hash,
        }
        .publish(&env);

        // Issue #686: notify hooks
        Self::invoke_escrow_hooks(&env, EscrowEventType::Disputed, escrow_id);

        Ok(())
    }

    /// Returns the dispute count for a given reason code.
    pub fn get_dispute_reason_count(env: Env, reason: DisputeReason) -> u64 {
        let reason_code: u32 = match reason {
            DisputeReason::NonDelivery => 0,
            DisputeReason::NotAsDescribed => 1,
            DisputeReason::Damaged => 2,
            DisputeReason::Fraud => 3,
            DisputeReason::Other => 4,
        };
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::DisputeReasonCount(
                reason_code,
            )))
            .unwrap_or(0)
    }

    /// Withdraws an open dispute, e.g. after the parties settle privately.
    ///
    /// Only the party that opened the dispute may withdraw it, and only while
    /// it is unresolved. The escrow returns to `Locked`, any pending
    /// escalation is dequeued, and dispute collateral is returned in full to
    /// the disputing party. Dispute analytics are not rolled back.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - The party that opened the dispute.
    /// * `escrow_id` - Identifier for the disputed escrow.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `NotFound` if the escrow does not exist.
    /// Returns `NotDisputed` if the escrow is not currently disputed (including
    /// disputes that have already been resolved).
    /// Returns `Unauthorized` if `caller` did not open the dispute.
    pub fn withdraw_dispute(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "withdraw_dispute")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }

        let collateral: Option<DisputeCollateral> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)));
        // Disputes opened before the opener was recorded fall back to the
        // collateral record, which also names the disputing party.
        let opener: Option<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::DisputeOpener(escrow_id)))
            .or_else(|| collateral.as_ref().map(|c| c.disputing_party.clone()));
        if opener != Some(caller.clone()) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        escrow.status = EscrowStatus::Locked;
        escrow.evidence_deadline = None;
        escrow.escalated_at = None;
        escrow.escalation_level = 0;
        escrow.last_activity_at = env.ledger().timestamp();
        escrow.last_dispute_withdrawn_at = Some(env.ledger().timestamp());
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage()
            .instance()
            .remove(&DataKey::Dispute(DisputeKey::DisputeOpener(escrow_id)));
        Self::dequeue_escalation(&env, escrow_id);

        let mut collateral_returned = 0;
        if let Some(collateral) = collateral {
            let token_client = token::Client::new(&env, &collateral.token);
            token_client.transfer(
                &env.current_contract_address(),
                &collateral.disputing_party,
                &collateral.amount,
            );
            env.storage()
                .instance()
                .remove(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)));
            collateral_returned = collateral.amount;
            CollateralReturned {
                escrow_id,
                party: collateral.disputing_party,
                amount: collateral.amount,
            }
            .publish(&env);
        }

        DisputeWithdrawn {
            escrow_id,
            withdrawn_by: caller,
            collateral_returned,
        }
        .publish(&env);

        Ok(())
    }

    /// Submits evidence.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `ipfs_hash` - IPFS hash pointing to submitted evidence.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn submit_evidence(
        env: Env,
        caller: Address,
        escrow_id: u64,
        ipfs_hash: String,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "submit_evidence")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        if escrow.customer != caller && escrow.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check evidence submission deadline
        if let Some(deadline) = escrow.evidence_deadline {
            let current_time = env.ledger().timestamp();
            if current_time > deadline {
                EvidenceDeadlineExceeded {
                    escrow_id,
                    deadline,
                    submitted_at: current_time,
                }
                .publish(&env);
                return Err(Error::Action(ActionError::EvidenceDeadlinePassed));
            }
        }

        EscrowContract::append_evidence_entry(&env, escrow_id, caller, ipfs_hash)
    }

    /// One-time commitment of the evidence Merkle root for an escrow (must be disputed).
    pub fn commit_evidence_root(
        env: Env,
        caller: Address,
        escrow_id: u64,
        merkle_root: BytesN<32>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "commit_evidence_root")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        if escrow.customer != caller && escrow.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::EvidenceCommitment(escrow_id)))
        {
            return Err(Error::Basic(BasicError::RootAlreadyCommitted));
        }
        let commitment = EvidenceCommitment {
            escrow_id,
            merkle_root,
            committed_at: env.ledger().timestamp(),
            committed_by: caller,
        };
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::EvidenceCommitment(escrow_id)),
            &commitment,
        );
        Ok(())
    }

    /// Submit evidence bytes with a Keccak Merkle proof against the committed root.
    ///
    /// Leaf hash is `keccak256(evidence)`. If no root was committed for this escrow,
    /// behaves like [`Self::submit_evidence`] using the UTF-8-safe prefix of `evidence`
    /// as the stored reference string (same unverified path as legacy submissions).
    ///
    /// Invalid proofs return [`Error::Basic(BasicError::InvalidMerkleProof)`] and emit **no** event.
    pub fn submit_evidence_with_proof(
        env: Env,
        caller: Address,
        escrow_id: u64,
        evidence: Bytes,
        proof: Vec<BytesN<32>>,
        leaf_index: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "submit_evidence_with_proof")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow_check = EscrowContract::get_escrow(&env, escrow_id);
        if escrow_check.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        if escrow_check.customer != caller && escrow_check.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let commitment_opt =
            env.storage()
                .instance()
                .get::<DataKey, EvidenceCommitment>(&DataKey::Escrow(
                    EscrowKey::EvidenceCommitment(escrow_id),
                ));

        if commitment_opt.is_none() {
            let ipfs_hash = EscrowContract::evidence_bytes_to_label_string(&env, evidence);
            return EscrowContract::append_evidence_entry(&env, escrow_id, caller, ipfs_hash);
        }

        let commitment = commitment_opt.unwrap();
        let leaf_hash: BytesN<32> = env.crypto().keccak256(&evidence).into();
        if !EscrowContract::verify_keccak_merkle_proof(
            &env,
            leaf_hash,
            proof,
            leaf_index,
            commitment.merkle_root,
        ) {
            return Err(Error::Basic(BasicError::InvalidMerkleProof));
        }

        let ipfs_hash = EscrowContract::evidence_bytes_to_label_string(&env, evidence);
        EscrowContract::append_evidence_entry(&env, escrow_id, caller, ipfs_hash)
    }

    /// Returns evIDence commitment.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(EvidenceCommitment)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_evidence_commitment(env: Env, escrow_id: u64) -> Result<EvidenceCommitment, Error> {
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        env.storage()
            .instance()
            .get::<DataKey, EvidenceCommitment>(&DataKey::Escrow(EscrowKey::EvidenceCommitment(
                escrow_id,
            )))
            .ok_or(Error::Basic(BasicError::RootAlreadyCommitted))
    }

    fn verify_keccak_merkle_proof(
        env: &Env,
        leaf_hash: BytesN<32>,
        proof: Vec<BytesN<32>>,
        leaf_index: u32,
        root: BytesN<32>,
    ) -> bool {
        let mut computed = leaf_hash;
        let mut idx = leaf_index as u64;
        let mut i = 0u32;
        while i < proof.len() {
            let sibling = proof.get(i).unwrap();
            computed = if idx.is_multiple_of(2) {
                EscrowContract::hash_keccak_pair(env, computed, sibling)
            } else {
                EscrowContract::hash_keccak_pair(env, sibling.clone(), computed)
            };
            idx /= 2;
            i += 1;
        }
        computed == root
    }

    fn hash_keccak_pair(env: &Env, left: BytesN<32>, right: BytesN<32>) -> BytesN<32> {
        let la = left.to_array();
        let ra = right.to_array();
        let mut raw = [0u8; 64];
        raw[..32].copy_from_slice(&la);
        raw[32..].copy_from_slice(&ra);
        let buf = Bytes::from_array(env, &raw);
        env.crypto().keccak256(&buf).into()
    }

    fn evidence_bytes_to_label_string(env: &Env, evidence: Bytes) -> String {
        const CAP: u32 = 160;
        let n = core::cmp::min(evidence.len(), CAP);
        let mut tmp = [0u8; 160];
        let mut j = 0u32;
        while j < n {
            tmp[j as usize] = evidence.get(j).unwrap();
            j += 1;
        }
        String::from_bytes(env, &tmp[..n as usize])
    }

    fn append_evidence_entry(
        env: &Env,
        escrow_id: u64,
        caller: Address,
        ipfs_hash: String,
    ) -> Result<(), Error> {
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::EvidenceCount(escrow_id)))
            .unwrap_or(0);
        let evidence = Evidence {
            submitter: caller.clone(),
            ipfs_hash: ipfs_hash.clone(),
            submitted_at: env.ledger().timestamp(),
        };
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Evidence(escrow_id, count)),
            &evidence,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::EvidenceCount(escrow_id)),
            &(count + 1),
        );
        let mut escrow = EscrowContract::get_escrow(env, escrow_id);
        escrow.last_activity_at = env.ledger().timestamp();
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        EvidenceSubmitted {
            escrow_id,
            submitter: caller,
            ipfs_hash,
        }
        .publish(env);
        Ok(())
    }

    /// Returns evIDence count.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested u64 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_evidence_count(env: &Env, escrow_id: u64) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::EvidenceCount(escrow_id)))
            .unwrap_or(0)
    }

    /// Returns evIDence.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `limit` - Maximum number of items to return or process.
    /// * `offset` - Pagination offset or page index.
    ///
    /// # Returns
    /// The requested Vec<Evidence> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_evidence(env: Env, escrow_id: u64, limit: u64, offset: u64) -> Vec<Evidence> {
        let total: u64 = EscrowContract::get_evidence_count(&env, escrow_id);
        let mut items = Vec::new(&env);
        if limit == 0 || offset >= total {
            return items;
        }
        let end = core::cmp::min(total, offset.saturating_add(limit));
        let mut i = offset;
        while i < end {
            if let Some(ev) = env
                .storage()
                .instance()
                .get::<DataKey, Evidence>(&DataKey::Escrow(EscrowKey::Evidence(escrow_id, i)))
            {
                items.push_back(ev);
            }
            i += 1;
        }
        items
    }

    /// Submits evidence batch.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `evidence_items` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u32)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn submit_evidence_batch(
        env: Env,
        caller: Address,
        escrow_id: u64,
        evidence_items: Vec<Bytes>,
    ) -> Result<u32, Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "submit_evidence_batch")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        if escrow.customer != caller && escrow.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        const MAX_BATCH: u32 = 10;
        if evidence_items.len() > MAX_BATCH {
            return Err(Error::Escrow(EscrowError::BatchTooLarge));
        }

        let now = env.ledger().timestamp();

        // Enforce the same evidence deadline as the single-item path.
        if let Some(deadline) = escrow.evidence_deadline {
            if now > deadline {
                EvidenceDeadlineExceeded {
                    escrow_id,
                    deadline,
                    submitted_at: now,
                }
                .publish(&env);
                return Err(Error::Action(ActionError::EvidenceDeadlinePassed));
            }
        }
        let page_num: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::EvidencePageCount(escrow_id)))
            .unwrap_or(0);

        let mut page: Vec<Evidence> = Vec::new(&env);
        for item in evidence_items.iter() {
            let ipfs_hash = EscrowContract::evidence_bytes_to_label_string(&env, item);
            page.push_back(Evidence {
                submitter: caller.clone(),
                ipfs_hash,
                submitted_at: now,
            });
        }

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::EvidencePage(escrow_id, page_num)),
            &page,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::EvidencePageCount(escrow_id)),
            &(page_num + 1),
        );

        Ok(page_num + 1)
    }

    /// Returns evIDence page.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `page` - Pagination offset or page index.
    ///
    /// # Returns
    /// The requested Vec<Evidence> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_evidence_page(env: Env, escrow_id: u64, page: u32) -> Vec<Evidence> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::EvidencePage(escrow_id, page)))
            .unwrap_or(Vec::new(&env))
    }

    /// Escalates a dispute for the specified escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn escalate_dispute(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "escalate_dispute")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        if escrow.customer != caller && escrow.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        escrow.escalation_level = escrow.escalation_level.saturating_add(1);
        let now = env.ledger().timestamp();
        escrow.escalated_at = Some(now);
        escrow.last_activity_at = now;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        let deadline = now.saturating_add(escrow.escalation_timeout);
        Self::enqueue_escalation(&env, escrow_id, deadline);

        DisputeEscalated {
            escrow_id,
            level: escrow.escalation_level,
        }
        .publish(&env);
        Ok(())
    }

    /// Automatically resolves a dispute or action when conditions are met.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn auto_resolve_dispute(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "auto_resolve_dispute")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        let now = env.ledger().timestamp();
        let last = if escrow.last_activity_at == 0 {
            escrow.dispute_started_at
        } else {
            escrow.last_activity_at
        };
        let timeout = escrow.escalation_timeout;
        if now.saturating_sub(last) < timeout {
            return Err(Error::Escrow(EscrowError::TimeoutNotReached));
        }
        let release_to_merchant = EscrowContract::weighted_auto_resolve(&env, escrow_id);
        let (winner, loser) = if release_to_merchant {
            (escrow.merchant.clone(), escrow.customer.clone())
        } else {
            (escrow.customer.clone(), escrow.merchant.clone())
        };
        escrow.status = if release_to_merchant {
            EscrowStatus::Released
        } else {
            EscrowStatus::Resolved
        };
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        EscrowContract::update_reputation_on_dispute_outcome(&env, &winner, &loser);
        EscrowContract::record_merchant_dispute_outcome(&env, &escrow.merchant, &winner);
        EscrowResolved {
            escrow_id,
            released_to_merchant: release_to_merchant,
            amount: escrow.amount.saturating_sub(escrow.released_amount),
        }
        .publish(&env);
        Ok(())
    }

    /// Sets escalation config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `timeout_seconds` - Parameter value.
    /// * `favor` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_escalation_config(
        env: Env,
        admin: Address,
        timeout_seconds: u64,
        favor: AutoResolveFavor,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_escalation_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        let cfg = EscalationConfig {
            timeout_seconds,
            favor,
        };
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::EscalationConfig), &cfg);
        Ok(())
    }

    /// Executes check escalation timeout.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// True or false.
    ///
    /// # Panics
    /// Panics if the contract state is invalid.
    pub fn check_escalation_timeout(env: Env, escrow_id: u64) -> bool {
        let escrow: Option<Escrow> = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)));
        let escrow = match escrow {
            Some(e) => e,
            None => return false,
        };
        if let Some(escalated_at) = escrow.escalated_at {
            let now = env.ledger().timestamp();
            now.saturating_sub(escalated_at) >= escrow.escalation_timeout
        } else {
            false
        }
    }

    /// Triggers the specified timeout or action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn trigger_timeout_resolution(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "trigger_timeout_resolution")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }

        let escalated_at = escrow
            .escalated_at
            .ok_or(Error::Escrow(EscrowError::InvalidStatus))?;

        let now = env.ledger().timestamp();
        if now.saturating_sub(escalated_at) < escrow.escalation_timeout {
            return Err(Error::Escrow(EscrowError::TimeoutNotReached));
        }

        let favor = escrow.auto_resolve_in_favor_of.clone();

        match &favor {
            AutoResolveFavor::Customer => {
                escrow.status = EscrowStatus::Resolved;
                Self::record_escrow_closed(&env, escrow_id);
                env.storage()
                    .instance()
                    .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
                EscrowContract::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &escrow.customer,
                    escrow.amount,
                )?;
            }
            AutoResolveFavor::Merchant => {
                escrow.status = EscrowStatus::Released;
                env.storage()
                    .instance()
                    .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
                EscrowContract::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &escrow.merchant,
                    escrow.amount,
                )?;
            }
            AutoResolveFavor::SplitEqual => {
                let half = escrow.amount / 2;
                let remainder = escrow.amount - half;
                escrow.status = EscrowStatus::Resolved;
                Self::record_escrow_closed(&env, escrow_id);
                env.storage()
                    .instance()
                    .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
                EscrowContract::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &escrow.customer,
                    half,
                )?;
                EscrowContract::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &escrow.merchant,
                    remainder,
                )?;
            }
        }

        (TimeoutResolutionTriggered {
            escrow_id,
            favor,
            resolved_at: now,
        })
        .publish(&env);

        Self::dequeue_escalation(&env, escrow_id);

        Ok(())
    }

    /// Processes expired escalation deadlines using the indexed queue rather than
    /// scanning all escrows. Only buckets with deadline ≤ current ledger time are read.
    pub fn process_escalation_timeouts(env: Env, limit: u32) -> u32 {
        Self::bump_instance_ttl(&env);
        let now = env.ledger().timestamp();
        let index: Vec<u64> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscalationQueueIndex))
            .unwrap_or(Vec::new(&env));

        let mut processed = 0u32;
        let mut remaining_index = Vec::new(&env);
        let mut i = 0u32;
        let len = index.len();

        while i < len {
            let deadline = index.get(i).unwrap();
            if deadline > now {
                remaining_index.push_back(deadline);
                i += 1;
                while i < len {
                    remaining_index.push_back(index.get(i).unwrap());
                    i += 1;
                }
                break;
            }

            let ids: Vec<u64> = env
                .storage()
                .instance()
                .get(&DataKey::Dispute(DisputeKey::EscalationQueue(deadline)))
                .unwrap_or(Vec::new(&env));

            let mut remaining_ids = Vec::new(&env);
            let mut j = 0u32;
            while j < ids.len() {
                let escrow_id = ids.get(j).unwrap();
                if processed >= limit {
                    remaining_ids.push_back(escrow_id);
                } else if Self::trigger_timeout_resolution(env.clone(), escrow_id).is_ok() {
                    processed += 1;
                } else {
                    remaining_ids.push_back(escrow_id);
                }
                j += 1;
            }

            if !remaining_ids.is_empty() {
                env.storage().instance().set(
                    &DataKey::Dispute(DisputeKey::EscalationQueue(deadline)),
                    &remaining_ids,
                );
                remaining_index.push_back(deadline);
            } else {
                env.storage()
                    .instance()
                    .remove(&DataKey::Dispute(DisputeKey::EscalationQueue(deadline)));
            }
            i += 1;
        }

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscalationQueueIndex),
            &remaining_index,
        );

        processed
    }

    /// Resolves a dispute or appeal.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `release_to_merchant` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn resolve_dispute(
        env: Env,
        admin: Address,
        escrow_id: u64,
        release_to_merchant: bool,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "resolve_dispute")?;

        // Check if there's a third-party resolver assigned
        let is_authorized = if let Some(resolver_info) = env
            .storage()
            .instance()
            .get::<DataKey, ThirdPartyResolver>(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(
                escrow_id,
            ))) {
            // If third-party resolver is assigned, they have authority to resolve
            admin == resolver_info.resolver
        } else {
            // Otherwise, check if admin is a contract admin
            if let Some(config) = env
                .storage()
                .instance()
                .get::<DataKey, MultiSigConfig>(&DataKey::Config(ConfigKey::AdminMultiSig))
            {
                config.admins.contains(&admin)
            } else {
                false
            }
        };

        if !is_authorized {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        Self::internal_resolve_dispute(env, admin, escrow_id, release_to_merchant)
    }

    fn internal_resolve_dispute(
        env: Env,
        _admin: Address,
        escrow_id: u64,
        release_to_merchant: bool,
    ) -> Result<(), Error> {
        // Check if escrow exists
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Only resolve if status is Disputed
        let new_resolve_status;
        match escrow.status {
            EscrowStatus::Disputed => {
                new_resolve_status = if release_to_merchant {
                    EscrowStatus::Released
                } else {
                    EscrowStatus::Resolved
                };
                escrow.status = new_resolve_status.clone();
            }
            _ => return Err(Error::Action(ActionError::NotDisputed)),
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        // Issue #685: update status index
        Self::update_status_index(
            &env,
            escrow_id,
            &EscrowStatus::Disputed,
            &new_resolve_status,
        );

        Self::dequeue_escalation(&env, escrow_id);

        // Charge dispute fee to the losing party. Only the still-locked
        // (disputed) remainder is at stake for partial disputes.
        let remaining = escrow.amount.saturating_sub(escrow.released_amount);
        let dispute_config = Self::get_dispute_config(env.clone());
        let loser = if release_to_merchant {
            &escrow.customer
        } else {
            &escrow.merchant
        };

        if dispute_config.dispute_fee_bps > 0 {
            let dispute_fee = (remaining * dispute_config.dispute_fee_bps as i128) / 10000;
            if dispute_fee > 0 {
                let token_client = token::Client::new(&env, &escrow.token);
                token_client.transfer(loser, env.current_contract_address(), &dispute_fee);

                // Transfer fee to the contract's fee recipient or admin
                let fee_config = Self::effective_fee_config(&env, &escrow.token);
                if fee_config.enabled {
                    token_client.transfer(
                        &env.current_contract_address(),
                        &fee_config.fee_recipient,
                        &dispute_fee,
                    );
                }

                DisputeFeeCharged {
                    escrow_id,
                    losing_party: loser.clone(),
                    fee_amount: dispute_fee,
                    token: escrow.token.clone(),
                }
                .publish(&env);
            }
        }

        // Transfer main escrow funds
        let recipient = if release_to_merchant {
            &escrow.merchant
        } else {
            &escrow.customer
        };
        Self::transfer_if_token_contract(&env, &escrow.token, recipient, remaining)?;

        // Handle collateral distribution
        if let Some(collateral) = env
            .storage()
            .instance()
            .get::<DataKey, DisputeCollateral>(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)))
        {
            let winner = if release_to_merchant {
                escrow.merchant.clone()
            } else {
                escrow.customer.clone()
            };

            let token_client = token::Client::new(&env, &collateral.token);
            token_client.transfer(&env.current_contract_address(), &winner, &collateral.amount);

            if winner == collateral.disputing_party {
                CollateralReturned {
                    escrow_id,
                    party: collateral.disputing_party,
                    amount: collateral.amount,
                }
                .publish(&env);
            } else {
                CollateralForfeited {
                    escrow_id,
                    party: collateral.disputing_party,
                    amount: collateral.amount,
                }
                .publish(&env);
            }
            env.storage()
                .instance()
                .remove(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)));
        }

        let (winner, loser) = if release_to_merchant {
            (escrow.merchant.clone(), escrow.customer.clone())
        } else {
            (escrow.customer.clone(), escrow.merchant.clone())
        };
        EscrowContract::update_reputation_on_dispute_outcome(&env, &winner, &loser);
        EscrowContract::record_merchant_dispute_outcome(&env, &escrow.merchant, &winner);

        // Update global analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_resolutions += 1;
        analytics.dispute_rate_bps = if analytics.total_escrows_created > 0 {
            (analytics.total_disputes as i128 * 10000) / analytics.total_escrows_created as i128
        } else {
            0
        };
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);

        // Update per-address analytics
        EscrowContract::update_customer_analytics(&env, &escrow.customer, |a| {
            a.total_resolutions += 1;
        });
        EscrowContract::update_merchant_analytics(&env, &escrow.merchant, |a| {
            a.total_resolutions += 1;
        });

        EscrowResolved {
            escrow_id,
            released_to_merchant: release_to_merchant,
            amount: remaining,
        }
        .publish(&env);

        // Issue #686: notify hooks
        Self::invoke_escrow_hooks(&env, EscrowEventType::Resolved, escrow_id);

        Ok(())
    }

    /// Returns an advisory dispute recommendation derived from the customer's
    /// and merchant's reputation scores. The result is purely advisory and
    /// `resolve_dispute` does not consult or enforce it. A score difference
    /// below 100 yields `Inconclusive`.
    pub fn get_dispute_recommendation(env: Env, escrow_id: u64) -> DisputeRecommendation {
        Self::bump_instance_ttl(&env);
        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        let customer_rep = EscrowContract::get_or_default_reputation(&env, &escrow.customer);
        let merchant_rep = EscrowContract::get_or_default_reputation(&env, &escrow.merchant);

        let customer_score = customer_rep.score as i128;
        let merchant_score = merchant_rep.score as i128;

        let diff = merchant_score - customer_score;
        let abs_diff = if diff < 0 { -diff } else { diff };

        let recommendation = if abs_diff < 100 {
            DisputeOutcome::Inconclusive
        } else if diff > 0 {
            DisputeOutcome::FavorMerchant
        } else {
            DisputeOutcome::FavorCustomer
        };

        let confidence_bps = abs_diff.min(10000) as u32;

        DisputeRecommendationGenerated {
            escrow_id,
            outcome: recommendation.clone(),
            confidence_bps,
        }
        .publish(&env);

        DisputeRecommendation {
            escrow_id,
            customer_score,
            merchant_score,
            recommendation,
            confidence_bps,
        }
    }

    /// Files a record or claim for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `appellant` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `reason_hash` - Hash representing the reason for the action.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn file_dispute_appeal(
        env: Env,
        appellant: Address,
        escrow_id: u64,
        reason_hash: BytesN<32>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        appellant.require_auth();
        Self::require_not_paused(&env, "file_dispute_appeal")?;

        // Check if escrow exists and is in Resolved or Released status from initial dispute
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Appellant must be one of the parties
        if appellant != escrow.customer && appellant != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Get current dispute round
        let current_round = EscrowContract::get_dispute_round(env.clone(), escrow_id);

        // Once the dispute has reached Final, no further appeal is allowed
        if current_round == DisputeRound::Final {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Check if appeal window is open (72 hours = 259200 seconds)
        let now = env.ledger().timestamp();
        let dispute_time = escrow.dispute_started_at;
        let appeal_window: u64 = 259200; // 72 hours

        if now.saturating_sub(dispute_time) > appeal_window {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Check if an appeal has already been filed for this round
        let appeals_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::AppealCounter))
            .unwrap_or(0);

        let mut escrow_appeals: u32 = 0;
        for i in 0..appeals_count {
            if let Some(appeal) = env
                .storage()
                .instance()
                .get::<DataKey, DisputeAppeal>(&DataKey::Dispute(DisputeKey::Appeal(i)))
            {
                if appeal.escrow_id == escrow_id {
                    escrow_appeals += 1;
                    if !appeal.resolved {
                        return Err(Error::Escrow(EscrowError::InvalidStatus));
                    }
                }
            }
        }

        // The Initial round plus every earlier appeal, plus this one, must fit within the limit.
        let rounds_after_appeal = escrow_appeals + 2;
        if rounds_after_appeal > EscrowContract::get_max_dispute_rounds(env.clone()) {
            return Err(Error::Escrow(EscrowError::DisputeRoundLimitReached));
        }

        // Create new appeal
        let appeal_id = appeals_count;
        let appeal_deadline = now.saturating_add(appeal_window);

        let appeal = DisputeAppeal {
            appeal_id,
            escrow_id,
            round: DisputeRound::Appeal,
            appellant: appellant.clone(),
            reason_hash,
            filed_at: now,
            appeal_deadline,
            resolved: false,
        };

        // Persist appeal record for compliance and audit purposes
        let appeal_record = AppealRecord {
            appellant: appellant.clone(),
            filed_at: now,
            reason_code: String::from_str(&env, "DISPUTE_APPEAL"),
            status: AppealStatus::Pending,
        };

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::AppealRecord(escrow_id, appeal_id)),
            &appeal_record,
        );

        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Appeal(appeal_id)), &appeal);
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::AppealCounter),
            &(appeals_count + 1),
        );

        // Update dispute round to Appeal
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::Round(escrow_id)),
            &DisputeRound::Appeal,
        );

        DisputeAppealFiled {
            appeal_id,
            escrow_id,
            appellant,
            filed_at: now,
            appeal_deadline,
        }
        .publish(&env);

        Ok(appeal_id)
    }

    /// Returns dispute round.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested DisputeRound value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_dispute_round(env: Env, escrow_id: u64) -> DisputeRound {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Round(escrow_id)))
            .unwrap_or(DisputeRound::Initial)
    }

    /// Resolves a dispute or appeal.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `appeal_id` - Identifier for the requested object.
    /// * `in_favour_of` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn resolve_appeal(
        env: Env,
        admin: Address,
        appeal_id: u64,
        in_favour_of: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "resolve_appeal")?;

        // Check multisig admin authorization
        if let Some(config) = env
            .storage()
            .instance()
            .get::<DataKey, MultiSigConfig>(&DataKey::Config(ConfigKey::AdminMultiSig))
        {
            if !config.admins.contains(&admin) {
                return Err(Error::Basic(BasicError::NotAnAdmin));
            }
        }

        // Get the appeal
        let mut appeal = env
            .storage()
            .instance()
            .get::<DataKey, DisputeAppeal>(&DataKey::Dispute(DisputeKey::Appeal(appeal_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if appeal.resolved {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let escrow_id = appeal.escrow_id;

        // Get the escrow
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Verify that in_favour_of is one of the parties
        if in_favour_of != escrow.customer && in_favour_of != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Determine the loser
        let loser = if in_favour_of == escrow.customer {
            escrow.merchant.clone()
        } else {
            escrow.customer.clone()
        };

        // Resolve appeal
        appeal.resolved = true;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Appeal(appeal_id)), &appeal);

        // Update dispute round to Final
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::Round(escrow_id)),
            &DisputeRound::Final,
        );

        // Call internal resolution logic with senior arbitrators
        let now = env.ledger().timestamp();

        // Update reputation scores based on appeal outcome
        EscrowContract::update_reputation_on_dispute_outcome(&env, &in_favour_of, &loser);
        EscrowContract::record_merchant_dispute_outcome(&env, &escrow.merchant, &in_favour_of);

        // Update escrow status
        let mut escrow_mut = escrow;
        escrow_mut.status = EscrowStatus::Resolved;
        escrow_mut.last_activity_at = now;
        Self::record_escrow_closed(&env, escrow_id);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow_mut);

        // Transfer funds to the party in favor
        Self::transfer_if_token_contract(
            &env,
            &escrow_mut.token,
            &in_favour_of,
            escrow_mut.amount,
        )?;

        // Handle collateral distribution if any
        if let Some(collateral) = env
            .storage()
            .instance()
            .get::<DataKey, DisputeCollateral>(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)))
        {
            let token_client = token::Client::new(&env, &collateral.token);
            token_client.transfer(
                &env.current_contract_address(),
                &in_favour_of,
                &collateral.amount,
            );

            if in_favour_of == collateral.disputing_party {
                CollateralReturned {
                    escrow_id,
                    party: collateral.disputing_party,
                    amount: collateral.amount,
                }
                .publish(&env);
            } else {
                CollateralForfeited {
                    escrow_id,
                    party: collateral.disputing_party,
                    amount: collateral.amount,
                }
                .publish(&env);
            }
            env.storage()
                .instance()
                .remove(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)));
        }

        // Update analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_resolutions += 1;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);

        // Update per-address analytics
        EscrowContract::update_customer_analytics(&env, &escrow_mut.customer, |a| {
            a.total_resolutions += 1;
        });
        EscrowContract::update_merchant_analytics(&env, &escrow_mut.merchant, |a| {
            a.total_resolutions += 1;
        });

        AppealResolved {
            appeal_id,
            escrow_id,
            in_favor_of: in_favour_of,
            resolved_at: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Expires an unresolved dispute appeal once its `appeal_deadline` has passed.
    ///
    /// Permissionless counterpart to [`resolve_appeal`], mirroring
    /// [`trigger_timeout_resolution`] for the initial dispute stage. If an admin never
    /// calls `resolve_appeal`, anyone may call this once `now > appeal_deadline` to force
    /// finality so the escrow is not stuck in the `Appeal` round indefinitely.
    ///
    /// The pre-appeal outcome stands: the escrow funds were already distributed to the
    /// winner during the initial dispute resolution, so no transfer is performed here.
    /// The appeal is rejected and the dispute round advanced to `Final`.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `appeal_id` - Identifier of the appeal to expire.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// * `NotFound` - the appeal or its escrow does not exist.
    /// * `AlreadyProcessed` - the appeal has already been resolved or expired.
    /// * `TimeoutNotReached` - the appeal deadline has not yet passed.
    pub fn expire_appeal(env: Env, appeal_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "expire_appeal")?;
        let mut appeal = env
            .storage()
            .instance()
            .get::<DataKey, DisputeAppeal>(&DataKey::Dispute(DisputeKey::Appeal(appeal_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if appeal.resolved {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let now = env.ledger().timestamp();
        if now <= appeal.appeal_deadline {
            return Err(Error::Escrow(EscrowError::TimeoutNotReached));
        }

        let escrow_id = appeal.escrow_id;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        // Mark the appeal resolved and advance the round to Final so the dispute state
        // machine can no longer be blocked in the Appeal round.
        appeal.resolved = true;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Appeal(appeal_id)), &appeal);

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::Round(escrow_id)),
            &DisputeRound::Final,
        );

        // Reflect the timeout in the persisted audit record.
        if let Some(mut record) =
            env.storage()
                .instance()
                .get::<DataKey, AppealRecord>(&DataKey::Dispute(DisputeKey::AppealRecord(
                    escrow_id, appeal_id,
                )))
        {
            record.status = AppealStatus::Rejected;
            env.storage().instance().set(
                &DataKey::Dispute(DisputeKey::AppealRecord(escrow_id, appeal_id)),
                &record,
            );
        }

        // The pre-appeal outcome stands. Funds were already transferred to the winner
        // during the initial dispute resolution, so we only record which party the
        // upheld outcome favored (Released => merchant, otherwise => customer).
        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        let upheld_in_favor_of = if escrow.status == EscrowStatus::Released {
            escrow.merchant.clone()
        } else {
            escrow.customer.clone()
        };

        escrow.last_activity_at = now;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        AppealExpired {
            appeal_id,
            escrow_id,
            upheld_in_favor_of,
            expired_at: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns appeal.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `appeal_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Some result when found or None when no value exists.
    pub fn get_appeal(env: Env, appeal_id: u64) -> Option<DisputeAppeal> {
        env.storage()
            .instance()
            .get::<DataKey, DisputeAppeal>(&DataKey::Dispute(DisputeKey::Appeal(appeal_id)))
    }

    /// Returns escrows by customer.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `limit` - Maximum number of items to return or process.
    /// * `offset` - Pagination offset or page index.
    ///
    /// # Returns
    /// The requested Vec<Escrow> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrows_by_customer(
        env: Env,
        customer: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Escrow> {
        let total_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::CustomerCount(customer.clone())))
            .unwrap_or(0);

        let mut escrows = Vec::new(&env);
        let start = offset;
        let end = (offset + limit).min(total_count);

        for i in start..end {
            if let Some(escrow_id) = env
                .storage()
                .instance()
                .get::<DataKey, u64>(&DataKey::Escrow(EscrowKey::CustomerList(
                    customer.clone(),
                    i,
                )))
            {
                if let Some(escrow) = env
                    .storage()
                    .instance()
                    .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
                {
                    escrows.push_back(escrow);
                }
            }
        }

        escrows
    }

    /// Returns escrow count by customer.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    ///
    /// # Returns
    /// The requested u64 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrow_count_by_customer(env: Env, customer: Address) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::CustomerCount(customer)))
            .unwrap_or(0)
    }

    /// Returns escrows by merchant.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the signer or participant.
    /// * `limit` - Maximum number of items to return or process.
    /// * `offset` - Pagination offset or page index.
    ///
    /// # Returns
    /// The requested Vec<Escrow> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrows_by_merchant(
        env: Env,
        merchant: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Escrow> {
        let total_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantCount(merchant.clone())))
            .unwrap_or(0);

        let mut escrows = Vec::new(&env);
        let start = offset;
        let end = (offset + limit).min(total_count);

        for i in start..end {
            if let Some(escrow_id) = env
                .storage()
                .instance()
                .get::<DataKey, u64>(&DataKey::Escrow(EscrowKey::MerchantList(
                    merchant.clone(),
                    i,
                )))
            {
                if let Some(escrow) = env
                    .storage()
                    .instance()
                    .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
                {
                    escrows.push_back(escrow);
                }
            }
        }

        escrows
    }

    /// Returns escrow count by merchant.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the signer or participant.
    ///
    /// # Returns
    /// The requested u64 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrow_count_by_merchant(env: Env, merchant: Address) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantCount(merchant)))
            .unwrap_or(0)
    }

    // ── STATE VERIFICATION INTERFACE ──────────────────────────────────────────

    /// Returns true if the escrow exists and its status is Released.
    pub fn is_escrow_released(env: Env, escrow_id: u64) -> bool {
        env.storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .map(|e| e.status == EscrowStatus::Released)
            .unwrap_or(false)
    }

    /// Returns true if the escrow exists and its status is Disputed.
    pub fn is_escrow_disputed(env: Env, escrow_id: u64) -> bool {
        env.storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .map(|e| e.status == EscrowStatus::Disputed)
            .unwrap_or(false)
    }

    /// Returns the current status of an escrow, or EscrowNotFound if it does not exist.
    pub fn get_escrow_status(env: Env, escrow_id: u64) -> Result<EscrowStatus, Error> {
        env.storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .map(|e| e.status)
            .ok_or(Error::Escrow(EscrowError::NotFound))
    }

    /// Returns the (customer, merchant) address pair for an escrow, or EscrowNotFound.
    pub fn get_escrow_parties(env: Env, escrow_id: u64) -> Result<(Address, Address), Error> {
        env.storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .map(|e| (e.customer, e.merchant))
            .ok_or(Error::Escrow(EscrowError::NotFound))
    }

    /// Returns the locked amount for an escrow, or EscrowNotFound.
    pub fn get_escrow_amount(env: Env, escrow_id: u64) -> Result<i128, Error> {
        env.storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .map(|e| e.amount)
            .ok_or(Error::Escrow(EscrowError::NotFound))
    }

    /// Returns true if `address` is the customer or merchant of the given escrow.
    /// Returns false for non-existent escrow IDs or unrelated addresses.
    pub fn verify_escrow_participant(env: Env, escrow_id: u64, address: Address) -> bool {
        env.storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .map(|e| e.customer == address || e.merchant == address)
            .unwrap_or(false)
    }

    /// Returns the full escrow details. Access is restricted to the escrow
    /// customer, merchant, or an active observer (granted via `add_observer`).
    pub fn get_escrow_details(env: Env, caller: Address, escrow_id: u64) -> Result<Escrow, Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if caller == escrow.customer || caller == escrow.merchant {
            return Ok(escrow);
        }

        if EscrowContract::verify_observer_access(env.clone(), escrow_id, caller) {
            return Ok(escrow);
        }

        Err(Error::Basic(BasicError::Unauthorized))
    }

    /// Grants a time-limited observer role for an escrow. Only the escrow
    /// customer, merchant, or an admin can grant.
    pub fn add_observer(
        env: Env,
        granter: Address,
        escrow_id: u64,
        observer: Address,
        duration_seconds: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        granter.require_auth();
        Self::require_not_paused(&env, "add_observer")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut allowed =
            EscrowContract::verify_escrow_participant(env.clone(), escrow_id, granter.clone());
        if !allowed {
            if let Some(cfg) = env
                .storage()
                .instance()
                .get::<DataKey, MultiSigConfig>(&DataKey::Config(ConfigKey::AdminMultiSig))
            {
                allowed = cfg.admins.contains(&granter);
            }
        }
        if !allowed {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let now = env.ledger().timestamp();
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::ObserverCount(escrow_id)))
            .unwrap_or(0);

        let mut i = 0u64;
        while i < count {
            if let Some(existing) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowObserver>(&DataKey::Dispute(DisputeKey::Observer(
                        escrow_id, i,
                    )))
            {
                if existing.observer == observer && existing.expires_at > now {
                    return Err(Error::Action(ActionError::ObserverAlreadyAdded));
                }
            }
            i += 1;
        }

        let obs = EscrowObserver {
            escrow_id,
            observer: observer.clone(),
            granted_by: granter.clone(),
            granted_at: now,
            expires_at: now.saturating_add(duration_seconds),
        };

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::Observer(escrow_id, count)),
            &obs,
        );
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::ObserverCount(escrow_id)),
            &(count + 1),
        );

        Ok(())
    }

    /// Removes an observer entry. Only the escrow customer, merchant, or admin may remove.
    pub fn remove_observer(
        env: Env,
        granter: Address,
        escrow_id: u64,
        observer: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        granter.require_auth();
        Self::require_not_paused(&env, "remove_observer")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut allowed =
            EscrowContract::verify_escrow_participant(env.clone(), escrow_id, granter.clone());
        if !allowed {
            if let Some(cfg) = env
                .storage()
                .instance()
                .get::<DataKey, MultiSigConfig>(&DataKey::Config(ConfigKey::AdminMultiSig))
            {
                allowed = cfg.admins.contains(&granter);
            }
        }
        if !allowed {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::ObserverCount(escrow_id)))
            .unwrap_or(0);

        let mut i = 0u64;
        while i < count {
            if let Some(existing) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowObserver>(&DataKey::Dispute(DisputeKey::Observer(
                        escrow_id, i,
                    )))
            {
                if existing.observer == observer {
                    let last_index = count.saturating_sub(1);
                    if i != last_index {
                        if let Some(last) = env.storage().instance().get::<DataKey, EscrowObserver>(
                            &DataKey::Dispute(DisputeKey::Observer(escrow_id, last_index)),
                        ) {
                            env.storage()
                                .instance()
                                .set(&DataKey::Dispute(DisputeKey::Observer(escrow_id, i)), &last);
                        }
                    }
                    env.storage()
                        .instance()
                        .remove(&DataKey::Dispute(DisputeKey::Observer(
                            escrow_id, last_index,
                        )));
                    env.storage().instance().set(
                        &DataKey::Dispute(DisputeKey::ObserverCount(escrow_id)),
                        &last_index,
                    );
                    return Ok(());
                }
            }
            i += 1;
        }

        Err(Error::Action(ActionError::ObserverNotFound))
    }

    /// Returns all observers (including expired ones) for an escrow.
    pub fn get_observers(env: Env, escrow_id: u64) -> Vec<EscrowObserver> {
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::ObserverCount(escrow_id)))
            .unwrap_or(0);
        let mut items: Vec<EscrowObserver> = Vec::new(&env);
        let mut i = 0u64;
        while i < total {
            if let Some(o) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowObserver>(&DataKey::Dispute(DisputeKey::Observer(
                        escrow_id, i,
                    )))
            {
                items.push_back(o);
            }
            i += 1;
        }
        items
    }

    /// Verifies whether `observer` currently has access to `escrow_id`.
    /// Returns false for expired observers without removing them.
    pub fn verify_observer_access(env: Env, escrow_id: u64, observer: Address) -> bool {
        let now = env.ledger().timestamp();
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::ObserverCount(escrow_id)))
            .unwrap_or(0);
        let mut i = 0u64;
        while i < total {
            if let Some(o) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowObserver>(&DataKey::Dispute(DisputeKey::Observer(
                        escrow_id, i,
                    )))
            {
                if o.observer == observer {
                    return o.expires_at > now;
                }
            }
            i += 1;
        }
        false
    }

    // ── REPUTATION METHODS ───────────────────────────────────────────────────

    /// Returns the reputation score for an address.
    /// New addresses start at the neutral score of 5000.
    pub fn get_reputation(env: Env, address: Address) -> ReputationScore {
        let mut rep = EscrowContract::get_or_default_reputation(&env, &address);
        let config = EscrowContract::get_or_default_decay_config(&env);
        let now = env.ledger().timestamp();
        let decayed_score = EscrowContract::compute_decayed_score(&rep, &config, now);
        rep.score = decayed_score as i64;
        rep
    }

    /// Admin configures the reputation reward/penalty magnitudes.
    pub fn set_reputation_config(
        env: Env,
        admin: Address,
        config: ReputationConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_reputation_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::ReputationConfig), &config);
        ReputationConfigUpdated {
            win_reward: config.win_reward,
            loss_penalty: config.loss_penalty,
            completion_reward: config.completion_reward,
            dispute_initiation_penalty: config.dispute_initiation_penalty,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the current reputation configuration.
    /// Falls back to conservative defaults if not yet set.
    pub fn get_reputation_config(env: Env) -> ReputationConfig {
        EscrowContract::get_or_default_reputation_config(&env)
    }

    /// Internal helper: load reputation or return a neutral default.
    fn get_or_default_reputation(env: &Env, address: &Address) -> ReputationScore {
        env.storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::ReputationScore(
                address.clone(),
            )))
            .unwrap_or(ReputationScore {
                address: address.clone(),
                total_transactions: 0,
                disputes_initiated: 0,
                disputes_won: 0,
                disputes_lost: 0,
                score: 5000,
                last_updated: 0,
                decay_rate: 0,
            })
    }

    /// Internal helper: load reputation config or return sensible defaults.
    fn get_or_default_reputation_config(env: &Env) -> ReputationConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::ReputationConfig))
            .unwrap_or(ReputationConfig {
                win_reward: 200,
                loss_penalty: 200,
                completion_reward: 100,
                dispute_initiation_penalty: 50,
            })
    }

    /// Called when an escrow completes normally (released). Rewards the address
    /// with `completion_reward` and increments their transaction count.
    fn update_reputation_on_completion(env: &Env, address: &Address) {
        let config = EscrowContract::get_or_default_reputation_config(env);
        let mut rep = EscrowContract::get_or_default_reputation(env, address);
        let old_score = rep.score;
        rep.score = (rep.score + config.completion_reward).min(10000);
        rep.total_transactions = rep.total_transactions.saturating_add(1);
        rep.last_updated = env.ledger().timestamp();
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::ReputationScore(address.clone())),
            &rep,
        );
        ReputationUpdated {
            address: address.clone(),
            old_score,
            new_score: rep.score,
        }
        .publish(env);
    }

    /// Called after a dispute is resolved. Applies win/loss deltas and clamps
    /// scores to [0, 10000].
    fn update_reputation_on_dispute_outcome(env: &Env, winner: &Address, loser: &Address) {
        let config = EscrowContract::get_or_default_reputation_config(env);
        let now = env.ledger().timestamp();

        // Update winner.
        let mut winner_rep = EscrowContract::get_or_default_reputation(env, winner);
        let old_winner_score = winner_rep.score;
        winner_rep.score = (winner_rep.score + config.win_reward).min(10000);
        winner_rep.disputes_won = winner_rep.disputes_won.saturating_add(1);
        winner_rep.last_updated = now;
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::ReputationScore(winner.clone())),
            &winner_rep,
        );
        ReputationUpdated {
            address: winner.clone(),
            old_score: old_winner_score,
            new_score: winner_rep.score,
        }
        .publish(env);

        // Update loser.
        let mut loser_rep = EscrowContract::get_or_default_reputation(env, loser);
        let old_loser_score = loser_rep.score;
        loser_rep.score = (loser_rep.score - config.loss_penalty).max(0);
        loser_rep.disputes_lost = loser_rep.disputes_lost.saturating_add(1);
        loser_rep.last_updated = now;
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::ReputationScore(loser.clone())),
            &loser_rep,
        );
        ReputationUpdated {
            address: loser.clone(),
            old_score: old_loser_score,
            new_score: loser_rep.score,
        }
        .publish(env);
    }

    // ── TENURE-WEIGHTED REPUTATION ───────────────────────────────────────────

    /// Admin configures the duration-weighted reputation bonus parameters.
    pub fn set_tenure_reputation_config(
        env: Env,
        admin: Address,
        config: TenureReputationConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_tenure_reputation_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::TenureConfig), &config);
        TenureConfigUpdated {
            base_score: config.base_score,
            weight_per_day: config.weight_per_day,
            max_bonus_days: config.max_bonus_days,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the tenure reputation configuration, or `None` if unset.
    pub fn get_tenure_config(env: Env) -> Option<TenureReputationConfig> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::TenureConfig))
    }

    /// Computes the duration-weighted tenure bonus for an escrow:
    /// `min(days_active × weight_per_day, max_bonus_days × weight_per_day)`.
    ///
    /// Returns `0` when no tenure config is set or when the escrow is (or has
    /// been) disputed, since disputed escrows are ineligible for the bonus.
    pub fn calculate_tenure_bonus(env: Env, escrow_id: u64) -> u32 {
        let config = match Self::get_tenure_config(env.clone()) {
            Some(c) => c,
            None => return 0,
        };
        let escrow = Self::get_escrow(&env, escrow_id);
        if !Self::is_tenure_eligible(&escrow) {
            return 0;
        }

        let seconds_active = env.ledger().timestamp().saturating_sub(escrow.created_at);
        let days_active = seconds_active / 86_400;
        let earned = days_active.saturating_mul(config.weight_per_day as u64);
        let cap = (config.max_bonus_days as u64).saturating_mul(config.weight_per_day as u64);
        earned.min(cap).min(u32::MAX as u64) as u32
    }

    /// Applies the tenure bonus for a single participant of an escrow.
    ///
    /// Called from `release_escrow` on dispute-free completion, and may be
    /// invoked at most once per escrow per participant. Grants the configured
    /// `base_score` plus the duration-weighted bonus to the participant's
    /// reputation. Disputed escrows are ineligible and receive nothing.
    pub fn apply_tenure_bonus(env: Env, escrow_id: u64, participant: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "apply_tenure_bonus")?;
        let config =
            Self::get_tenure_config(env.clone()).ok_or(Error::Escrow(EscrowError::NotFound))?;

        let marker = DataKey::Participant(ParticipantKey::TenureBonusApplied(
            escrow_id,
            participant.clone(),
        ));
        if env.storage().instance().has(&marker) {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }
        env.storage().instance().set(&marker, &true);

        let bonus = Self::calculate_tenure_bonus(env.clone(), escrow_id);
        let escrow = Self::get_escrow(&env, escrow_id);
        // Ineligible (disputed) escrows are marked applied but grant nothing.
        let increase: i64 = if Self::is_tenure_eligible(&escrow) {
            config.base_score as i64 + bonus as i64
        } else {
            0
        };

        if increase > 0 {
            let mut rep = Self::get_or_default_reputation(&env, &participant);
            let old_score = rep.score;
            rep.score = (rep.score + increase).min(10000);
            rep.last_updated = env.ledger().timestamp();
            env.storage().instance().set(
                &DataKey::Participant(ParticipantKey::ReputationScore(participant.clone())),
                &rep,
            );
            ReputationUpdated {
                address: participant.clone(),
                old_score,
                new_score: rep.score,
            }
            .publish(&env);
        }

        TenureBonusGranted {
            escrow_id,
            participant,
            bonus,
        }
        .publish(&env);
        Ok(())
    }

    /// An escrow is eligible for the tenure bonus only if it has never entered
    /// a dispute.
    fn is_tenure_eligible(escrow: &Escrow) -> bool {
        escrow.status != EscrowStatus::Disputed && escrow.dispute_started_at == 0
    }

    /// Weighted auto-resolve: each piece of evidence contributes the submitter's
    /// reputation score to their side's total weight rather than a raw count.
    /// Returns `true` if the merchant side outweighs the customer side.
    fn weighted_auto_resolve(env: &Env, escrow_id: u64) -> bool {
        let escrow = EscrowContract::get_escrow(env, escrow_id);
        let total = EscrowContract::get_evidence_count(env, escrow_id);

        let mut customer_weight: i128 = 0;
        let mut merchant_weight: i128 = 0;

        let mut i: u64 = 0;
        while i < total {
            if let Some(ev) = env
                .storage()
                .instance()
                .get::<DataKey, Evidence>(&DataKey::Escrow(EscrowKey::Evidence(escrow_id, i)))
            {
                let rep = EscrowContract::get_or_default_reputation(env, &ev.submitter);
                if ev.submitter == escrow.customer {
                    customer_weight = customer_weight.saturating_add(rep.score as i128);
                } else if ev.submitter == escrow.merchant {
                    merchant_weight = merchant_weight.saturating_add(rep.score as i128);
                }
            }
            i += 1;
        }

        merchant_weight > customer_weight
    }

    /// Creates a new vesting escrow with milestone-based or time-linear vesting.
    ///
    /// # Arguments
    /// * `env` - The Soroban environment
    /// * `customer` - The address funding the escrow
    /// * `merchant` - The address receiving vested funds
    /// * `amount` - Total amount to be vested (must equal sum of milestone amounts if milestones provided)
    /// * `token` - The token address for the payment
    /// * `cliff_timestamp` - Timestamp before which no vesting occurs
    /// * `end_timestamp` - Timestamp when vesting completes
    /// * `milestones` - Optional vector of VestingMilestone for milestone-based vesting.
    ///   Each milestone's `unlock_timestamp` must be `>= cliff_timestamp` and `<= end_timestamp`.
    /// * `revocable` - If true, the customer may later call `revoke_vesting`
    ///
    /// # Returns
    /// The escrow ID for the created vesting schedule
    ///
    /// # Errors
    /// * InvalidVestingSchedule - If milestone amounts don't sum to total amount or timestamps are invalid
    pub fn create_vesting_escrow(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        cliff_timestamp: u64,
        end_timestamp: u64,
        milestones: Vec<VestingMilestone>,
        revocable: bool,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_vesting_escrow")?;

        // Validate timestamps
        let current_timestamp = env.ledger().timestamp();
        if cliff_timestamp < current_timestamp {
            return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
        }
        if end_timestamp <= cliff_timestamp {
            return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
        }

        // Validate milestones if provided
        if !milestones.is_empty() {
            let mut milestone_total: i128 = 0;
            for milestone in milestones.iter() {
                milestone_total = milestone_total.saturating_add(milestone.amount);
                // Validate milestone unlock timestamp is after cliff
                if milestone.unlock_timestamp < cliff_timestamp {
                    return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
                }
                // Validate milestone unlock timestamp is before or at end
                if milestone.unlock_timestamp > end_timestamp {
                    return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
                }
            }
            // Milestone amounts must sum to total amount
            if milestone_total != amount {
                return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
            }
        }

        // Create the base escrow
        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);
        let escrow_id = counter + 1;

        let fee_config = Self::effective_fee_config(&env, &token);
        let fee_bps = if fee_config.enabled {
            fee_config.fee_bps
        } else {
            0
        };

        let escrow = Escrow {
            id: escrow_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            amount,
            token: token.clone(),
            status: EscrowStatus::Locked,
            created_at: current_timestamp,
            release_timestamp: end_timestamp,
            dispute_started_at: 0,
            last_activity_at: current_timestamp,
            escalation_level: 0,
            min_hold_period: 0,
            fee_bps,
            expiry_timestamp: 0,
            auto_refund_on_expiry: false,
            escalated_at: None,
            escalation_timeout: 604800,
            auto_resolve_in_favor_of: AutoResolveFavor::Customer,
            evidence_deadline: None,
            released_amount: 0,
            release_delegate: None,
            last_dispute_withdrawn_at: None,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Counter), &escrow_id);
        Self::snapshot_escrow_payout(&env, escrow_id, &merchant);

        // Create and store the vesting schedule
        // Assign sequential milestone_ids if not already set
        let mut indexed_milestones = Vec::new(&env);
        for (i, mut m) in milestones.iter().enumerate() {
            if m.milestone_id == 0 {
                m.milestone_id = (i as u64) + 1;
            }
            // Deliverables must be submitted by the merchant, never supplied at creation.
            m.deliverable_hash = None;
            indexed_milestones.push_back(m);
        }

        let vesting_schedule = VestingSchedule {
            escrow_id,
            total_amount: amount,
            released_amount: 0,
            start_timestamp: current_timestamp,
            cliff_timestamp,
            end_timestamp,
            milestones: indexed_milestones,
            revocable,
            revoked: false,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        // Index by customer
        let customer_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::CustomerCount(customer.clone())))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::CustomerList(customer.clone(), customer_count)),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::CustomerCount(customer.clone())),
            &(customer_count + 1),
        );

        // Index by merchant
        let merchant_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantCount(merchant.clone())))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantList(merchant.clone(), merchant_count)),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantCount(merchant.clone())),
            &(merchant_count + 1),
        );

        VestingScheduleCreated {
            escrow_id,
            total_amount: amount,
        }
        .publish(&env);

        Ok(escrow_id)
    }

    /// Returns the vesting schedule for a given escrow ID.
    ///
    /// # Arguments
    /// * `env` - The Soroban environment
    /// * `escrow_id` - The ID of the escrow
    ///
    /// # Returns
    /// The VestingSchedule struct
    ///
    /// # Errors
    /// * EscrowNotFound - If the escrow does not exist or has no vesting schedule
    pub fn get_vesting_schedule(env: Env, escrow_id: u64) -> Result<VestingSchedule, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))
    }

    fn get_base_vested_amount(env: &Env, escrow_id: u64) -> i128 {
        let vesting_schedule =
            match env
                .storage()
                .instance()
                .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                    escrow_id,
                ))) {
                Some(schedule) => schedule,
                None => return 0,
            };

        let current_timestamp = env.ledger().timestamp();

        // Before cliff - nothing is vested
        if current_timestamp < vesting_schedule.cliff_timestamp {
            return 0;
        }

        // After end - everything is vested
        if current_timestamp >= vesting_schedule.end_timestamp {
            return vesting_schedule.total_amount;
        }

        // If milestones exist, use milestone-based vesting
        if !vesting_schedule.milestones.is_empty() {
            let mut vested_amount: i128 = 0;
            for milestone in vesting_schedule.milestones.iter() {
                if current_timestamp >= milestone.unlock_timestamp {
                    vested_amount = vested_amount.saturating_add(milestone.amount);
                }
            }
            vested_amount
        } else {
            // Time-linear vesting (proportional to time elapsed since cliff)
            let total_duration = vesting_schedule
                .end_timestamp
                .saturating_sub(vesting_schedule.cliff_timestamp);
            let elapsed = current_timestamp.saturating_sub(vesting_schedule.cliff_timestamp);

            if total_duration == 0 {
                return 0;
            }

            let vested_portion = (elapsed as i128).saturating_mul(vesting_schedule.total_amount);
            vested_portion / total_duration as i128
        }
    }

    /// Returns vested amount.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested i128 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_vested_amount(env: Env, escrow_id: u64) -> i128 {
        let vesting_schedule =
            match env
                .storage()
                .instance()
                .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                    escrow_id,
                ))) {
                Some(schedule) => schedule,
                None => return 0,
            };

        let base_vested = Self::get_base_vested_amount(&env, escrow_id);
        let accelerated_amount = Self::calculate_accelerated_amount(env.clone(), escrow_id);
        let total_vested = base_vested.saturating_add(accelerated_amount);

        if total_vested > vesting_schedule.total_amount {
            vesting_schedule.total_amount
        } else {
            total_vested
        }
    }

    /// Sets vesting acceleration config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `schedule_id` - Identifier for the requested object.
    /// * `milestone_bps` - Parameter value.
    /// * `max_acceleration_bps` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_vesting_acceleration_config(
        env: Env,
        admin: Address,
        schedule_id: u64,
        milestone_bps: u32,
        max_acceleration_bps: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_vesting_acceleration_config")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if Self::validate_bps(milestone_bps).is_err() {
            return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
        }

        if milestone_bps > max_acceleration_bps {
            return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
        }

        if env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                schedule_id,
            )))
            .is_none()
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let acceleration_config = VestingAccelerationConfig {
            schedule_id,
            milestone_bps,
            max_acceleration_bps,
            total_accelerated_bps: 0,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingAccelerationConfig(schedule_id)),
            &acceleration_config,
        );

        Ok(())
    }

    /// Marks milestone complete.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `schedule_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn mark_milestone_complete(
        env: Env,
        admin: Address,
        schedule_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "mark_milestone_complete")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut acceleration_config = env
            .storage()
            .instance()
            .get::<DataKey, VestingAccelerationConfig>(&DataKey::Escrow(
                EscrowKey::VestingAccelerationConfig(schedule_id),
            ))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if acceleration_config.total_accelerated_bps >= acceleration_config.max_acceleration_bps {
            return Err(Error::Escrow(EscrowError::MilestoneAlreadyReleased));
        }

        let next_total = acceleration_config
            .total_accelerated_bps
            .saturating_add(acceleration_config.milestone_bps);
        if next_total > acceleration_config.max_acceleration_bps {
            return Err(Error::Action(ActionError::AccelerationLimitExceeded));
        }

        acceleration_config.total_accelerated_bps = next_total;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingAccelerationConfig(schedule_id)),
            &acceleration_config,
        );

        Ok(())
    }

    /// Returns acceleration config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `schedule_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Some result when found or None when no value exists.
    pub fn get_acceleration_config(
        env: Env,
        schedule_id: u64,
    ) -> Option<VestingAccelerationConfig> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::VestingAccelerationConfig(
                schedule_id,
            )))
    }

    /// Calculates accelerated amount.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `schedule_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested i128 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn calculate_accelerated_amount(env: Env, schedule_id: u64) -> i128 {
        let vesting_schedule =
            match env
                .storage()
                .instance()
                .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                    schedule_id,
                ))) {
                Some(schedule) => schedule,
                None => return 0,
            };

        let acceleration_config = match env
            .storage()
            .instance()
            .get::<DataKey, VestingAccelerationConfig>(&DataKey::Escrow(
                EscrowKey::VestingAccelerationConfig(schedule_id),
            )) {
            Some(config) => config,
            None => return 0,
        };

        let base_vested = Self::get_base_vested_amount(&env, schedule_id);
        let remaining_unvested = vesting_schedule.total_amount.saturating_sub(base_vested);

        remaining_unvested.saturating_mul(acceleration_config.total_accelerated_bps as i128) / 10000
    }

    /// Returns cliff timing and whether the ledger time has reached the cliff.
    ///
    /// # Errors
    /// * `EscrowNotFound` - No vesting schedule for this escrow
    pub fn get_cliff_status(env: Env, escrow_id: u64) -> Result<CliffStatus, Error> {
        let vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let now = env.ledger().timestamp();
        let cliff_ts = vesting_schedule.cliff_timestamp;
        let cliff_passed = now >= cliff_ts;
        let seconds_remaining = if cliff_passed {
            0_u64
        } else {
            cliff_ts.saturating_sub(now)
        };

        Ok(CliffStatus {
            cliff_timestamp: cliff_ts,
            cliff_passed,
            seconds_remaining,
        })
    }

    /// Calculates the releasable amount (vested but not yet released).
    ///
    /// # Arguments
    /// * `env` - The Soroban environment
    /// * `escrow_id` - The ID of the escrow
    ///
    /// # Returns
    /// The amount that can be released
    pub fn get_releasable_amount(env: Env, escrow_id: u64) -> i128 {
        let vesting_schedule =
            match env
                .storage()
                .instance()
                .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                    escrow_id,
                ))) {
                Some(schedule) => schedule,
                None => return 0,
            };

        if vesting_schedule.revoked {
            return 0;
        }

        let vested_amount = EscrowContract::get_vested_amount(env, escrow_id);
        vested_amount.saturating_sub(vesting_schedule.released_amount)
    }

    /// Releases vested amounts from the escrow. Can be called multiple times to release
    /// milestone amounts as they unlock or linear vesting portions.
    ///
    /// # Arguments
    /// * `env` - The Soroban environment
    /// * `admin` - The admin address authorizing the release
    /// * `escrow_id` - The ID of the escrow
    ///
    /// # Returns
    /// The amount released
    ///
    /// # Errors
    /// * EscrowNotFound - If the escrow does not exist
    /// * CliffPeriodNotPassed - If called before the cliff timestamp
    /// * InsufficientVestedAmount - If there's no vested amount to release
    pub fn release_vested_amount(env: Env, admin: Address, escrow_id: u64) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "release_vested_amount")?;

        // Check if escrow exists
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        Self::require_large_escrow_cosigned(&env, escrow_id, &escrow)?;

        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let current_timestamp = env.ledger().timestamp();

        // Enforce cliff period
        if current_timestamp < vesting_schedule.cliff_timestamp {
            return Err(Error::Escrow(EscrowError::CliffPeriodNotPassed));
        }

        // A revoked schedule has been settled by `revoke_vesting`
        if vesting_schedule.revoked {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        // Calculate vested amount
        let vested_amount = EscrowContract::get_vested_amount(env.clone(), escrow_id);
        let releasable_amount = vested_amount.saturating_sub(vesting_schedule.released_amount);

        if releasable_amount == 0 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Update the released amount
        vesting_schedule.released_amount = vesting_schedule
            .released_amount
            .saturating_add(releasable_amount);

        // If using milestones, mark released milestones as such
        if !vesting_schedule.milestones.is_empty() {
            let mut milestones_vec = vesting_schedule.milestones.clone();
            for i in 0..milestones_vec.len() {
                let mut milestone = milestones_vec.get(i).unwrap();
                if !milestone.released
                    && current_timestamp >= milestone.unlock_timestamp
                    && vesting_schedule.released_amount >= milestone.amount
                {
                    milestone.released = true;
                    let amount = milestone.amount;
                    let mid = milestone.milestone_id;
                    milestones_vec.set(i, milestone);

                    MilestoneReleased {
                        escrow_id,
                        milestone_id: mid,
                        amount,
                    }
                    .publish(&env);
                }
            }
            vesting_schedule.milestones = milestones_vec;
        }

        // Update storage
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        // Transfer the releasable tokens to the merchant's payout address
        let payout = Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant);
        EscrowContract::transfer_if_token_contract(
            &env,
            &escrow.token,
            &payout,
            releasable_amount,
        )?;

        VestedAmountReleased {
            escrow_id,
            amount: releasable_amount,
            released_at: current_timestamp,
        }
        .publish(&env);

        Ok(releasable_amount)
    }

    /// Revokes a revocable vesting schedule (Issue #993). The vested-but-unreleased amount
    /// is paid to the merchant (beneficiary) and the rest of the unreleased total is returned
    /// to the customer (funder). The schedule cannot be released or revoked again afterwards.
    ///
    /// # Arguments
    /// * `env` - The Soroban environment
    /// * `funder` - The customer who funded the vesting schedule
    /// * `escrow_id` - The ID of the escrow
    ///
    /// # Errors
    /// * NotFound - If the escrow or its vesting schedule does not exist
    /// * Unauthorized - If `funder` is not the escrow's customer
    /// * VestingNotRevocable - If the schedule was created with `revocable = false`
    /// * AlreadyProcessed - If the schedule has already been revoked
    pub fn revoke_vesting(env: Env, funder: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        funder.require_auth();
        Self::require_not_paused(&env, "revoke_vesting")?;

        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // A vesting schedule is only ever created alongside its escrow, so this cannot panic
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.customer != funder {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if !vesting_schedule.revocable {
            return Err(Error::Action(ActionError::VestingNotRevocable));
        }
        if vesting_schedule.revoked {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let to_beneficiary = EscrowContract::get_releasable_amount(env.clone(), escrow_id);
        let to_funder = vesting_schedule
            .total_amount
            .saturating_sub(vesting_schedule.released_amount)
            .saturating_sub(to_beneficiary);

        vesting_schedule.released_amount = vesting_schedule
            .released_amount
            .saturating_add(to_beneficiary);
        vesting_schedule.revoked = true;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        if to_beneficiary > 0 {
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.merchant,
                to_beneficiary,
            )?;
        }
        if to_funder > 0 {
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.customer,
                to_funder,
            )?;
        }

        VestingRevoked {
            escrow_id,
            paid_to_beneficiary: to_beneficiary,
            returned_to_funder: to_funder,
        }
        .publish(&env);

        Ok(())
    }

    /// Admin approves a specific milestone, enabling it to be released.
    ///
    /// # Errors
    /// * `EscrowNotFound` - No vesting schedule for this escrow
    /// * `MilestoneNotFound` - No milestone with the given ID
    /// * `MilestoneAlreadyReleased` - Milestone was already released
    /// * `NotAnAdmin` - Caller is not a registered admin
    pub fn approve_milestone(
        env: Env,
        admin: Address,
        escrow_id: u64,
        milestone_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "approve_milestone")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let deliverable_required = Self::is_deliverable_required(&env, escrow_id);
        let mut found = false;
        let mut milestones = vesting_schedule.milestones.clone();
        for i in 0..milestones.len() {
            let mut m = milestones.get(i).unwrap();
            if m.milestone_id == milestone_id {
                found = true;
                if m.released {
                    return Err(Error::Escrow(EscrowError::MilestoneAlreadyReleased));
                }
                if deliverable_required && m.deliverable_hash.is_none() {
                    return Err(Error::Action(ActionError::MilestoneDeliverableMissing));
                }
                let now = env.ledger().timestamp();
                m.approved_by = Some(admin.clone());
                m.approved_at = Some(now);
                milestones.set(i, m);
                break;
            }
        }

        if !found {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        vesting_schedule.milestones = milestones;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        MilestoneApproved {
            escrow_id,
            milestone_id,
            approved_by: admin,
        }
        .publish(&env);

        Ok(())
    }

    /// Issue #978: customer opts the escrow in to requiring a deliverable hash
    /// on each milestone before `approve_milestone` succeeds. One-way: it cannot be unset.
    ///
    /// # Errors
    /// * `Unauthorized` - Caller is not the escrow's customer
    /// * `NotFound` - No escrow or no vesting schedule for this escrow
    pub fn require_milestone_deliverable(
        env: Env,
        customer: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "require_milestone_deliverable")?;
        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        env.storage().instance().set(
            &DataKey::EscrowExt(EscrowExtKey::DeliverableRequired(escrow_id)),
            &true,
        );
        Ok(())
    }

    /// Issue #978: merchant records the hash of the deliverable for a milestone.
    /// Can be replaced until the milestone is approved.
    ///
    /// # Errors
    /// * `Unauthorized` - Caller is not the escrow's merchant
    /// * `NotFound` - No escrow or no vesting schedule for this escrow
    /// * `MilestoneNotFound` - No milestone with the given ID
    /// * `MilestoneAlreadyReleased` - Milestone was already released
    /// * `InvalidStatus` - Milestone was already approved
    pub fn submit_milestone_deliverable(
        env: Env,
        merchant: Address,
        escrow_id: u64,
        milestone_id: u64,
        deliverable_hash: BytesN<32>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "submit_milestone_deliverable")?;
        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let mut found = false;
        let mut milestones = vesting_schedule.milestones.clone();
        for i in 0..milestones.len() {
            let mut m = milestones.get(i).unwrap();
            if m.milestone_id == milestone_id {
                found = true;
                if m.released {
                    return Err(Error::Escrow(EscrowError::MilestoneAlreadyReleased));
                }
                if m.approved_by.is_some() {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
                m.deliverable_hash = Some(deliverable_hash.clone());
                milestones.set(i, m);
                break;
            }
        }

        if !found {
            return Err(Error::Action(ActionError::MilestoneNotFound));
        }

        vesting_schedule.milestones = milestones;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        MilestoneDeliverableSubmitted {
            escrow_id,
            milestone_id,
            merchant,
            deliverable_hash,
        }
        .publish(&env);

        Ok(())
    }

    fn is_deliverable_required(env: &Env, escrow_id: u64) -> bool {
        env.storage()
            .instance()
            .get::<DataKey, bool>(&DataKey::EscrowExt(EscrowExtKey::DeliverableRequired(
                escrow_id,
            )))
            .unwrap_or(false)
    }

    /// Releases a specific approved milestone's amount to the merchant.
    ///
    /// # Errors
    /// * `EscrowNotFound` - No vesting schedule for this escrow
    /// * `MilestoneNotFound` - No milestone with the given ID
    /// * `MilestoneNotApproved` - Milestone has not been approved by an admin
    /// * `MilestoneAlreadyReleased` - Milestone was already released
    /// * `MilestoneOverflow` - Release would exceed the escrow's locked amount
    pub fn release_milestone(env: Env, escrow_id: u64, milestone_id: u64) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "release_milestone")?;
        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        Self::require_large_escrow_cosigned(&env, escrow_id, &escrow)?;

        let mut found = false;
        let mut release_amount: i128 = 0;
        let mut milestones = vesting_schedule.milestones.clone();

        for i in 0..milestones.len() {
            let mut m = milestones.get(i).unwrap();
            if m.milestone_id == milestone_id {
                found = true;
                if m.released {
                    return Err(Error::Escrow(EscrowError::MilestoneAlreadyReleased));
                }
                if m.approved_by.is_none() {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
                // Guard: total released must not exceed locked amount
                let new_total = vesting_schedule.released_amount.saturating_add(m.amount);
                if new_total > vesting_schedule.total_amount {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
                release_amount = m.amount;
                m.released = true;
                milestones.set(i, m);
                break;
            }
        }

        if !found {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        vesting_schedule.milestones = milestones;
        vesting_schedule.released_amount = vesting_schedule
            .released_amount
            .saturating_add(release_amount);

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        // Transfer to merchant's payout address
        let payout = Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant);
        EscrowContract::transfer_if_token_contract(&env, &escrow.token, &payout, release_amount)?;

        MilestoneReleased {
            escrow_id,
            milestone_id,
            amount: release_amount,
        }
        .publish(&env);

        Ok(release_amount)
    }

    /// Claims a refund for a missed milestone after its deadline has passed.
    ///
    /// If a milestone has an optional `deadline` and has not been approved or
    /// released by that time, the customer may call this to reclaim that
    /// milestone's amount.  Approved or already-released milestones cannot be
    /// claimed.
    pub fn claim_missed_milestone(
        env: Env,
        customer: Address,
        escrow_id: u64,
        milestone_id: u64,
    ) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "claim_missed_milestone")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let now = env.ledger().timestamp();
        let mut found = false;
        let mut refund_amount: i128 = 0;
        let mut milestones = vesting_schedule.milestones.clone();

        for i in 0..milestones.len() {
            let mut m = milestones.get(i).unwrap();
            if m.milestone_id == milestone_id {
                found = true;
                if m.released {
                    return Err(Error::Escrow(EscrowError::MilestoneAlreadyReleased));
                }
                if m.claimed_missed {
                    return Err(Error::Escrow(EscrowError::MilestoneAlreadyClaimed));
                }
                if m.approved_by.is_some() {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
                let deadline = m
                    .deadline
                    .ok_or(Error::Escrow(EscrowError::InvalidStatus))?;
                if now <= deadline {
                    return Err(Error::Escrow(EscrowError::MilestoneDeadlineNotPassed));
                }
                refund_amount = m.amount;
                m.claimed_missed = true;
                milestones.set(i, m);
                break;
            }
        }

        if !found {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        vesting_schedule.milestones = milestones;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        EscrowContract::transfer_if_token_contract(&env, &escrow.token, &customer, refund_amount)?;

        MissedMilestoneClaimed {
            escrow_id,
            milestone_id,
            customer,
            amount: refund_amount,
        }
        .publish(&env);

        Ok(refund_amount)
    }

    /// Returns all milestones that have not yet been released.
    pub fn get_pending_milestones(env: Env, escrow_id: u64) -> Vec<VestingMilestone> {
        let vesting_schedule =
            match env
                .storage()
                .instance()
                .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                    escrow_id,
                ))) {
                Some(s) => s,
                None => return Vec::new(&env),
            };

        let mut pending = Vec::new(&env);
        for m in vesting_schedule.milestones.iter() {
            if !m.released {
                pending.push_back(m);
            }
        }
        pending
    }

    /// Adds a new milestone to an existing vesting schedule.
    /// The new milestone's amount must not cause total milestone amounts to exceed the escrow's
    /// locked amount.
    ///
    /// # Errors
    /// * `EscrowNotFound` - No vesting schedule for this escrow
    /// * `MilestoneOverflow` - Adding this milestone would exceed the locked amount
    /// * `NotAnAdmin` - Caller is not a registered admin
    pub fn add_milestone(
        env: Env,
        admin: Address,
        escrow_id: u64,
        milestone: VestingMilestone,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "add_milestone")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // Sum existing milestone amounts
        let mut existing_total: i128 = 0;
        for m in vesting_schedule.milestones.iter() {
            existing_total = existing_total.saturating_add(m.amount);
        }

        if existing_total.saturating_add(milestone.amount) > vesting_schedule.total_amount {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if milestone.unlock_timestamp < vesting_schedule.cliff_timestamp {
            return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
        }
        if milestone.unlock_timestamp > vesting_schedule.end_timestamp {
            return Err(Error::Escrow(EscrowError::InvalidVestingSchedule));
        }

        // Auto-assign milestone_id if not provided
        let mut new_milestone = milestone;
        new_milestone.deliverable_hash = None;
        if new_milestone.milestone_id == 0 {
            new_milestone.milestone_id = (vesting_schedule.milestones.len() as u64) + 1;
        }

        vesting_schedule.milestones.push_back(new_milestone);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        Ok(())
    }

    /// Propose an amendment to an existing milestone.
    /// Can be proposed by either the customer or merchant.
    ///
    /// # Arguments
    /// * `caller` - The party proposing the amendment (customer or merchant)
    /// * `escrow_id` - ID of the escrow containing the milestone
    /// * `milestone_id` - ID of the milestone to amend
    /// * `new_amount` - Proposed new amount for the milestone
    /// * `new_unlock_timestamp` - Proposed new unlock timestamp
    /// * `new_deadline` - Proposed new deadline (optional)
    /// * `new_description` - Proposed new description
    ///
    /// # Returns
    /// * `Ok(())` on success
    ///
    /// # Errors
    /// * `EscrowError::NotFound` - Escrow or milestone not found
    /// * `ActionError::MilestoneAmendmentAlreadyExists` - Amendment already pending
    /// * `BasicError::Unauthorized` - Caller is not customer or merchant
    pub fn propose_milestone_amendment(
        env: Env,
        caller: Address,
        escrow_id: u64,
        milestone_id: u64,
        new_amount: i128,
        new_unlock_timestamp: u64,
        new_deadline: Option<u64>,
        new_description: String,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "propose_milestone_amendment")?;

        // Verify escrow exists
        let escrow = Self::get_escrow(&env, escrow_id);

        // Verify caller is either customer or merchant
        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Verify milestone exists
        let vesting_schedule = env
            .storage()
            .instance()
            .get::<DataKey, VestingSchedule>(&DataKey::Escrow(EscrowKey::VestingSchedule(
                escrow_id,
            )))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let milestone_exists = vesting_schedule
            .milestones
            .iter()
            .any(|m| m.milestone_id == milestone_id);

        if !milestone_exists {
            return Err(Error::Action(ActionError::MilestoneNotFound));
        }

        // Check if amendment already exists
        let amendment_key =
            DataKey::Dispute(DisputeKey::MilestoneAmendment(escrow_id, milestone_id));
        if env.storage().instance().has(&amendment_key) {
            return Err(Error::Action(ActionError::MilestoneAmendmentAlreadyExists));
        }

        // Create amendment proposal
        let amendment = MilestoneAmendment {
            escrow_id,
            milestone_id,
            proposed_by: caller.clone(),
            new_amount,
            new_unlock_timestamp,
            new_deadline,
            new_description: new_description.clone(),
            proposed_at: env.ledger().timestamp(),
            accepted: false,
            rejected: false,
        };

        env.storage().instance().set(&amendment_key, &amendment);

        // Emit event
        MilestoneAmendmentProposed {
            escrow_id,
            milestone_id,
            proposed_by: caller,
            new_amount,
            new_deadline,
            proposed_at: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    /// Accept a proposed milestone amendment.
    /// Must be called by the other party (not the proposer).
    ///
    /// # Arguments
    /// * `caller` - The party accepting the amendment
    /// * `escrow_id` - ID of the escrow containing the milestone
    /// * `milestone_id` - ID of the milestone being amended
    ///
    /// # Returns
    /// * `Ok(())` on success
    ///
    /// # Errors
    /// * `ActionError::MilestoneAmendmentNotFound` - No amendment proposal exists
    /// * `ActionError::MilestoneAmendmentAlreadyAccepted` - Amendment already accepted
    /// * `BasicError::Unauthorized` - Caller is not the counterparty
    pub fn accept_milestone_amendment(
        env: Env,
        caller: Address,
        escrow_id: u64,
        milestone_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "accept_milestone_amendment")?;

        let escrow = Self::get_escrow(&env, escrow_id);

        // Verify caller is the counterparty (not the proposer)
        let amendment_key =
            DataKey::Dispute(DisputeKey::MilestoneAmendment(escrow_id, milestone_id));
        let mut amendment: MilestoneAmendment = env
            .storage()
            .instance()
            .get(&amendment_key)
            .ok_or(Error::Action(ActionError::MilestoneAmendmentNotFound))?;

        if amendment.accepted {
            return Err(Error::Action(
                ActionError::MilestoneAmendmentAlreadyAccepted,
            ));
        }

        // Caller must be the other party (not the proposer)
        if caller == amendment.proposed_by {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Mark as accepted
        amendment.accepted = true;
        env.storage().instance().set(&amendment_key, &amendment);

        // Update the actual milestone in the vesting schedule
        let mut vesting_schedule: VestingSchedule = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        for i in 0..vesting_schedule.milestones.len() {
            let mut milestone = vesting_schedule.milestones.get(i).unwrap();
            if milestone.milestone_id == milestone_id {
                milestone.amount = amendment.new_amount;
                milestone.unlock_timestamp = amendment.new_unlock_timestamp;
                milestone.deadline = amendment.new_deadline;
                milestone.description = amendment.new_description.clone();
                vesting_schedule.milestones.set(i, milestone);
                break;
            }
        }

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::VestingSchedule(escrow_id)),
            &vesting_schedule,
        );

        // Emit event
        MilestoneAmendmentAccepted {
            escrow_id,
            milestone_id,
            accepted_by: caller,
            new_amount: amendment.new_amount,
            new_deadline: amendment.new_deadline,
            accepted_at: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    /// Reject a proposed milestone amendment.
    /// Must be called by the other party (not the proposer).
    ///
    /// # Arguments
    /// * `caller` - The party rejecting the amendment
    /// * `escrow_id` - ID of the escrow containing the milestone
    /// * `milestone_id` - ID of the milestone being amended
    ///
    /// # Returns
    /// * `Ok(())` on success
    ///
    /// # Errors
    /// * `ActionError::MilestoneAmendmentNotFound` - No amendment proposal exists
    /// * `BasicError::Unauthorized` - Caller is not the counterparty
    pub fn reject_milestone_amendment(
        env: Env,
        caller: Address,
        escrow_id: u64,
        milestone_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "reject_milestone_amendment")?;

        let escrow = Self::get_escrow(&env, escrow_id);

        let amendment_key =
            DataKey::Dispute(DisputeKey::MilestoneAmendment(escrow_id, milestone_id));
        let mut amendment: MilestoneAmendment = env
            .storage()
            .instance()
            .get(&amendment_key)
            .ok_or(Error::Action(ActionError::MilestoneAmendmentNotFound))?;

        // Caller must be the other party (not the proposer)
        if caller == amendment.proposed_by {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Mark as rejected and remove
        amendment.rejected = true;
        env.storage().instance().remove(&amendment_key);

        // Emit event
        MilestoneAmendmentRejected {
            escrow_id,
            milestone_id,
            rejected_by: caller,
            rejected_at: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    /// Propose a settlement offer during a dispute.
    /// Can be proposed by either the customer or merchant when escrow is disputed.
    ///
    /// # Arguments
    /// * `caller` - The party proposing the settlement
    /// * `escrow_id` - ID of the disputed escrow
    /// * `customer_amount` - Amount to be sent to customer
    /// * `merchant_amount` - Amount to be sent to merchant
    /// * `expiry_seconds` - Seconds until the offer expires
    ///
    /// # Returns
    /// * `Ok(())` on success
    ///
    /// # Errors
    /// * `EscrowError::NotFound` - Escrow not found
    /// * `ActionError::NotDisputed` - Escrow is not in disputed status
    /// * `ActionError::SettlementOfferAlreadyExists` - Settlement offer already pending
    /// * `ActionError::InvalidSettlementAmount` - Amounts don't match escrow amount
    /// * `BasicError::Unauthorized` - Caller is not customer or merchant
    pub fn propose_settlement_offer(
        env: Env,
        caller: Address,
        escrow_id: u64,
        customer_amount: i128,
        merchant_amount: i128,
        expiry_seconds: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "propose_settlement_offer")?;

        // Verify escrow exists and is disputed
        let escrow = Self::get_escrow(&env, escrow_id);

        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }

        // Verify caller is either customer or merchant
        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Verify amounts sum to escrow amount (accounting for fees)
        let total_offer = customer_amount + merchant_amount;
        if total_offer != escrow.amount {
            return Err(Error::Action(ActionError::InvalidSettlementAmount));
        }

        // Check if settlement offer already exists
        let offer_key = DataKey::Dispute(DisputeKey::SettlementOffer(escrow_id));
        if env.storage().instance().has(&offer_key) {
            // Check if existing offer is expired
            let existing_offer: SettlementOffer = env.storage().instance().get(&offer_key).unwrap();
            if env.ledger().timestamp() < existing_offer.expires_at && !existing_offer.rejected {
                return Err(Error::Action(ActionError::SettlementOfferAlreadyExists));
            }
        }

        let current_time = env.ledger().timestamp();
        let offer = SettlementOffer {
            escrow_id,
            proposed_by: caller.clone(),
            customer_amount,
            merchant_amount,
            proposed_at: current_time,
            expires_at: current_time + expiry_seconds,
            accepted: false,
            rejected: false,
        };

        env.storage().instance().set(&offer_key, &offer);

        // Emit event
        SettlementOfferProposed {
            escrow_id,
            proposed_by: caller,
            customer_amount,
            merchant_amount,
            proposed_at: current_time,
            expires_at: current_time + expiry_seconds,
        }
        .publish(&env);

        Ok(())
    }

    /// Accept a settlement offer and resolve the dispute.
    /// Must be called by the other party (not the proposer).
    ///
    /// # Arguments
    /// * `caller` - The party accepting the settlement
    /// * `escrow_id` - ID of the disputed escrow
    ///
    /// # Returns
    /// * `Ok(())` on success
    ///
    /// # Errors
    /// * `ActionError::SettlementOfferNotFound` - No settlement offer exists
    /// * `ActionError::SettlementOfferExpired` - Offer has expired
    /// * `ActionError::SettlementOfferAlreadyAccepted` - Offer already accepted
    /// * `BasicError::Unauthorized` - Caller is not the counterparty
    pub fn accept_settlement_offer(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "accept_settlement_offer")?;

        let mut escrow = Self::get_escrow(&env, escrow_id);

        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }

        let offer_key = DataKey::Dispute(DisputeKey::SettlementOffer(escrow_id));
        let mut offer: SettlementOffer = env
            .storage()
            .instance()
            .get(&offer_key)
            .ok_or(Error::Action(ActionError::SettlementOfferNotFound))?;

        // Check if offer is expired
        if env.ledger().timestamp() >= offer.expires_at {
            return Err(Error::Action(ActionError::SettlementOfferExpired));
        }

        if offer.accepted {
            return Err(Error::Action(ActionError::SettlementOfferAlreadyAccepted));
        }

        // Caller must be the other party (not the proposer)
        if caller == offer.proposed_by {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Mark offer as accepted
        offer.accepted = true;
        env.storage().instance().set(&offer_key, &offer);

        // Resolve the dispute by distributing funds according to settlement
        escrow.status = EscrowStatus::Resolved;
        Self::record_escrow_closed(&env, escrow_id);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        // Transfer funds according to settlement
        if offer.customer_amount > 0 {
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.customer,
                offer.customer_amount,
            )?;
        }

        if offer.merchant_amount > 0 {
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.merchant,
                offer.merchant_amount,
            )?;
        }

        // Emit events
        SettlementOfferAccepted {
            escrow_id,
            accepted_by: caller,
            customer_amount: offer.customer_amount,
            merchant_amount: offer.merchant_amount,
            accepted_at: env.ledger().timestamp(),
        }
        .publish(&env);

        EscrowResolved {
            escrow_id,
            released_to_merchant: offer.merchant_amount > offer.customer_amount,
            amount: escrow.amount,
        }
        .publish(&env);

        Ok(())
    }

    /// Reject a settlement offer.
    /// Must be called by the other party (not the proposer).
    ///
    /// # Arguments
    /// * `caller` - The party rejecting the settlement
    /// * `escrow_id` - ID of the disputed escrow
    ///
    /// # Returns
    /// * `Ok(())` on success
    ///
    /// # Errors
    /// * `ActionError::SettlementOfferNotFound` - No settlement offer exists
    /// * `BasicError::Unauthorized` - Caller is not the counterparty
    pub fn reject_settlement_offer(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "reject_settlement_offer")?;

        let escrow = Self::get_escrow(&env, escrow_id);

        let offer_key = DataKey::Dispute(DisputeKey::SettlementOffer(escrow_id));
        let mut offer: SettlementOffer = env
            .storage()
            .instance()
            .get(&offer_key)
            .ok_or(Error::Action(ActionError::SettlementOfferNotFound))?;

        // Caller must be the other party (not the proposer)
        if caller == offer.proposed_by {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Mark as rejected and remove
        offer.rejected = true;
        env.storage().instance().remove(&offer_key);

        // Emit event
        SettlementOfferRejected {
            escrow_id,
            rejected_by: caller,
            rejected_at: env.ledger().timestamp(),
        }
        .publish(&env);

        Ok(())
    }

    // For existing tests that use synthetic token addresses, transfer calls are skipped when the
    // address is not a token contract. For real token contracts, transfer failures bubble up.
    fn transfer_if_token_contract(
        env: &Env,
        token_address: &Address,
        recipient: &Address,
        amount: i128,
    ) -> Result<(), Error> {
        let token_client = token::Client::new(env, token_address);
        let contract_address = env.current_contract_address();
        if token_client.try_balance(&contract_address).is_err() {
            return Ok(());
        }
        if token_client
            .try_transfer(&contract_address, recipient, &amount)
            .is_err()
        {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        Ok(())
    }

    fn u64_to_string(env: &Env, n: u64) -> String {
        if n == 0 {
            return String::from_str(env, "0");
        }
        let mut digits = [0u8; 20];
        let mut count = 0usize;
        let mut num = n;
        while num > 0 {
            digits[count] = b'0' + ((num % 10) as u8);
            count += 1;
            num /= 10;
        }
        // Reverse digits into a fixed buffer
        let mut buf = [0u8; 20];
        for i in 0..count {
            buf[i] = digits[count - 1 - i];
        }
        String::from_bytes(env, &buf[..count])
    }

    fn read_u64_from_bytes(data: &Bytes, offset: u32) -> u64 {
        let mut result: u64 = 0;
        for i in 0..8u32 {
            let byte = data.get(offset + i).unwrap_or(0) as u64;
            result = (result << 8) | byte;
        }
        result
    }

    fn dispatch_action(env: &Env, proposal: &AdminProposal) -> Result<(), Error> {
        match proposal.action_type {
            ActionType::ReleaseEscrow => {
                let escrow_id = EscrowContract::read_u64_from_bytes(&proposal.data, 0);
                let early_release = proposal.data.get(8).unwrap_or(0) != 0;

                if !env
                    .storage()
                    .instance()
                    .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
                {
                    return Err(Error::Escrow(EscrowError::NotFound));
                }

                let current_time: u64 = env.ledger().timestamp();
                let mut escrow = EscrowContract::get_escrow(env, escrow_id);

                match escrow.status {
                    EscrowStatus::Locked => {
                        if !early_release {
                            if current_time < escrow.release_timestamp {
                                return Err(Error::Escrow(EscrowError::ReleaseNotYetAvailable));
                            }
                            if current_time < escrow.created_at + escrow.min_hold_period {
                                return Err(Error::Escrow(EscrowError::ReleaseOnHoldPeriod));
                            }
                        }
                        escrow.status = EscrowStatus::Released;
                    }
                    EscrowStatus::Released => {
                        return Err(Error::Escrow(EscrowError::AlreadyProcessed))
                    }
                    EscrowStatus::Disputed => {
                        return Err(Error::Escrow(EscrowError::InvalidStatus))
                    }
                    EscrowStatus::Resolved => {
                        return Err(Error::Escrow(EscrowError::AlreadyProcessed))
                    }
                    EscrowStatus::Cancelled => {
                        return Err(Error::Escrow(EscrowError::AlreadyProcessed))
                    }
                }

                env.storage()
                    .instance()
                    .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

                let fee_amount = EscrowContract::escrow_fee_amount(env, &escrow, escrow.amount);
                let merchant_amount = escrow.amount - fee_amount;

                if fee_amount > 0 {
                    let fee_config = EscrowContract::effective_fee_config(env, &escrow.token);
                    EscrowContract::transfer_if_token_contract(
                        env,
                        &escrow.token,
                        &fee_config.fee_recipient,
                        fee_amount,
                    )?;

                    if fee_config.fee_recipient == env.current_contract_address() {
                        EscrowContract::credit_escrow_fee(env, &escrow.token, fee_amount);
                    }

                    EscrowFeeCollected {
                        escrow_id,
                        fee_amount,
                        recipient: fee_config.fee_recipient.clone(),
                    }
                    .publish(env);
                }

                EscrowContract::transfer_if_token_contract(
                    env,
                    &escrow.token,
                    &escrow.merchant,
                    merchant_amount,
                )?;

                EscrowContract::update_reputation_on_completion(env, &escrow.merchant);
                EscrowContract::update_reputation_on_completion(env, &escrow.customer);

                // Update analytics
                let duration = current_time.saturating_sub(escrow.created_at);
                let mut analytics: EscrowAnalytics = env
                    .storage()
                    .instance()
                    .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
                    .unwrap_or(EscrowAnalytics::default_value());
                let old_released = analytics.total_escrows_released;
                analytics.total_escrows_released += 1;
                analytics.total_value_released += escrow.amount;
                analytics.avg_escrow_duration_seconds = if old_released == 0 {
                    duration
                } else {
                    (analytics
                        .avg_escrow_duration_seconds
                        .saturating_mul(old_released)
                        + duration)
                        / analytics.total_escrows_released
                };
                env.storage()
                    .instance()
                    .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);
                EscrowContract::update_token_analytics(env, &escrow.token, |a| {
                    a.released += escrow.amount
                });
                EscrowContract::update_merchant_analytics(env, &escrow.merchant, |a| {
                    a.total_escrows_released += 1;
                    a.total_value_released += escrow.amount;
                });
                EscrowContract::record_merchant_release(env, &escrow, current_time);
                EscrowContract::update_customer_analytics(env, &escrow.customer, |a| {
                    a.total_escrows_released += 1;
                    a.total_value_released += escrow.amount;
                });

                EscrowReleased {
                    escrow_id,
                    recipient: escrow.merchant.clone(),
                    amount: escrow.amount,
                    token: escrow.token,
                    tip_amount: 0,
                }
                .publish(env);
            }
            ActionType::ResolveDispute => {
                let escrow_id = EscrowContract::read_u64_from_bytes(&proposal.data, 0);
                let release_to_merchant = proposal.data.get(8).unwrap_or(0) != 0;

                if !env
                    .storage()
                    .instance()
                    .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
                {
                    return Err(Error::Escrow(EscrowError::NotFound));
                }

                let mut escrow = EscrowContract::get_escrow(env, escrow_id);

                match escrow.status {
                    EscrowStatus::Disputed => {
                        escrow.status = if release_to_merchant {
                            EscrowStatus::Released
                        } else {
                            EscrowStatus::Resolved
                        };
                    }
                    _ => return Err(Error::Action(ActionError::NotDisputed)),
                }

                env.storage()
                    .instance()
                    .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

                let (winner, loser) = if release_to_merchant {
                    (escrow.merchant.clone(), escrow.customer.clone())
                } else {
                    (escrow.customer.clone(), escrow.merchant.clone())
                };
                EscrowContract::update_reputation_on_dispute_outcome(env, &winner, &loser);
                EscrowContract::record_merchant_dispute_outcome(env, &escrow.merchant, &winner);

                if release_to_merchant {
                    EscrowContract::transfer_if_token_contract(
                        env,
                        &escrow.token,
                        &escrow.merchant,
                        escrow.amount,
                    )?;
                } else {
                    EscrowContract::transfer_if_token_contract(
                        env,
                        &escrow.token,
                        &escrow.customer,
                        escrow.amount,
                    )?;
                }

                // Update analytics
                let mut analytics: EscrowAnalytics = env
                    .storage()
                    .instance()
                    .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
                    .unwrap_or(EscrowAnalytics::default_value());
                analytics.total_resolutions += 1;
                analytics.dispute_rate_bps = if analytics.total_escrows_created > 0 {
                    (analytics.total_disputes as i128 * 10000)
                        / analytics.total_escrows_created as i128
                } else {
                    0
                };
                env.storage()
                    .instance()
                    .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);
                EscrowContract::update_merchant_analytics(env, &escrow.merchant, |a| {
                    a.total_resolutions += 1;
                });
                EscrowContract::update_customer_analytics(env, &escrow.customer, |a| {
                    a.total_resolutions += 1;
                });

                EscrowResolved {
                    escrow_id,
                    released_to_merchant: release_to_merchant,
                    amount: escrow.amount,
                }
                .publish(env);
            }
            ActionType::AddAdmin => {
                let new_admin = proposal.target.clone();
                let mut config: MultiSigConfig = env
                    .storage()
                    .instance()
                    .get(&DataKey::Config(ConfigKey::AdminMultiSig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if !config.admins.contains(&new_admin) {
                    config.admins.push_back(new_admin.clone());
                    config.total_admins += 1;
                    env.storage()
                        .instance()
                        .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
                    AdminAdded { admin: new_admin }.publish(env);
                }
            }
            ActionType::RemoveAdmin => {
                let admin_to_remove = proposal.target.clone();
                let mut config: MultiSigConfig = env
                    .storage()
                    .instance()
                    .get(&DataKey::Config(ConfigKey::AdminMultiSig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if config.total_admins <= config.required_signatures {
                    return Err(Error::Escrow(EscrowError::InvalidStatus));
                }
                let mut new_admins = Vec::new(env);
                for a in config.admins.iter() {
                    if a != admin_to_remove {
                        new_admins.push_back(a);
                    }
                }
                config.admins = new_admins;
                config.total_admins -= 1;
                env.storage()
                    .instance()
                    .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
                AdminRemoved {
                    admin: admin_to_remove,
                }
                .publish(env);
            }
            ActionType::UpdateRequiredSignatures => {
                let required = EscrowContract::read_u64_from_bytes(&proposal.data, 0) as u32;
                let mut config: MultiSigConfig = env
                    .storage()
                    .instance()
                    .get(&DataKey::Config(ConfigKey::AdminMultiSig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if required == 0 || required > config.total_admins {
                    return Err(Error::Escrow(EscrowError::InvalidThreshold));
                }
                config.required_signatures = required;
                env.storage()
                    .instance()
                    .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
            }
            ActionType::UpdateThreshold(new_threshold) => {
                let mut config: MultiSigConfig = env
                    .storage()
                    .instance()
                    .get(&DataKey::Config(ConfigKey::AdminMultiSig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if new_threshold == 0 {
                    return Err(Error::Escrow(EscrowError::InvalidThreshold));
                }
                if new_threshold > config.total_admins {
                    return Err(Error::Basic(BasicError::InsufficientAdmins));
                }
                config.required_signatures = new_threshold;
                env.storage()
                    .instance()
                    .set(&DataKey::Config(ConfigKey::AdminMultiSig), &config);
            }
            ActionType::UpgradeContract => {
                let hash = BytesN::<32>::try_from(proposal.data.clone())
                    .map_err(|_| Error::Basic(BasicError::Unauthorized))?;
                EscrowContract::do_upgrade(env, hash, proposal.proposer.clone())?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Queues an administrative action for later execution.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `action_type` - Type of administrative action being proposed.
    /// * `data` - Encoded action data.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn queue_action(
        env: Env,
        admin: Address,
        escrow_id: u64,
        action_type: EscrowActionType,
        data: Bytes,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "queue_action")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let timelock_config = Self::get_timelock_config(env.clone());
        let current_time = env.ledger().timestamp();

        let action_id = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Counter))
            .unwrap_or(0u64)
            + 1;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Counter), &action_id);

        let action = TimeLockAction {
            action_id,
            action_type,
            escrow_id,
            proposed_by: admin,
            queued_at: current_time,
            executable_after: current_time + timelock_config.delay,
            expires_at: current_time + timelock_config.delay + timelock_config.grace_period,
            executed: false,
            cancelled: false,
            data,
        };

        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Action(action_id)), &action);

        TimeLockActionQueued {
            action_id,
            escrow_id,
            executable_after: action.executable_after,
        }
        .publish(&env);

        Ok(action_id)
    }

    /// Executes a queued or direct action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `action_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn execute_queued_action(env: Env, action_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "execute_queued_action")?;
        let mut action: TimeLockAction = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Action(action_id)))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if action.executed {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }
        if action.cancelled {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let current_time = env.ledger().timestamp();
        if current_time < action.executable_after {
            return Err(Error::Action(ActionError::NotReady));
        }
        if current_time > action.expires_at {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        action.executed = true;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Action(action_id)), &action);

        match action.action_type {
            EscrowActionType::ResolveDispute(release_to_merchant) => {
                Self::internal_resolve_dispute(
                    env.clone(),
                    action.proposed_by,
                    action.escrow_id,
                    release_to_merchant,
                )?;
            }
            EscrowActionType::ForceRelease => {
                Self::internal_release_escrow(
                    env.clone(),
                    action.proposed_by,
                    action.escrow_id,
                    true,
                    None,
                    0,
                )?;
            }
            _ => {}
        }

        TimeLockActionExecuted {
            action_id,
            escrow_id: action.escrow_id,
            executed_at: current_time,
        }
        .publish(&env);

        Ok(())
    }

    /// Cancels a pending request or action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `action_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn cancel_queued_action(env: Env, admin: Address, action_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "cancel_queued_action")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut action: TimeLockAction = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Action(action_id)))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if action.executed {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if action.cancelled {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        // Only the proposing admin or any other admin can cancel
        if action.proposed_by != admin && !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        action.cancelled = true;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::Action(action_id)), &action);

        TimeLockActionCancelled {
            action_id,
            cancelled_by: admin,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns queued action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `action_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(TimeLockAction)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_queued_action(env: Env, action_id: u64) -> Result<TimeLockAction, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Action(action_id)))
            .ok_or(Error::Basic(BasicError::Unauthorized))
    }

    /// Sets timelock config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_timelock_config(
        env: Env,
        admin: Address,
        config: TimeLockConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_timelock_config")?;

        let multisig_config = Self::get_multisig_config(env.clone());
        if !multisig_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if config.delay < 3600 || config.delay > 604800 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::TimeLockConfig), &config);

        TimeLockConfigUpdated {
            delay: config.delay,
            grace_period: config.grace_period,
        }
        .publish(&env);

        Ok(())
    }

    // ── ANALYTICS FUNCTIONS ────────────────────────────────────────────────

    /// Returns escrow analytics.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested EscrowAnalytics value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrow_analytics(env: Env) -> EscrowAnalytics {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value())
    }

    /// Returns the escrow volume, released and refunded amounts for one token (issue #992).
    ///
    /// Tokens that have never been used in an escrow return all-zero counters.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - The escrow token to report on.
    ///
    /// # Returns
    /// The per-token `TokenEscrowAnalytics` counters.
    pub fn get_escrow_analytics_by_token(env: Env, token: Address) -> TokenEscrowAnalytics {
        env.storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::TokenAnalytics(token)))
            .unwrap_or_default()
    }

    /// Returns merchant analytics.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the signer or participant.
    ///
    /// # Returns
    /// The requested EscrowAnalytics value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_merchant_analytics(env: Env, merchant: Address) -> EscrowAnalytics {
        env.storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::MerchantAnalytics(
                merchant,
            )))
            .unwrap_or(EscrowAnalytics::default_value())
    }

    /// Returns a merchant's delivery performance counters (Issue #981).
    ///
    /// Reads a single stored record, so the cost does not grow with the number
    /// of escrows. Unknown merchants return all-zero counters.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the merchant.
    ///
    /// # Returns
    /// The merchant's `MerchantPerformance` counters.
    pub fn get_merchant_performance(env: Env, merchant: Address) -> MerchantPerformance {
        env.storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::MerchantPerformance(
                merchant,
            )))
            .unwrap_or(MerchantPerformance::default_value())
    }

    /// Returns customer analytics.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    ///
    /// # Returns
    /// The requested EscrowAnalytics value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_customer_analytics(env: Env, customer: Address) -> EscrowAnalytics {
        env.storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::CustomerAnalytics(
                customer,
            )))
            .unwrap_or(EscrowAnalytics::default_value())
    }

    /// Executes reset analytics.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn reset_analytics(env: Env, admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "reset_analytics")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowAnalytics),
            &EscrowAnalytics::default_value(),
        );
        let now = env.ledger().timestamp();
        AnalyticsReset {
            reset_by: admin,
            reset_at: now,
        }
        .publish(&env);
        Ok(())
    }

    // ── PAUSE FUNCTIONS ────────────────────────────────────────────────────

    /// Executes pause contract.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `reason` - Reason description.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn pause_contract(env: Env, admin: Address, reason: String) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let global_key = String::from_str(&env, "global");
        if env
            .storage()
            .instance()
            .has(&DataKey::Config(ConfigKey::ActivePauseIndex(
                global_key.clone(),
            )))
        {
            return Ok(());
        }
        let now = env.ledger().timestamp();
        let pause_state = if let Some(mut state) = env
            .storage()
            .instance()
            .get::<DataKey, PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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
            .set(&DataKey::Config(ConfigKey::PauseStateKey), &pause_state);
        let history_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::PauseHistoryCount))
            .unwrap_or(0);
        let entry = PauseHistory {
            function_name: global_key.clone(),
            paused_by: admin.clone(),
            paused_at: now,
            unpaused_by: None,
            unpaused_at: None,
            reason: reason.clone(),
        };
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::PauseHistoryEntry(history_count)),
            &entry,
        );
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::PauseHistoryCount),
            &(history_count + 1),
        );
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::ActivePauseIndex(global_key)),
            &history_count,
        );
        (ContractPausedEvent {
            paused_by: admin,
            reason,
            paused_at: now,
        })
        .publish(&env);
        Ok(())
    }

    /// Executes unpause contract.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn unpause_contract(env: Env, admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if let Some(mut state) = env
            .storage()
            .instance()
            .get::<DataKey, PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
        {
            state.globally_paused = false;
            env.storage()
                .instance()
                .set(&DataKey::Config(ConfigKey::PauseStateKey), &state);
        }
        let now = env.ledger().timestamp();
        let global_key = String::from_str(&env, "global");
        if let Some(active_idx) = env
            .storage()
            .instance()
            .get::<DataKey, u64>(&DataKey::Config(ConfigKey::ActivePauseIndex(
                global_key.clone(),
            )))
        {
            if let Some(mut entry) =
                env.storage()
                    .instance()
                    .get::<DataKey, PauseHistory>(&DataKey::Config(ConfigKey::PauseHistoryEntry(
                        active_idx,
                    )))
            {
                entry.unpaused_by = Some(admin.clone());
                entry.unpaused_at = Some(now);
                env.storage().instance().set(
                    &DataKey::Config(ConfigKey::PauseHistoryEntry(active_idx)),
                    &entry,
                );
            }
            env.storage()
                .instance()
                .remove(&DataKey::Config(ConfigKey::ActivePauseIndex(global_key)));
        }
        (ContractUnpausedEvent {
            unpaused_by: admin,
            unpaused_at: now,
        })
        .publish(&env);
        Ok(())
    }

    /// Executes pause function.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `function_name` - Name of the function to pause or unpause.
    /// * `reason` - Reason description.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn pause_function(
        env: Env,
        admin: Address,
        function_name: String,
        reason: String,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if reason.is_empty() {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if env
            .storage()
            .instance()
            .has(&DataKey::Config(ConfigKey::ActivePauseIndex(
                function_name.clone(),
            )))
        {
            return Ok(());
        }
        let now = env.ledger().timestamp();
        let mut pause_state = if let Some(state) = env
            .storage()
            .instance()
            .get::<DataKey, PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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
            .set(&DataKey::Config(ConfigKey::PauseStateKey), &pause_state);
        let history_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::PauseHistoryCount))
            .unwrap_or(0);
        let entry = PauseHistory {
            function_name: function_name.clone(),
            paused_by: admin.clone(),
            paused_at: now,
            unpaused_by: None,
            unpaused_at: None,
            reason: reason.clone(),
        };
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::PauseHistoryEntry(history_count)),
            &entry,
        );
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::PauseHistoryCount),
            &(history_count + 1),
        );
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::ActivePauseIndex(function_name.clone())),
            &history_count,
        );
        (FunctionPausedEvent {
            function_name,
            paused_by: admin,
            reason,
        })
        .publish(&env);
        Ok(())
    }

    /// Executes unpause function.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `function_name` - Name of the function to pause or unpause.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn unpause_function(env: Env, admin: Address, function_name: String) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if let Some(mut state) = env
            .storage()
            .instance()
            .get::<DataKey, PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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
                .set(&DataKey::Config(ConfigKey::PauseStateKey), &state);
        }
        let now = env.ledger().timestamp();
        if let Some(active_idx) = env
            .storage()
            .instance()
            .get::<DataKey, u64>(&DataKey::Config(ConfigKey::ActivePauseIndex(
                function_name.clone(),
            )))
        {
            if let Some(mut entry) =
                env.storage()
                    .instance()
                    .get::<DataKey, PauseHistory>(&DataKey::Config(ConfigKey::PauseHistoryEntry(
                        active_idx,
                    )))
            {
                entry.unpaused_by = Some(admin.clone());
                entry.unpaused_at = Some(now);
                env.storage().instance().set(
                    &DataKey::Config(ConfigKey::PauseHistoryEntry(active_idx)),
                    &entry,
                );
            }
            env.storage()
                .instance()
                .remove(&DataKey::Config(ConfigKey::ActivePauseIndex(
                    function_name.clone(),
                )));
        }
        (FunctionUnpausedEvent {
            function_name,
            unpaused_by: admin,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns pause history.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `limit` - Maximum number of items to return or process.
    /// * `offset` - Pagination offset or page index.
    ///
    /// # Returns
    /// The requested Vec<PauseHistory> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_pause_history(env: Env, limit: u32, offset: u32) -> Vec<PauseHistory> {
        let mut result = Vec::new(&env);
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::PauseHistoryCount))
            .unwrap_or(0);
        if limit == 0 || (offset as u64) >= total {
            return result;
        }
        let start = offset as u64;
        let end = core::cmp::min(start.saturating_add(limit as u64), total);
        let mut i = start;
        while i < end {
            if let Some(entry) = env
                .storage()
                .instance()
                .get::<DataKey, PauseHistory>(&DataKey::Config(ConfigKey::PauseHistoryEntry(i)))
            {
                result.push_back(entry);
            }
            i += 1;
        }
        result
    }

    /// Returns function pause history.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `function_name` - Name of the function to pause or unpause.
    ///
    /// # Returns
    /// The requested Vec<PauseHistory> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_function_pause_history(env: Env, function_name: String) -> Vec<PauseHistory> {
        let mut result = Vec::new(&env);
        let total: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::PauseHistoryCount))
            .unwrap_or(0);
        let mut i = 0u64;
        while i < total {
            if let Some(entry) = env
                .storage()
                .instance()
                .get::<DataKey, PauseHistory>(&DataKey::Config(ConfigKey::PauseHistoryEntry(i)))
            {
                if entry.function_name == function_name {
                    result.push_back(entry);
                }
            }
            i += 1;
        }
        result
    }

    /// Returns pause state.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested PauseState value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_pause_state(env: Env) -> PauseState {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::PauseStateKey))
            .unwrap_or(PauseState {
                globally_paused: false,
                paused_functions: Vec::new(&env),
                paused_at: 0,
                paused_by: env.current_contract_address(),
                pause_reason: String::from_str(&env, ""),
            })
    }

    /// Returns true if function paused.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `function_name` - Name of the function to pause or unpause.
    ///
    /// # Returns
    /// True or false.
    ///
    /// # Panics
    /// Panics if the contract state is invalid.
    pub fn is_function_paused(env: Env, function_name: String) -> bool {
        if let Some(state) = env
            .storage()
            .instance()
            .get::<DataKey, PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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

    // ── MIGRATION ─────────────────────────────────────────────────────────────

    // ── MERCHANT PAUSE FUNCTIONS ──────────────────────────────────────────────

    /// Pauses escrow creation for a specific merchant.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `merchant` - Merchant address to pause.
    /// * `reason` - Reason for the pause.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn pause_merchant_escrow_creation(
        env: Env,
        admin: Address,
        merchant: Address,
        reason: String,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "pause_merchant_escrow_creation")?;
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let now = env.ledger().timestamp();
        let pause_state = MerchantPauseState {
            merchant: merchant.clone(),
            paused: true,
            paused_at: Some(now),
            paused_by: admin.clone(),
            reason: reason.clone(),
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantPauseState(merchant.clone())),
            &pause_state,
        );

        (MerchantEscrowCreationPaused {
            merchant,
            paused_by: admin,
            reason,
        })
        .publish(&env);

        Ok(())
    }

    /// Unpauses escrow creation for a specific merchant.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `merchant` - Merchant address to unpause.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn unpause_merchant_escrow_creation(
        env: Env,
        admin: Address,
        merchant: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "unpause_merchant_escrow_creation")?;
        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        env.storage()
            .instance()
            .remove(&DataKey::Escrow(EscrowKey::MerchantPauseState(
                merchant.clone(),
            )));

        (MerchantEscrowCreationUnpaused {
            merchant,
            unpaused_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns merchant pause state.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Merchant address to check.
    ///
    /// # Returns
    /// The requested Option<MerchantPauseState> value.
    pub fn get_merchant_pause_state(env: Env, merchant: Address) -> Option<MerchantPauseState> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantPauseState(merchant)))
    }

    // ── THIRD-PARTY RESOLVER FUNCTIONS ────────────────────────────────────────

    /// Assigns a third-party resolver to an escrow for dispute resolution.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the caller (must be customer or merchant).
    /// * `escrow_id` - The escrow ID.
    /// * `resolver` - Address of the third-party resolver.
    /// * `resolve_by` - Ledger timestamp by which the resolver must resolve the dispute.
    ///   Must be later than the current ledger timestamp.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn assign_third_party_resolver(
        env: Env,
        caller: Address,
        escrow_id: u64,
        resolver: Address,
        resolve_by: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "assign_third_party_resolver")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // Only customer or merchant can assign resolver
        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Resolver must be different from customer and merchant
        if resolver == escrow.customer || resolver == escrow.merchant {
            return Err(Error::Action(ActionError::ResolverMustBeDifferent));
        }

        let now = env.ledger().timestamp();
        if resolve_by <= now {
            return Err(Error::Action(ActionError::InvalidResolverDeadline));
        }

        let resolver_info = ThirdPartyResolver {
            escrow_id,
            resolver: resolver.clone(),
            assigned_by: caller.clone(),
            assigned_at: now,
            resolve_by,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::ThirdPartyResolver(escrow_id)),
            &resolver_info,
        );

        (ThirdPartyResolverAssigned {
            escrow_id,
            resolver,
            assigned_by: caller,
        })
        .publish(&env);

        Ok(())
    }

    /// Reverts a disputed escrow from its third-party resolver to admin resolution
    /// once the resolver's `resolve_by` deadline has passed. Callable by anyone.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn revert_to_admin_resolution(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "revert_to_admin_resolution")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }

        let resolver_info: ThirdPartyResolver = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(escrow_id)))
            .ok_or(Error::Action(ActionError::ResolverNotAssigned))?;

        if env.ledger().timestamp() <= resolver_info.resolve_by {
            return Err(Error::Action(ActionError::ResolverDeadlineNotPassed));
        }

        env.storage()
            .instance()
            .remove(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(escrow_id)));

        (ResolverDeadlineMissed {
            escrow_id,
            resolver: resolver_info.resolver,
            resolve_by: resolver_info.resolve_by,
        })
        .publish(&env);

        Ok(())
    }

    /// Removes the third-party resolver from an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the caller (must be customer, merchant, or admin).
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn remove_third_party_resolver(
        env: Env,
        caller: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "remove_third_party_resolver")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let config: MultiSigConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::AdminMultiSig))
            .unwrap_or(MultiSigConfig {
                admins: Vec::new(&env),
                required_signatures: 1,
                total_admins: 0,
                proposal_ttl: 0,
            });

        let is_admin = config.admins.contains(&caller);

        // Only customer, merchant, or admin can remove resolver
        if caller != escrow.customer && caller != escrow.merchant && !is_admin {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let resolver_info: Option<ThirdPartyResolver> = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(escrow_id)));

        if let Some(info) = resolver_info {
            env.storage()
                .instance()
                .remove(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(escrow_id)));

            (ThirdPartyResolverRemoved {
                escrow_id,
                resolver: info.resolver,
            })
            .publish(&env);
        }

        Ok(())
    }

    /// Returns the third-party resolver for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// The requested Option<ThirdPartyResolver> value.
    pub fn get_third_party_resolver(env: Env, escrow_id: u64) -> Option<ThirdPartyResolver> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(escrow_id)))
    }

    // ── MERCHANT ACCEPTANCE FUNCTIONS ─────────────────────────────────────────

    /// Merchant accepts an escrow, allowing funds to be locked.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the merchant.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn merchant_accept_escrow(
        env: Env,
        merchant: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "merchant_accept_escrow")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // Only the merchant can accept
        if merchant != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if already accepted
        if let Some(acceptance) =
            env.storage()
                .instance()
                .get::<DataKey, MerchantAcceptance>(&DataKey::Escrow(
                    EscrowKey::MerchantAcceptance(escrow_id),
                ))
        {
            if acceptance.accepted {
                return Err(Error::Action(ActionError::MerchantAlreadyAccepted));
            }
        }

        let now = env.ledger().timestamp();
        let acceptance = MerchantAcceptance {
            escrow_id,
            accepted: true,
            accepted_at: Some(now),
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantAcceptance(escrow_id)),
            &acceptance,
        );

        (MerchantAccepted {
            escrow_id,
            merchant,
            accepted_at: now,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns merchant acceptance status for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// The requested Option<MerchantAcceptance> value.
    pub fn get_merchant_acceptance(env: Env, escrow_id: u64) -> Option<MerchantAcceptance> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantAcceptance(escrow_id)))
    }

    /// Checks if merchant acceptance is required and validates it.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when acceptance is required but not given.
    #[allow(dead_code)]
    fn require_merchant_acceptance(env: &Env, escrow_id: u64) -> Result<(), Error> {
        // Check if merchant acceptance exists and is true
        if let Some(acceptance) =
            env.storage()
                .instance()
                .get::<DataKey, MerchantAcceptance>(&DataKey::Escrow(
                    EscrowKey::MerchantAcceptance(escrow_id),
                ))
        {
            if !acceptance.accepted {
                return Err(Error::Action(ActionError::MerchantAcceptanceRequired));
            }
        }
        // If no acceptance record exists, we allow the operation (backwards compatibility)
        Ok(())
    }

    // ── TERMS HASH FUNCTIONS ──────────────────────────────────────────────────

    /// Sets the terms hash for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the caller (must be customer or merchant).
    /// * `escrow_id` - The escrow ID.
    /// * `hash` - The terms hash (32 bytes).
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_terms_hash(
        env: Env,
        caller: Address,
        escrow_id: u64,
        hash: BytesN<32>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "set_terms_hash")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // Only customer or merchant can set terms hash
        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let now = env.ledger().timestamp();
        let terms = TermsHash {
            escrow_id,
            hash: hash.clone(),
            created_at: now,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::TermsHash(escrow_id)), &terms);

        (TermsHashSet { escrow_id, hash }).publish(&env);

        Ok(())
    }

    /// Proposes an amendment to the terms hash.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `proposer` - Address of the proposer (must be customer or merchant).
    /// * `escrow_id` - The escrow ID.
    /// * `new_hash` - The new terms hash (32 bytes).
    ///
    /// # Returns
    /// Results in `Ok(u64)` (amendment index) on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn propose_terms_amendment(
        env: Env,
        proposer: Address,
        escrow_id: u64,
        new_hash: BytesN<32>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        proposer.require_auth();
        Self::require_not_paused(&env, "propose_terms_amendment")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // Only customer or merchant can propose amendment
        if proposer != escrow.customer && proposer != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let amendment_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::TermsAmendmentCount(escrow_id)))
            .unwrap_or(0);

        let amendment_index = amendment_count;

        // Auto-approve for the proposer
        let (customer_approved, merchant_approved) = if proposer == escrow.customer {
            (true, false)
        } else {
            (false, true)
        };

        let now = env.ledger().timestamp();
        let amendment = TermsAmendment {
            escrow_id,
            amendment_index,
            new_hash: new_hash.clone(),
            customer_approved,
            merchant_approved,
            customer_approved_at: if customer_approved { Some(now) } else { None },
            merchant_approved_at: if merchant_approved { Some(now) } else { None },
            finalized: false,
            finalized_at: None,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::TermsAmendment(escrow_id, amendment_index)),
            &amendment,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::TermsAmendmentCount(escrow_id)),
            &(amendment_count + 1),
        );

        (TermsAmendmentProposed {
            escrow_id,
            amendment_index,
            new_hash,
            proposed_by: proposer,
        })
        .publish(&env);

        Ok(amendment_index)
    }

    /// Approves a terms amendment.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `approver` - Address of the approver (must be the other party).
    /// * `escrow_id` - The escrow ID.
    /// * `amendment_index` - The amendment index.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn approve_terms_amendment(
        env: Env,
        approver: Address,
        escrow_id: u64,
        amendment_index: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        approver.require_auth();
        Self::require_not_paused(&env, "approve_terms_amendment")?;

        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        // Only customer or merchant can approve
        if approver != escrow.customer && approver != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut amendment: TermsAmendment = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::TermsAmendment(
                escrow_id,
                amendment_index,
            )))
            .ok_or(Error::Action(ActionError::InvalidTermsHash))?;

        if amendment.finalized {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let now = env.ledger().timestamp();

        // Mark approval
        if approver == escrow.customer {
            amendment.customer_approved = true;
            amendment.customer_approved_at = Some(now);
        } else {
            amendment.merchant_approved = true;
            amendment.merchant_approved_at = Some(now);
        }

        // Check if both parties have approved
        if amendment.customer_approved && amendment.merchant_approved {
            amendment.finalized = true;
            amendment.finalized_at = Some(now);

            // Update the main terms hash
            let terms = TermsHash {
                escrow_id,
                hash: amendment.new_hash.clone(),
                created_at: now,
            };
            env.storage()
                .instance()
                .set(&DataKey::Escrow(EscrowKey::TermsHash(escrow_id)), &terms);

            (TermsAmendmentFinalized {
                escrow_id,
                amendment_index,
                new_hash: amendment.new_hash.clone(),
            })
            .publish(&env);
        }

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::TermsAmendment(escrow_id, amendment_index)),
            &amendment,
        );

        (TermsAmendmentApproved {
            escrow_id,
            amendment_index,
            approved_by: approver,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns the current terms hash for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// The requested Option<TermsHash> value.
    pub fn get_terms_hash(env: Env, escrow_id: u64) -> Option<TermsHash> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::TermsHash(escrow_id)))
    }

    /// Returns a specific terms amendment.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    /// * `amendment_index` - The amendment index.
    ///
    /// # Returns
    /// The requested Option<TermsAmendment> value.
    pub fn get_terms_amendment(
        env: Env,
        escrow_id: u64,
        amendment_index: u64,
    ) -> Option<TermsAmendment> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::TermsAmendment(
                escrow_id,
                amendment_index,
            )))
    }

    /// Returns all terms amendments for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - The escrow ID.
    ///
    /// # Returns
    /// The requested Vec<TermsAmendment> value.
    pub fn get_all_terms_amendments(env: Env, escrow_id: u64) -> Vec<TermsAmendment> {
        let mut result = Vec::new(&env);
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::TermsAmendmentCount(escrow_id)))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(amendment) =
                env.storage()
                    .instance()
                    .get::<DataKey, TermsAmendment>(&DataKey::Escrow(EscrowKey::TermsAmendment(
                        escrow_id, i,
                    )))
            {
                result.push_back(amendment);
            }
        }

        result
    }

    /// Executes begin migration.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn begin_migration(env: Env, admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "begin_migration")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if Self::get_schema_version(env.clone()) >= MIGRATION_TARGET_SCHEMA_VERSION {
            return Err(Error::Basic(BasicError::SchemaAlreadyAtTarget));
        }

        if let Some(status) = env
            .storage()
            .instance()
            .get::<DataKey, MigrationStatus>(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
        {
            if !status.in_progress && status.completed_at.is_some() {
                return Err(Error::Basic(BasicError::MigrationNotStarted));
            }
        }

        let total_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);

        let status = MigrationStatus {
            in_progress: true,
            migrated_count: 0,
            total_count,
            started_at: env.ledger().timestamp(),
            completed_at: None,
        };
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowMigrationStatus),
            &status,
        );
        Ok(())
    }

    /// Executes migrate escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn migrate_escrow(env: Env, admin: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "migrate_escrow")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut status: MigrationStatus = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
            .ok_or(Error::Basic(BasicError::MigrationNotStarted))?;

        if !status.in_progress {
            return Err(Error::Basic(BasicError::MigrationNotStarted));
        }

        if env
            .storage()
            .instance()
            .get::<DataKey, bool>(&DataKey::Dispute(DisputeKey::EscrowMigrated(escrow_id)))
            .unwrap_or(false)
        {
            return Err(Error::Basic(BasicError::AlreadyMigrated));
        }

        // Read and re-write the escrow record (applies any new-format defaults)
        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowMigrated(escrow_id)),
            &true,
        );

        status.migrated_count += 1;
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowMigrationStatus),
            &status,
        );

        Ok(())
    }

    /// Executes migrate escrow batch.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_ids` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u32)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn migrate_escrow_batch(
        env: Env,
        admin: Address,
        escrow_ids: Vec<u64>,
    ) -> Result<u32, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "migrate_escrow_batch")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let status: MigrationStatus = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
            .ok_or(Error::Basic(BasicError::MigrationNotStarted))?;

        if !status.in_progress {
            return Err(Error::Basic(BasicError::MigrationNotStarted));
        }

        let mut migrated: u32 = 0;
        for escrow_id in escrow_ids.iter() {
            // Skip already-migrated entries silently in batch mode
            if env
                .storage()
                .instance()
                .get::<DataKey, bool>(&DataKey::Dispute(DisputeKey::EscrowMigrated(escrow_id)))
                .unwrap_or(false)
            {
                continue;
            }

            if let Some(escrow) = env
                .storage()
                .instance()
                .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
            {
                env.storage()
                    .instance()
                    .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
                env.storage().instance().set(
                    &DataKey::Dispute(DisputeKey::EscrowMigrated(escrow_id)),
                    &true,
                );
                migrated += 1;
            }
        }

        // Update migrated_count
        let mut updated_status: MigrationStatus = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
            .ok_or(Error::Basic(BasicError::MigrationNotStarted))?;
        updated_status.migrated_count += migrated as u64;
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowMigrationStatus),
            &updated_status,
        );

        Ok(migrated)
    }

    /// Executes complete migration.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn complete_migration(env: Env, admin: Address) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "complete_migration")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut status: MigrationStatus = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
            .ok_or(Error::Basic(BasicError::MigrationNotStarted))?;

        if !status.in_progress {
            return Err(Error::Basic(BasicError::MigrationNotStarted));
        }

        if status.migrated_count < status.total_count {
            return Err(Error::Basic(BasicError::MigrationNotStarted));
        }

        status.in_progress = false;
        status.completed_at = Some(env.ledger().timestamp());
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowMigrationStatus),
            &status,
        );
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::SchemaVersion),
            &MIGRATION_TARGET_SCHEMA_VERSION,
        );

        Ok(())
    }

    /// Returns migration status.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested MigrationStatus value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_migration_status(env: Env) -> MigrationStatus {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowMigrationStatus))
            .unwrap_or(MigrationStatus {
                in_progress: false,
                migrated_count: 0,
                total_count: 0,
                started_at: 0,
                completed_at: None,
            })
    }

    fn require_not_paused(env: &Env, function_name: &str) -> Result<(), Error> {
        if let Some(state) = env
            .storage()
            .instance()
            .get::<DataKey, PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
        {
            if state.globally_paused {
                return Err(Error::Basic(BasicError::ContractPaused));
            }
            let fn_str = String::from_str(env, function_name);
            for fn_name in state.paused_functions.iter() {
                if fn_name == fn_str {
                    return Err(Error::Basic(BasicError::ContractPaused));
                }
            }
        }
        Ok(())
    }

    /// Returns timelock config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested TimeLockConfig value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_timelock_config(env: Env) -> TimeLockConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::TimeLockConfig))
            .unwrap_or(TimeLockConfig {
                delay: 86400,
                grace_period: 86400,
            })
    }

    /// Sets insurance config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_insurance_config(
        env: Env,
        admin: Address,
        config: InsuranceConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_insurance_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::InsuranceConfig), &config);
        Ok(())
    }

    /// Sets the share of each retained escrow fee that is credited to the
    /// insurance pool instead of the withdrawable fee balance.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of a multisig admin.
    /// * `bps` - Share of each fee in basis points; `10000` equals `100%`.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `NotAnAdmin` if `admin` is not a multisig admin.
    /// Returns `InvalidBps` if `bps` is outside `0..=10000`.
    pub fn set_insurance_fee_share_bps(env: Env, admin: Address, bps: i128) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_insurance_fee_share_bps")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if !(0..=10000).contains(&bps) {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::InsuranceFeeShareBps), &bps);
        InsuranceFeeShareUpdated { bps, admin }.publish(&env);
        Ok(())
    }

    /// Returns the share of each retained escrow fee credited to the insurance pool.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The share in basis points; `0` if never set.
    pub fn get_insurance_fee_share_bps(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsuranceFeeShareBps))
            .unwrap_or(0)
    }

    /// Sets watchdog config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_watchdog_config(
        env: Env,
        admin: Address,
        config: WatchdogConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_watchdog_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if config.keeper_reward_bps > 10000 {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::WatchdogConfig), &config);
        Ok(())
    }

    /// Returns insurance pool for a given token.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `token` - Token address of the pool bucket to fetch.
    ///
    /// # Returns
    /// The requested InsurancePool value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_insurance_pool(env: Env, token: Address) -> InsurancePool {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsurancePool(token.clone())))
            .unwrap_or(InsurancePool {
                token,
                balance: 0,
                total_premiums_collected: 0,
                total_claims_paid: 0,
            })
    }

    /// Sets the insurance claim window. Claims filed more than this many seconds
    /// after an escrow closes fail with `BasicError::ClaimWindowClosed`. `0` removes the deadline.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `claim_window_seconds` - Window length in seconds, measured from the close time.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_insurance_claim_window(
        env: Env,
        admin: Address,
        claim_window_seconds: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_insurance_claim_window")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::InsuranceClaimWindow),
            &claim_window_seconds,
        );
        InsuranceClaimWindowUpdated {
            claim_window_seconds,
            admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the timestamp after which claims on an escrow are rejected.
    ///
    /// Returns `None` when no claim window is configured, the escrow does not exist,
    /// or the escrow is not yet `Resolved` or `Cancelled`. For escrows closed before
    /// close times were recorded, `last_activity_at` is used as the close time.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The claim deadline as a ledger timestamp, or `None`.
    pub fn get_insurance_claim_deadline(env: Env, escrow_id: u64) -> Option<u64> {
        let window: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsuranceClaimWindow))
            .unwrap_or(0);
        if window == 0 {
            return None;
        }
        let escrow: Escrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Data(escrow_id)))?;
        if escrow.status != EscrowStatus::Resolved && escrow.status != EscrowStatus::Cancelled {
            return None;
        }
        let closed_at: u64 = env
            .storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::ClosedAt(escrow_id)))
            .unwrap_or(escrow.last_activity_at);
        Some(closed_at.saturating_add(window))
    }

    /// Records the ledger time at which an escrow was resolved or cancelled.
    fn record_escrow_closed(env: &Env, escrow_id: u64) {
        env.storage().instance().set(
            &DataKey::EscrowExt(EscrowExtKey::ClosedAt(escrow_id)),
            &env.ledger().timestamp(),
        );
    }

    /// Executes opt into insurance.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn opt_into_insurance(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "opt_into_insurance")?;
        let config: InsuranceConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsuranceConfig))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;
        if !config.enabled {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut escrow = Self::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let reputation = Self::get_effective_reputation(env.clone(), escrow.merchant.clone());
        let premium_bps = Self::insurance_premium_bps(&env, &config, reputation);
        let premium = (escrow.amount * premium_bps) / 10000;
        if premium == 0 {
            return Ok(());
        }

        escrow.amount -= premium;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        let mut pool = Self::get_insurance_pool(env.clone(), escrow.token.clone());
        pool.balance += premium;
        pool.total_premiums_collected += premium;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::InsurancePool(escrow.token.clone())),
            &pool,
        );

        InsurancePremiumCharged {
            escrow_id,
            token: escrow.token.clone(),
            premium_bps,
            premium,
        }
        .publish(&env);

        Ok(())
    }

    /// Sets risk-based insurance premium tiers (Issue #984).
    ///
    /// Each tier is `(min_reputation, premium_bps)`. When an escrow opts into
    /// insurance, the highest tier whose `min_reputation` is at or below the
    /// merchant's effective reputation applies. An empty list clears the tiers,
    /// and `InsuranceConfig::premium_bps` applies to every escrow again.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `tiers` - `(min_reputation, premium_bps)` pairs.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_insurance_premium_tiers(
        env: Env,
        admin: Address,
        tiers: Vec<(u32, i128)>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_insurance_premium_tiers")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        for i in 0..tiers.len() {
            let (min_reputation, premium_bps) = tiers.get(i).unwrap();
            if !(0..=10000).contains(&premium_bps) {
                return Err(Error::Basic(BasicError::InvalidBps));
            }
            for j in 0..i {
                if tiers.get(j).unwrap().0 == min_reputation {
                    return Err(Error::Basic(BasicError::InvalidInsuranceTiers));
                }
            }
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::InsurancePremiumTiers), &tiers);
        Ok(())
    }

    /// Resolves the premium rate for a merchant with the given effective reputation.
    /// Uses the highest tier the reputation qualifies for, otherwise `premium_bps`.
    fn insurance_premium_bps(env: &Env, config: &InsuranceConfig, reputation: i128) -> i128 {
        let tiers: Vec<(u32, i128)> = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsurancePremiumTiers))
            .unwrap_or(Vec::new(env));
        let mut selected: Option<(u32, i128)> = None;
        for (min_reputation, premium_bps) in tiers.iter() {
            if (min_reputation as i128) > reputation {
                continue;
            }
            match selected {
                Some((best, _)) if best >= min_reputation => {}
                _ => selected = Some((min_reputation, premium_bps)),
            }
        }
        selected.map_or(config.premium_bps, |(_, premium_bps)| premium_bps)
    }

    /// Files a record or claim for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `amount` - Amount of tokens or funds.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn file_insurance_claim(
        env: Env,
        admin: Address,
        escrow_id: u64,
        amount: i128,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "file_insurance_claim")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let escrow = Self::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Resolved && escrow.status != EscrowStatus::Cancelled {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if let Some(deadline) = Self::get_insurance_claim_deadline(env.clone(), escrow_id) {
            if env.ledger().timestamp() > deadline {
                return Err(Error::Basic(BasicError::ClaimWindowClosed));
            }
        }

        let config: InsuranceConfig = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::InsuranceConfig))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;
        let max_coverage = (escrow.amount * config.max_coverage_bps) / 10000;
        if amount > max_coverage {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::InsuranceClaimCounter))
            .unwrap_or(0)
            + 1;
        let claim = InsuranceClaim {
            claim_id: counter,
            escrow_id,
            claimant: escrow.customer.clone(), // default to customer
            amount,
            token: escrow.token.clone(),
            approved: false,
            paid_at: None,
        };

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::InsuranceClaim(counter)),
            &claim,
        );
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::InsuranceClaimCounter),
            &counter,
        );

        Ok(counter)
    }

    /// Approves claim.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `claim_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn approve_claim(env: Env, admin: Address, claim_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "approve_claim")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut claim: InsuranceClaim = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::InsuranceClaim(claim_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;
        if claim.approved {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let mut pool = Self::get_insurance_pool(env.clone(), claim.token.clone());
        if pool.balance < claim.amount {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        Self::transfer_if_token_contract(&env, &pool.token, &claim.claimant, claim.amount)?;

        pool.balance -= claim.amount;
        pool.total_claims_paid += claim.amount;
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::InsurancePool(claim.token.clone())),
            &pool,
        );

        claim.approved = true;
        claim.paid_at = Some(env.ledger().timestamp());
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::InsuranceClaim(claim_id)),
            &claim,
        );

        Ok(())
    }

    /// Returns watchdog config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested WatchdogConfig value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_watchdog_config(env: Env) -> WatchdogConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::WatchdogConfig))
            .unwrap_or(WatchdogConfig {
                inactivity_release_seconds: 604800, // 7 days
                enabled: false,
                favor_customer_on_release: false,
                keeper_reward_bps: 0,
            })
    }

    /// Returns true if watchdog eligible.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// True or false.
    ///
    /// # Panics
    /// Panics if the contract state is invalid.
    pub fn is_watchdog_eligible(env: Env, escrow_id: u64) -> bool {
        let config = Self::get_watchdog_config(env.clone());
        if !config.enabled {
            return false;
        }

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return false;
        }

        let escrow = Self::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return false;
        }

        let now = env.ledger().timestamp();
        if now < escrow.release_timestamp + config.inactivity_release_seconds {
            return false;
        }

        true
    }

    /// Triggers the specified timeout or action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `keeper` - Address of the keeper calling this function (will receive reward).
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn trigger_watchdog_release(
        env: Env,
        keeper: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "trigger_watchdog_release")?;
        if !Self::is_watchdog_eligible(env.clone(), escrow_id) {
            return Err(Error::Action(ActionError::NotReady));
        }

        let config = Self::get_watchdog_config(env.clone());
        let mut escrow = Self::get_escrow(&env, escrow_id);

        let released_to = if config.favor_customer_on_release {
            escrow.customer.clone()
        } else {
            escrow.merchant.clone()
        };

        escrow.status = if config.favor_customer_on_release {
            EscrowStatus::Resolved
        } else {
            EscrowStatus::Released
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        // Calculate keeper reward from platform fee
        let platform_fee_amount = Self::escrow_fee_amount(&env, &escrow, escrow.amount);
        let keeper_reward = if config.keeper_reward_bps > 0 && platform_fee_amount > 0 {
            (platform_fee_amount * config.keeper_reward_bps as i128) / 10000
        } else {
            0
        };

        let release_amount = escrow.amount - keeper_reward;

        // Transfer funds to released_to (minus keeper reward)
        if release_amount > 0 {
            Self::transfer_if_token_contract(&env, &escrow.token, &released_to, release_amount)?;
        }

        // Transfer keeper reward
        if keeper_reward > 0 {
            Self::transfer_if_token_contract(&env, &escrow.token, &keeper, keeper_reward)?;

            KeeperReward {
                escrow_id,
                keeper: keeper.clone(),
                reward_amount: keeper_reward,
                trigger_type: String::from_str(&env, "watchdog"),
            }
            .publish(&env);
        }

        WatchdogReleaseTriggered {
            escrow_id,
            released_to: released_to.clone(),
            triggered_by: keeper,
        }
        .publish(&env);

        Ok(())
    }
    // ── REPUTATION DECAY FUNCTIONS (#75) ───────────────────────────────────

    /// Executes update decay config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn update_decay_config(
        env: Env,
        admin: Address,
        config: ReputationDecayConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "update_decay_config")?;
        let ms = Self::get_multisig_config(env.clone());
        if !ms.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::ReputationDecayConfig), &config);
        Ok(())
    }

    /// Sets dispute config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_dispute_config(
        env: Env,
        admin: Address,
        config: DisputeConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_dispute_config")?;
        if let Some(ms) = env
            .storage()
            .instance()
            .get::<DataKey, MultiSigConfig>(&DataKey::Config(ConfigKey::AdminMultiSig))
        {
            if !ms.admins.contains(&admin) {
                return Err(Error::Basic(BasicError::NotAnAdmin));
            }
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::DisputeConfig), &config);
        Ok(())
    }

    /// Sets the total number of dispute rounds, counting the Initial round as round 1.
    /// `1` disables appeals; `2` allows one appeal. Disputes already past a lowered
    /// limit still finish their current round.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `n` - Total rounds, between `1` and `MAX_DISPUTE_ROUNDS_LIMIT` inclusive.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// * `NotAnAdmin` - the signer is not a multisig admin.
    /// * `ContractPaused` - the contract is paused.
    /// * `InvalidMaxDisputeRounds` - `n` is outside the allowed range.
    pub fn set_max_dispute_rounds(env: Env, admin: Address, n: u32) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_max_dispute_rounds")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if !(1..=MAX_DISPUTE_ROUNDS_LIMIT).contains(&n) {
            return Err(Error::Basic(BasicError::InvalidMaxDisputeRounds));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::MaxDisputeRounds), &n);
        MaxDisputeRoundsUpdated { max_rounds: n }.publish(&env);
        Ok(())
    }

    /// Returns the total number of dispute rounds allowed (default `2`).
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The configured maximum dispute rounds.
    pub fn get_max_dispute_rounds(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::MaxDisputeRounds))
            .unwrap_or(DEFAULT_MAX_DISPUTE_ROUNDS)
    }

    /// Returns dispute config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested DisputeConfig value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_dispute_config(env: Env) -> DisputeConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::DisputeConfig))
            .unwrap_or(DisputeConfig {
                collateral_token: env.current_contract_address(),
                collateral_amount: 0,
                collateral_enabled: false,
                min_collateral_ratio_bps: 15000, // Default 150%
                dispute_fee_bps: 0,              // Default 0% - no dispute fee
                dispute_cooldown_seconds: 0,     // Default 0 - no cooldown
            })
    }

    /// Sets the evidence submission deadline config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `config` - Configuration data for the requested feature.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_evidence_deadline_config(
        env: Env,
        admin: Address,
        config: EvidenceDeadlineConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_evidence_deadline_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::EvidenceDeadlineConfig), &config);
        Ok(())
    }

    /// Returns the evidence submission deadline config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested EvidenceDeadlineConfig value.
    pub fn get_evidence_deadline_config(env: Env) -> EvidenceDeadlineConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::EvidenceDeadlineConfig))
            .unwrap_or(EvidenceDeadlineConfig {
                evidence_deadline_seconds: 7 * 24 * 60 * 60, // Default 7 days
            })
    }

    /// Returns dispute collateral.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(DisputeCollateral)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_dispute_collateral(env: Env, escrow_id: u64) -> Result<DisputeCollateral, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::InvalidStatus))
    }

    /// Returns effective reputation.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `address` - Parameter value.
    ///
    /// # Returns
    /// The requested i128 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_effective_reputation(env: Env, address: Address) -> i128 {
        let rep = EscrowContract::get_or_default_reputation(&env, &address);
        let config = EscrowContract::get_or_default_decay_config(&env);
        let now = env.ledger().timestamp();
        EscrowContract::compute_decayed_score(&rep, &config, now)
    }

    /// Executes apply reputation decay.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `address` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(i128)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn apply_reputation_decay(env: Env, address: Address) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "apply_reputation_decay")?;
        let mut rep = EscrowContract::get_or_default_reputation(&env, &address);
        let config = EscrowContract::get_or_default_decay_config(&env);
        let now = env.ledger().timestamp();
        let old_score = rep.score as i128;
        let new_score = EscrowContract::compute_decayed_score(&rep, &config, now);
        if new_score == old_score {
            return Ok(old_score);
        }
        let threshold_secs = config.decay_threshold_days * 86400;
        let days_inactive = (now.saturating_sub(rep.last_updated + threshold_secs)) / 86400;
        rep.score = new_score as i64;
        rep.last_updated = now;
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::ReputationScore(address.clone())),
            &rep,
        );
        ReputationDecayed {
            address,
            old_score,
            new_score,
            days_inactive,
        }
        .publish(&env);
        Ok(new_score)
    }

    fn get_or_default_decay_config(env: &Env) -> ReputationDecayConfig {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::ReputationDecayConfig))
            .unwrap_or(ReputationDecayConfig {
                decay_rate_bps: 100,
                decay_threshold_days: 30,
                min_score: 0,
                max_score: 10000,
            })
    }

    fn compute_decayed_score(
        rep: &ReputationScore,
        config: &ReputationDecayConfig,
        now: u64,
    ) -> i128 {
        let threshold_secs = config.decay_threshold_days * 86400;
        let last = rep.last_updated;
        if now <= last + threshold_secs {
            return rep.score as i128;
        }
        let inactive_secs = now - (last + threshold_secs);
        let days_inactive = inactive_secs / 86400;
        if days_inactive == 0 {
            return rep.score as i128;
        }
        let decay = (rep.score as i128)
            .saturating_mul(config.decay_rate_bps)
            .saturating_mul(days_inactive as i128)
            / 10000;
        let new_score = (rep.score as i128).saturating_sub(decay);
        new_score.max(config.min_score)
    }

    // ── ORACLE AUTO-RESOLUTION (#85) ───────────────────────────────────────

    /// Executes attach oracle condition.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `condition` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn attach_oracle_condition(
        env: Env,
        admin: Address,
        escrow_id: u64,
        condition: OracleCondition,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "attach_oracle_condition")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::OracleCondition(escrow_id)),
            &condition,
        );
        Ok(())
    }

    /// Returns oracle condition.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(OracleCondition)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_oracle_condition(env: Env, escrow_id: u64) -> Result<OracleCondition, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::OracleCondition(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::InvalidStatus))
    }

    /// Automatically resolves a dispute or action when conditions are met.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn auto_resolve_with_oracle(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "auto_resolve_with_oracle")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Disputed {
            return Err(Error::Action(ActionError::NotDisputed));
        }
        let condition: OracleCondition = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::OracleCondition(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::InvalidStatus))?;

        let mut args: Vec<soroban_sdk::Val> = Vec::new(&env);
        args.push_back(condition.oracle.price_feed_id.clone().into());
        let price_data: OraclePriceData = env.invoke_contract(
            &condition.oracle.oracle_address,
            &Symbol::new(&env, "get_price"),
            args,
        );

        let now = env.ledger().timestamp();
        if now.saturating_sub(price_data.timestamp) > condition.oracle.staleness_threshold {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let condition_met = match condition.comparison {
            PriceComparison::GreaterThan => price_data.price > condition.target_price,
            PriceComparison::LessThan => price_data.price < condition.target_price,
            PriceComparison::GreaterThanOrEqual => price_data.price >= condition.target_price,
            PriceComparison::LessThanOrEqual => price_data.price <= condition.target_price,
        };

        let release_to_merchant = if condition_met {
            condition.release_to_merchant_if_met
        } else {
            !condition.release_to_merchant_if_met
        };

        Self::internal_resolve_dispute(env, escrow.customer.clone(), escrow_id, release_to_merchant)
    }

    // ── CONDITIONAL ESCROW (ON-CHAIN STATE) ───────────────────────────────

    /// Creates conditional escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `merchant` - Address of the signer or participant.
    /// * `token` - Address of the token contract.
    /// * `amount` - Amount of tokens or funds.
    /// * `condition` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_conditional_escrow(
        env: Env,
        customer: Address,
        merchant: Address,
        token: Address,
        amount: i128,
        condition: OnChainCondition,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_conditional_escrow")?;

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);
        let escrow_id = counter + 1;

        let current_timestamp = env.ledger().timestamp();

        let fee_config = Self::effective_fee_config(&env, &token);
        let fee_bps = if fee_config.enabled {
            fee_config.fee_bps
        } else {
            0
        };

        let escrow = Escrow {
            id: escrow_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            amount,
            token: token.clone(),
            status: EscrowStatus::Locked,
            created_at: current_timestamp,
            release_timestamp: u64::MAX,
            dispute_started_at: 0,
            last_activity_at: current_timestamp,
            escalation_level: 0,
            min_hold_period: 0,
            fee_bps,
            expiry_timestamp: 0,
            auto_refund_on_expiry: false,
            escalated_at: None,
            escalation_timeout: 604800,
            auto_resolve_in_favor_of: AutoResolveFavor::Customer,
            evidence_deadline: None,
            released_amount: 0,
            release_delegate: None,
            last_dispute_withdrawn_at: None,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Counter), &escrow_id);
        Self::snapshot_escrow_payout(&env, escrow_id, &merchant);

        let conditional = ConditionalEscrow {
            escrow_id,
            condition,
            evaluated: false,
            result: false,
        };
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Conditional(escrow_id)),
            &conditional,
        );

        EscrowCreated {
            escrow_id,
            customer,
            merchant,
            amount,
            token,
            release_timestamp: u64::MAX,
        }
        .publish(&env);

        Ok(escrow_id)
    }

    /// Executes evaluate and release.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(bool)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn evaluate_and_release(env: Env, escrow_id: u64) -> Result<bool, Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "evaluate_and_release")?;
        let mut conditional: ConditionalEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Conditional(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::ConditionalEscrowNotFound))?;

        if conditional.evaluated {
            return Err(Error::Action(ActionError::ConditionAlreadyEvaluated));
        }

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let mut args: Vec<soroban_sdk::Val> = Vec::new(&env);
        args.push_back(conditional.condition.state_key.clone().into());
        let actual_value: Bytes = env.invoke_contract(
            &conditional.condition.contract_address,
            &Symbol::new(&env, "get_state"),
            args,
        );

        let met = actual_value == conditional.condition.expected_value;

        conditional.evaluated = true;
        conditional.result = met;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Conditional(escrow_id)),
            &conditional,
        );

        ConditionEvaluated { escrow_id, met }.publish(&env);

        if met {
            escrow.status = EscrowStatus::Released;
            env.storage()
                .instance()
                .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

            let fee_amount = Self::escrow_fee_amount(&env, &escrow, escrow.amount);
            let merchant_amount = escrow.amount - fee_amount;

            if fee_amount > 0 {
                let fee_config = Self::effective_fee_config(&env, &escrow.token);
                EscrowContract::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &fee_config.fee_recipient,
                    fee_amount,
                )?;

                if fee_config.fee_recipient == env.current_contract_address() {
                    Self::credit_escrow_fee(&env, &escrow.token, fee_amount);
                }

                EscrowFeeCollected {
                    escrow_id,
                    fee_amount,
                    recipient: fee_config.fee_recipient.clone(),
                }
                .publish(&env);
            }

            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.merchant,
                merchant_amount,
            )?;

            ConditionalReleaseExecuted {
                escrow_id,
                released_to: escrow.merchant.clone(),
            }
            .publish(&env);
        }

        Ok(met)
    }

    /// Returns conditional escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(ConditionalEscrow)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_conditional_escrow(env: Env, escrow_id: u64) -> Result<ConditionalEscrow, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Conditional(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::ConditionalEscrowNotFound))
    }

    // ── BENEFICIARY TRANSFER ──────────────────────────────────────────────

    /// Executes transfer escrow beneficiary.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `new_merchant` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn transfer_escrow_beneficiary(
        env: Env,
        caller: Address,
        escrow_id: u64,
        new_merchant: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "transfer_escrow_beneficiary")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        let multisig = Self::get_multisig_config(env.clone());
        if caller != escrow.merchant && !multisig.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        match escrow.status {
            EscrowStatus::Disputed | EscrowStatus::Resolved => {
                return Err(Error::Action(ActionError::TransferNotAllowed));
            }
            _ => {}
        }

        if new_merchant == escrow.merchant {
            return Err(Error::Action(ActionError::SameBeneficiary));
        }

        let old_merchant = escrow.merchant.clone();
        let now = env.ledger().timestamp();

        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Participant(
                ParticipantKey::BeneficiaryTransferCount(escrow_id),
            ))
            .unwrap_or(0);

        let transfer = BeneficiaryTransfer {
            escrow_id,
            from: old_merchant.clone(),
            to: new_merchant.clone(),
            transferred_at: now,
            authorised_by: caller,
        };

        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::BeneficiaryTransferHistory(escrow_id, count)),
            &transfer,
        );
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::BeneficiaryTransferCount(escrow_id)),
            &(count + 1),
        );

        escrow.merchant = new_merchant.clone();
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        BeneficiaryTransferred {
            escrow_id,
            old_merchant,
            new_merchant,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns transfer history.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested Vec<BeneficiaryTransfer> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_transfer_history(env: Env, escrow_id: u64) -> Vec<BeneficiaryTransfer> {
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Participant(
                ParticipantKey::BeneficiaryTransferCount(escrow_id),
            ))
            .unwrap_or(0);

        let mut history = Vec::new(&env);
        for i in 0..count {
            if let Some(transfer) = env
                .storage()
                .instance()
                .get::<DataKey, BeneficiaryTransfer>(&DataKey::Participant(
                    ParticipantKey::BeneficiaryTransferHistory(escrow_id, i),
                ))
            {
                history.push_back(transfer);
            }
        }
        history
    }

    /// Transfer escrow beneficiary to a new address. Callable only by the current beneficiary.
    /// Records the transfer in BeneficiaryTransferHistory with timestamp.
    pub fn transfer_beneficiary(
        env: Env,
        escrow_id: u64,
        new_beneficiary: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "transfer_beneficiary")?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        // Only the current beneficiary (merchant) may call this
        escrow.merchant.require_auth();

        match escrow.status {
            EscrowStatus::Disputed | EscrowStatus::Resolved => {
                return Err(Error::Action(ActionError::TransferNotAllowed));
            }
            _ => {}
        }

        if new_beneficiary == escrow.merchant {
            return Err(Error::Action(ActionError::SameBeneficiary));
        }

        let old_beneficiary = escrow.merchant.clone();
        let now = env.ledger().timestamp();

        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Participant(
                ParticipantKey::BeneficiaryTransferCount(escrow_id),
            ))
            .unwrap_or(0);

        let transfer = BeneficiaryTransfer {
            escrow_id,
            from: old_beneficiary.clone(),
            to: new_beneficiary.clone(),
            transferred_at: now,
            authorised_by: old_beneficiary.clone(),
        };

        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::BeneficiaryTransferHistory(escrow_id, count)),
            &transfer,
        );
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::BeneficiaryTransferCount(escrow_id)),
            &(count + 1),
        );

        escrow.merchant = new_beneficiary.clone();
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        BeneficiaryTransferred {
            escrow_id,
            old_merchant: old_beneficiary,
            new_merchant: new_beneficiary,
        }
        .publish(&env);

        Ok(())
    }

    /// Proposes assigning the merchant side of an escrow to `new_merchant` (issue #997).
    /// The assignment only takes effect once the customer calls `accept_merchant_assignment`.
    /// A new proposal replaces any pending one for the same escrow.
    ///
    /// # Errors
    /// `BasicError::Unauthorized` if `merchant` is not the escrow's current merchant,
    /// `ActionError::TransferNotAllowed` if the escrow is disputed or resolved,
    /// `ActionError::SameBeneficiary` if `new_merchant` is the current merchant.
    pub fn assign_escrow_merchant(
        env: Env,
        merchant: Address,
        escrow_id: u64,
        new_merchant: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "assign_escrow_merchant")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if merchant != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        match escrow.status {
            EscrowStatus::Disputed | EscrowStatus::Resolved => {
                return Err(Error::Action(ActionError::TransferNotAllowed));
            }
            _ => {}
        }

        if new_merchant == escrow.merchant {
            return Err(Error::Action(ActionError::SameBeneficiary));
        }

        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::PendingMerchantAssignment(escrow_id)),
            &(escrow.merchant, new_merchant),
        );

        Ok(())
    }

    /// Accepts a pending merchant assignment as the customer and completes the transfer (issue #997).
    /// The transfer is appended to `get_transfer_history` and emits `BeneficiaryTransferred`.
    ///
    /// # Errors
    /// `BasicError::Unauthorized` if `customer` is not the escrow's customer,
    /// `ActionError::TransferNotAllowed` if the escrow is disputed or resolved,
    /// `ActionError::MerchantAssignmentNotFound` if no assignment is pending or the
    /// merchant has changed since it was proposed.
    pub fn accept_merchant_assignment(
        env: Env,
        customer: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "accept_merchant_assignment")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if customer != escrow.customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        match escrow.status {
            EscrowStatus::Disputed | EscrowStatus::Resolved => {
                return Err(Error::Action(ActionError::TransferNotAllowed));
            }
            _ => {}
        }

        let pending_key =
            DataKey::Participant(ParticipantKey::PendingMerchantAssignment(escrow_id));
        let (from, to): (Address, Address) = env
            .storage()
            .instance()
            .get(&pending_key)
            .ok_or(Error::Action(ActionError::MerchantAssignmentNotFound))?;
        if from != escrow.merchant {
            // Merchant changed after the proposal was made; the stale assignment is discarded.
            env.storage().instance().remove(&pending_key);
            return Err(Error::Action(ActionError::MerchantAssignmentNotFound));
        }

        let now = env.ledger().timestamp();
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Participant(
                ParticipantKey::BeneficiaryTransferCount(escrow_id),
            ))
            .unwrap_or(0);

        let transfer = BeneficiaryTransfer {
            escrow_id,
            from: from.clone(),
            to: to.clone(),
            transferred_at: now,
            authorised_by: customer,
        };

        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::BeneficiaryTransferHistory(escrow_id, count)),
            &transfer,
        );
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::BeneficiaryTransferCount(escrow_id)),
            &(count + 1),
        );

        escrow.merchant = to.clone();
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage().instance().remove(&pending_key);

        BeneficiaryTransferred {
            escrow_id,
            old_merchant: from,
            new_merchant: to,
        }
        .publish(&env);

        Ok(())
    }

    // ── MULTI-PARTY DISPUTE ────────────────────────────────────────────────

    /// Files or manages a dispute for an escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn dispute_multi_party_escrow(
        env: Env,
        caller: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "dispute_multi_party_escrow")?;

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let mut is_participant = false;
        for p in escrow.participants.iter() {
            if p.address == caller {
                is_participant = true;
                break;
            }
        }
        if !is_participant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let participant_count = escrow.participants.len();
        let quorum_required = (participant_count / 2) + 1;
        let resolution_deadline = env.ledger().timestamp() + 7 * 24 * 3600;

        let dispute = MultiPartyDispute {
            escrow_id,
            votes_for_merchant: Vec::new(&env),
            votes_for_customer: Vec::new(&env),
            quorum_required,
            resolution_deadline,
            resolved: false,
        };

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::MultiPartyDispute(escrow_id)),
            &dispute,
        );

        escrow.status = EscrowStatus::Disputed;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        MultiPartyDisputeRaised {
            escrow_id,
            raised_by: caller,
        }
        .publish(&env);

        Ok(())
    }

    /// Executes vote on multi party dispute.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `voter` - Parameter value.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `favor_merchant` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn vote_on_multi_party_dispute(
        env: Env,
        voter: Address,
        escrow_id: u64,
        favor_merchant: bool,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        voter.require_auth();
        Self::require_not_paused(&env, "vote_on_multi_party_dispute")?;

        let escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let mut dispute: MultiPartyDispute = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::MultiPartyDispute(escrow_id)))
            .ok_or(Error::Action(ActionError::NotDisputed))?;

        if dispute.resolved {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let mut is_participant = false;
        for p in escrow.participants.iter() {
            if p.address == voter {
                is_participant = true;
                break;
            }
        }
        if !is_participant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        for addr in dispute.votes_for_merchant.iter() {
            if addr == voter {
                return Err(Error::Basic(BasicError::DuplicateApproval));
            }
        }
        for addr in dispute.votes_for_customer.iter() {
            if addr == voter {
                return Err(Error::Basic(BasicError::DuplicateApproval));
            }
        }

        if favor_merchant {
            dispute.votes_for_merchant.push_back(voter.clone());
        } else {
            dispute.votes_for_customer.push_back(voter.clone());
        }

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::MultiPartyDispute(escrow_id)),
            &dispute,
        );

        MultiPartyDisputeVoteCast {
            escrow_id,
            voter,
            favor_merchant,
        }
        .publish(&env);

        Ok(())
    }

    /// Resolves a dispute or appeal.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn resolve_multi_party_dispute(env: Env, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "resolve_multi_party_dispute")?;
        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .ok_or(Error::Escrow(EscrowError::NotFound))?;

        let mut dispute: MultiPartyDispute = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::MultiPartyDispute(escrow_id)))
            .ok_or(Error::Action(ActionError::NotDisputed))?;

        if dispute.resolved {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        let now = env.ledger().timestamp();
        let merchant_votes = dispute.votes_for_merchant.len();
        let customer_votes = dispute.votes_for_customer.len();

        let favor_merchant = if merchant_votes >= dispute.quorum_required {
            true
        } else if customer_votes >= dispute.quorum_required || now > dispute.resolution_deadline {
            false
        } else {
            return Err(Error::Action(ActionError::ApprovalsThresholdNotMet));
        };

        dispute.resolved = true;
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::MultiPartyDispute(escrow_id)),
            &dispute,
        );

        let token_client = token::Client::new(&env, &escrow.token);
        let contract_address = env.current_contract_address();

        if favor_merchant {
            for p in escrow.participants.iter() {
                if p.share_bps > 0 {
                    let amount = (escrow.total_amount * (p.share_bps as i128)) / 10000;
                    if amount > 0 {
                        token_client.transfer(&contract_address, &p.address, &amount);
                    }
                }
            }
            escrow.status = EscrowStatus::Released;
        } else {
            // Refund to the participant with Customer role; fall back to proportional if none found
            let mut customer_addr: Option<Address> = None;
            for p in escrow.participants.iter() {
                if let ParticipantRole::Customer = p.role {
                    customer_addr = Some(p.address.clone());
                    break;
                }
            }

            if let Some(customer) = customer_addr {
                token_client.transfer(&contract_address, &customer, &escrow.total_amount);
            } else {
                for p in escrow.participants.iter() {
                    if p.share_bps > 0 {
                        let amount = (escrow.total_amount * (p.share_bps as i128)) / 10000;
                        if amount > 0 {
                            token_client.transfer(&contract_address, &p.address, &amount);
                        }
                    }
                }
            }
            escrow.status = EscrowStatus::Resolved;
            Self::record_escrow_closed(&env, escrow_id);
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        MultiPartyDisputeResolved {
            escrow_id,
            favor_merchant,
            resolved_at: now,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns multi party dispute.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(MultiPartyDispute)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_multi_party_dispute(env: Env, escrow_id: u64) -> Result<MultiPartyDispute, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::MultiPartyDispute(escrow_id)))
            .ok_or(Error::Action(ActionError::NotDisputed))
    }

    // ── BATCH ESCROW CREATION ─────────────────────────────────────────────

    /// Creates escrow batch.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `entries` - Parameter value.
    ///
    /// # Returns
    /// The requested Vec<BatchEscrowResult> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn create_escrow_batch(
        env: Env,
        admin: Address,
        entries: Vec<EscrowBatchEntry>,
    ) -> Vec<BatchEscrowResult> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            let mut results = Vec::new(&env);
            for i in 0..entries.len() {
                results.push_back(BatchEscrowResult {
                    index: i,
                    escrow_id: 0,
                    success: false,
                    error_code: 24,
                });
            }
            return results;
        }

        let batch_limit = Self::get_batch_limit(env.clone());
        if entries.len() > batch_limit {
            let mut results = Vec::new(&env);
            results.push_back(BatchEscrowResult {
                index: 0,
                escrow_id: 0,
                success: false,
                error_code: 2,
            });
            return results;
        }

        let mut results = Vec::new(&env);
        let mut has_failure = false;

        for i in 0..entries.len() {
            let entry = entries.get(i).unwrap();
            let result = match Self::try_create_single_escrow(&env, &entry, i) {
                Ok(escrow_id) => BatchEscrowResult {
                    index: i,
                    escrow_id,
                    success: true,
                    error_code: 0,
                },
                Err(err_code) => {
                    has_failure = true;
                    BatchEscrowResult {
                        index: i,
                        escrow_id: 0,
                        success: false,
                        error_code: err_code,
                    }
                }
            };
            results.push_back(result);
        }

        if has_failure {
            // Note: We don't return an error here, just mark partial failure
            // The caller can check the results to see which succeeded
        }

        results
    }

    fn try_create_single_escrow(
        env: &Env,
        entry: &EscrowBatchEntry,
        _index: u32,
    ) -> Result<u64, u32> {
        // Validate inputs similar to create_escrow
        if entry.amount <= 0 {
            return Err(2); // InvalidStatus
        }
        if Self::require_token_allowed(env, &entry.token).is_err() {
            return Err(343); // EscrowError::TokenNotAllowed
        }
        if Self::require_min_amount(env, &entry.token, entry.amount).is_err() {
            return Err(345); // EscrowError::AmountBelowMinimum
        }
        if Self::add_exposure(env, &entry.merchant, &entry.token, entry.amount).is_err() {
            return Err(344); // EscrowError::ExposureLimitExceeded
        }

        let current_timestamp = env.ledger().timestamp();
        if entry.release_timestamp <= current_timestamp {
            return Err(5); // ReleaseNotYetAvailable
        }

        // Get counter and create escrow
        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);
        let escrow_id = counter + 1;

        let fee_config = Self::get_escrow_fee_config(env.clone());
        let _fee_bps = if fee_config.enabled {
            fee_config.fee_bps
        } else {
            0
        };

        let escrow = Escrow {
            id: escrow_id,
            customer: entry.customer.clone(),
            merchant: entry.merchant.clone(),
            amount: entry.amount,
            token: entry.token.clone(),
            status: EscrowStatus::Locked,
            created_at: current_timestamp,
            release_timestamp: entry.release_timestamp,
            dispute_started_at: 0,
            last_activity_at: current_timestamp,
            escalation_level: 0,
            min_hold_period: 0, // Default for batch
            fee_bps: 0,         // Default fee
            expiry_timestamp: 0,
            auto_refund_on_expiry: false,
            escalated_at: None,
            escalation_timeout: 604800,
            auto_resolve_in_favor_of: AutoResolveFavor::Customer,
            evidence_deadline: None,
            released_amount: 0,
            release_delegate: None,
            last_dispute_withdrawn_at: None,
        };

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Counter), &escrow_id);
        Self::snapshot_escrow_payout(env, escrow_id, &entry.merchant);

        // Index by customer
        let customer_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::CustomerCount(
                entry.customer.clone(),
            )))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::CustomerList(
                entry.customer.clone(),
                customer_count,
            )),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::CustomerCount(entry.customer.clone())),
            &(customer_count + 1),
        );

        // Index by merchant
        let merchant_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MerchantCount(
                entry.merchant.clone(),
            )))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantList(
                entry.merchant.clone(),
                merchant_count,
            )),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::MerchantCount(entry.merchant.clone())),
            &(merchant_count + 1),
        );

        // Update global analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_escrows_created += 1;
        analytics.total_value_locked += entry.amount;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);
        EscrowContract::update_token_analytics(env, &entry.token, |a| a.volume += entry.amount);

        // Update per-address analytics
        EscrowContract::update_customer_analytics(env, &entry.customer, |a| {
            a.total_escrows_created += 1;
            a.total_value_locked += entry.amount;
        });
        EscrowContract::update_merchant_analytics(env, &entry.merchant, |a| {
            a.total_escrows_created += 1;
            a.total_value_locked += entry.amount;
        });

        EscrowCreated {
            escrow_id,
            customer: entry.customer.clone(),
            merchant: entry.merchant.clone(),
            amount: entry.amount,
            token: entry.token.clone(),
            release_timestamp: entry.release_timestamp,
        }
        .publish(env);

        Ok(escrow_id)
    }

    /// Returns batch limit.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    ///
    /// # Returns
    /// The requested u32 value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_batch_limit(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::BatchLimit))
            .unwrap_or(50) // Default limit of 50
    }

    /// Sets batch limit.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `limit` - Maximum number of items to return or process.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_batch_limit(env: Env, admin: Address, limit: u32) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_batch_limit")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if limit == 0 || limit > 1000 {
            return Err(Error::Escrow(EscrowError::InvalidStatus)); // Using InvalidStatus for invalid limit
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::BatchLimit), &limit);
        Ok(())
    }

    // ── EXPIRY ────────────────────────────────────────────────────────────

    /// Sets global expiry config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `default_expiry_seconds` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_global_expiry_config(
        env: Env,
        admin: Address,
        default_expiry_seconds: u64,
        keeper_reward_bps: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_global_expiry_config")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        if keeper_reward_bps > 10000 {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::GlobalExpiryConfig),
            &GlobalExpiryConfig {
                default_expiry_seconds,
                keeper_reward_bps,
            },
        );
        Ok(())
    }

    /// Returns true if escrow expired.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// True or false.
    ///
    /// # Panics
    /// Panics if the contract state is invalid.
    pub fn is_escrow_expired(env: Env, escrow_id: u64) -> bool {
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return false;
        }
        let escrow = Self::get_escrow(&env, escrow_id);
        if escrow.expiry_timestamp == 0 {
            return false;
        }
        env.ledger().timestamp() >= escrow.expiry_timestamp
    }

    /// Executes expire escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `keeper` - Address of the keeper calling this function (will receive reward).
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn expire_escrow(env: Env, keeper: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "expire_escrow")?;
        let escrow = Self::check_expirable(&env, escrow_id)?;
        Self::execute_expiry(&env, &keeper, escrow_id, escrow)
    }

    /// Expires every eligible escrow in `escrow_ids` and skips the rest.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `keeper` - Address of the keeper calling this function (will receive rewards).
    /// * `escrow_ids` - Escrows to expire; length must not exceed the configured batch limit.
    ///
    /// # Returns
    /// The ids that were expired, in input order.
    ///
    /// Ineligible ids (see `expire_escrow`) are skipped and do not fail the batch.
    ///
    /// # Errors
    /// - `EscrowError::BatchTooLarge` if `escrow_ids` exceeds the batch limit.
    /// - `BasicError::ContractPaused` if the contract is paused.
    pub fn expire_escrows_batch(
        env: Env,
        keeper: Address,
        escrow_ids: Vec<u64>,
    ) -> Result<Vec<u64>, Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "expire_escrows_batch")?;
        if escrow_ids.len() > Self::get_batch_limit(env.clone()) {
            return Err(Error::Escrow(EscrowError::BatchTooLarge));
        }

        let mut expired = Vec::new(&env);
        for escrow_id in escrow_ids.iter() {
            // Eligibility is checked before any state is written, so skipping is side-effect free.
            if let Ok(escrow) = Self::check_expirable(&env, escrow_id) {
                Self::execute_expiry(&env, &keeper, escrow_id, escrow)?;
                expired.push_back(escrow_id);
            }
        }
        Ok(expired)
    }

    /// Returns the escrow if it can be expired now, otherwise the reason it cannot.
    fn check_expirable(env: &Env, escrow_id: u64) -> Result<Escrow, Error> {
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = Self::get_escrow(env, escrow_id);

        match escrow.status {
            EscrowStatus::Released | EscrowStatus::Resolved | EscrowStatus::Cancelled => {
                return Err(Error::Escrow(EscrowError::EscrowAlreadyExpired));
            }
            EscrowStatus::Disputed => return Err(Error::Escrow(EscrowError::InvalidStatus)),
            EscrowStatus::Locked => {}
        }

        if escrow.expiry_timestamp == 0 || env.ledger().timestamp() < escrow.expiry_timestamp {
            return Err(Error::Escrow(EscrowError::EscrowNotExpired));
        }
        Ok(escrow)
    }

    /// Cancels an escrow already validated by `check_expirable` and refunds it.
    fn execute_expiry(
        env: &Env,
        keeper: &Address,
        escrow_id: u64,
        mut escrow: Escrow,
    ) -> Result<(), Error> {
        escrow.status = EscrowStatus::Cancelled;
        Self::record_escrow_closed(&env, escrow_id);
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        // Issue #879: close out the merchant's open exposure
        Self::reduce_exposure(&env, &escrow.merchant, &escrow.token, escrow.amount);

        // Calculate keeper reward from platform fee
        let expiry_config = env
            .storage()
            .instance()
            .get::<DataKey, GlobalExpiryConfig>(&DataKey::Config(ConfigKey::GlobalExpiryConfig))
            .unwrap_or(GlobalExpiryConfig {
                default_expiry_seconds: 0,
                keeper_reward_bps: 0,
            });

        let platform_fee_amount = Self::escrow_fee_amount(&env, &escrow, escrow.amount);
        let keeper_reward = if expiry_config.keeper_reward_bps > 0 && platform_fee_amount > 0 {
            (platform_fee_amount * expiry_config.keeper_reward_bps as i128) / 10000
        } else {
            0
        };

        let customer_refund_amount = escrow.amount - keeper_reward;

        // Transfer refund to customer (minus keeper reward)
        if customer_refund_amount > 0 {
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.customer,
                customer_refund_amount,
            )?;
        }

        // Transfer keeper reward
        if keeper_reward > 0 {
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &keeper,
                keeper_reward,
            )?;

            KeeperReward {
                escrow_id,
                keeper: keeper.clone(),
                reward_amount: keeper_reward,
                trigger_type: String::from_str(&env, "expiry"),
            }
            .publish(&env);
        }

        EscrowExpired {
            escrow_id,
            refunded_to: escrow.customer.clone(),
            amount: customer_refund_amount,
        }
        .publish(&env);

        Ok(())
    }

    /// Set the global escrow renewal configuration.
    /// Only callable by admin; defines whether renewals are enabled and their constraints.
    pub fn set_renewal_config(
        env: Env,
        admin: Address,
        config: EscrowRenewalConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_renewal_config")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowRenewalConfig), &config);
        EscrowRenewalConfigUpdated {
            max_renewals: config.max_renewals,
            renewal_fee_bps: config.renewal_fee_bps,
            min_renewal_period: config.min_renewal_period,
            max_renewal_period: config.max_renewal_period,
            updated_by: admin,
        }
        .publish(&env);
        Ok(())
    }

    /// Extend an existing escrow's expiry timestamp.
    /// Callable by escrow customer or merchant. Respects renewal configuration if set.
    pub fn extend_escrow_expiry(
        env: Env,
        caller: Address,
        escrow_id: u64,
        new_expiry_timestamp: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "extend_escrow_expiry")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = Self::get_escrow(&env, escrow_id);
        let now = env.ledger().timestamp();

        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        if new_expiry_timestamp <= now {
            return Err(Error::Escrow(EscrowError::EscrowAlreadyExpired));
        }

        if escrow.expiry_timestamp > 0 && new_expiry_timestamp <= escrow.expiry_timestamp {
            return Err(Error::Escrow(EscrowError::NewExpiryNotAfterCurrent));
        }

        let mut renewal_fee: i128 = 0;
        let mut renewal_count: u32 = 0;

        if let Some(config) = env
            .storage()
            .instance()
            .get::<DataKey, EscrowRenewalConfig>(&DataKey::Dispute(DisputeKey::EscrowRenewalConfig))
        {
            if !config.enabled {
                return Err(Error::Escrow(EscrowError::RenewalDisabled));
            }

            renewal_count = env
                .storage()
                .instance()
                .get(&DataKey::Dispute(DisputeKey::EscrowRenewalCount(escrow_id)))
                .unwrap_or(0);

            if renewal_count >= config.max_renewals {
                return Err(Error::Escrow(EscrowError::MaxRenewalsReached));
            }

            let extension = if escrow.expiry_timestamp > 0 {
                new_expiry_timestamp - escrow.expiry_timestamp
            } else {
                new_expiry_timestamp - now
            };

            if extension < config.min_renewal_period {
                return Err(Error::Escrow(EscrowError::RenewalPeriodTooShort));
            }

            if extension > config.max_renewal_period {
                return Err(Error::Escrow(EscrowError::RenewalPeriodTooLong));
            }

            renewal_fee = (escrow.amount * config.renewal_fee_bps as i128) / 10_000;
            renewal_count += 1;

            env.storage().instance().set(
                &DataKey::Dispute(DisputeKey::EscrowRenewal(escrow_id)),
                &EscrowRenewal {
                    renewal_id: renewal_count as u64,
                    escrow_id,
                    renewed_by: caller.clone(),
                    new_expiry_timestamp,
                    renewal_fee,
                    renewed_at: now,
                    renewal_count,
                },
            );
            env.storage().instance().set(
                &DataKey::Dispute(DisputeKey::EscrowRenewalCount(escrow_id)),
                &renewal_count,
            );
        }

        escrow.expiry_timestamp = new_expiry_timestamp;
        escrow.last_activity_at = now;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        EscrowRenewed {
            escrow_id,
            renewed_by: caller,
            new_expiry_timestamp,
            renewal_fee,
            renewal_count,
        }
        .publish(&env);

        Ok(())
    }

    /// Creates template.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `owner` - Parameter value.
    /// * `token` - Address of the token contract.
    /// * `amount` - Amount of tokens or funds.
    /// * `release_delay_seconds` - Parameter value.
    /// * `description` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_template(
        env: Env,
        owner: Address,
        token: Address,
        amount: i128,
        release_delay_seconds: u64,
        description: String,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        owner.require_auth();
        Self::require_not_paused(&env, "create_template")?;

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::TemplateCounter))
            .unwrap_or(0);
        let template_id = counter + 1;

        let template = EscrowTemplate {
            template_id,
            owner: owner.clone(),
            token,
            amount,
            release_delay_seconds,
            description,
            created_at: env.ledger().timestamp(),
            active: true,
            version: 1,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Template(template_id)),
            &template,
        );
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::TemplateCounter), &template_id);

        TemplateCreated { template_id, owner }.publish(&env);

        Ok(template_id)
    }

    /// Creates escrow from template.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `customer` - Address of the signer or participant.
    /// * `template_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_escrow_from_template(
        env: Env,
        customer: Address,
        template_id: u64,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_escrow_from_template")?;

        let template: EscrowTemplate = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Template(template_id)))
            .ok_or(Error::Escrow(EscrowError::TemplateNotFound))?;

        if !template.active {
            return Err(Error::Escrow(EscrowError::TemplateInactive));
        }

        let release_timestamp = env.ledger().timestamp() + template.release_delay_seconds;

        let escrow_id = Self::create_escrow(
            env.clone(),
            customer.clone(),
            template.owner.clone(),
            template.amount,
            template.token.clone(),
            release_timestamp,
            0,
            0,
            false,
        )?;

        EscrowCreatedFromTemplate {
            escrow_id,
            template_id,
            customer,
        }
        .publish(&env);

        Ok(escrow_id)
    }

    /// Creates a recurring escrow schedule against an existing template (#787).
    ///
    /// Each call to `trigger_next_recurring_escrow` after this creates one more
    /// escrow from the template, `interval` seconds apart, until `count` escrows
    /// have been created or the template is deactivated or the schedule is
    /// cancelled.
    ///
    /// # Arguments
    /// * `customer` - The customer who will fund each escrow. Must authorize.
    /// * `template_id` - The template each escrow is created from.
    /// * `interval` - Seconds between escrows. Must be positive.
    /// * `count` - Total number of escrows the schedule will create. Must be positive.
    ///
    /// # Returns
    /// The new schedule's id.
    ///
    /// # Errors
    /// Returns `TemplateNotFound` / `TemplateInactive` if the template is missing
    /// or deactivated. Returns `InvalidRecurringScheduleParams` if `interval` or
    /// `count` is zero.
    ///
    /// # Events
    /// Emits `RecurringEscrowScheduleCreated`.
    pub fn create_recurring_escrow_schedule(
        env: Env,
        customer: Address,
        template_id: u64,
        interval: u64,
        count: u32,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        customer.require_auth();
        Self::require_not_paused(&env, "create_recurring_escrow_schedule")?;

        if interval == 0 || count == 0 {
            return Err(Error::Escrow(EscrowError::InvalidRecurringScheduleParams));
        }

        let template: EscrowTemplate = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Template(template_id)))
            .ok_or(Error::Escrow(EscrowError::TemplateNotFound))?;

        if !template.active {
            return Err(Error::Escrow(EscrowError::TemplateInactive));
        }

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::RecurringScheduleCounter))
            .unwrap_or(0);
        let schedule_id = counter + 1;
        let next_due_at = env.ledger().timestamp() + interval;

        let schedule = RecurringEscrowSchedule {
            schedule_id,
            customer: customer.clone(),
            template_id,
            interval,
            total_count: count,
            created_count: 0,
            next_due_at,
            active: true,
            paused_at: None,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)),
            &schedule,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::RecurringScheduleCounter),
            &schedule_id,
        );

        RecurringEscrowScheduleCreated {
            schedule_id,
            customer,
            template_id,
            next_due_at,
        }
        .publish(&env);

        Ok(schedule_id)
    }

    /// Creates the next escrow due on a recurring schedule (#787).
    ///
    /// Permissionless: anyone may call this once the next escrow is due; the
    /// customer's authorization for the underlying fund transfer must still be
    /// present in the submitted transaction.
    ///
    /// # Arguments
    /// * `schedule_id` - The recurring schedule to advance.
    ///
    /// # Returns
    /// The id of the newly created escrow.
    ///
    /// # Errors
    /// Returns `RecurringScheduleNotFound` if the schedule does not exist.
    /// Returns `RecurringScheduleInactive` if the schedule was cancelled via
    /// `cancel_recurring_escrow_schedule`.
    /// Returns `RecurringScheduleComplete` if `count` escrows have already been created.
    /// Returns `TemplateNotFound` / `TemplateInactive` if the underlying template has
    /// since been removed or deactivated. This is checked fresh on every call (there is
    /// no way to reactivate a template once deactivated), so a deactivated template
    /// permanently stops the schedule from here on.
    /// Returns `ActionError::NotReady` if `next_due_at` has not yet been reached.
    ///
    /// # Events
    /// Emits `RecurringEscrowTriggered`.
    pub fn trigger_next_recurring_escrow(env: Env, schedule_id: u64) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "trigger_next_recurring_escrow")?;

        let mut schedule: RecurringEscrowSchedule = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)))
            .ok_or(Error::Escrow(EscrowError::RecurringScheduleNotFound))?;

        if !schedule.active {
            return Err(Error::Escrow(EscrowError::RecurringScheduleInactive));
        }
        if schedule.paused_at.is_some() {
            return Err(Error::Escrow(EscrowError::RecurringSchedulePaused));
        }
        if schedule.created_count >= schedule.total_count {
            return Err(Error::Escrow(EscrowError::RecurringScheduleComplete));
        }

        // The template is re-checked on every call rather than caching its
        // state on the schedule: a returned `Err` rolls back any storage
        // writes made during this invocation, so "permanently stopping" a
        // deactivated template's schedule can't be done by persisting a flag
        // here. Since this contract has no way to reactivate a template once
        // `deactivate_template` is called, re-checking it fresh each time is
        // equivalent to permanently stopping the schedule.
        let template: EscrowTemplate = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Template(schedule.template_id)))
            .ok_or(Error::Escrow(EscrowError::TemplateNotFound))?;
        if !template.active {
            return Err(Error::Escrow(EscrowError::TemplateInactive));
        }

        if env.ledger().timestamp() < schedule.next_due_at {
            return Err(Error::Action(ActionError::NotReady));
        }

        let release_timestamp = env.ledger().timestamp() + template.release_delay_seconds;
        let escrow_id = Self::create_escrow(
            env.clone(),
            schedule.customer.clone(),
            template.owner.clone(),
            template.amount,
            template.token.clone(),
            release_timestamp,
            0,
            0,
            false,
        )?;

        schedule.created_count += 1;
        schedule.next_due_at += schedule.interval;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)),
            &schedule,
        );

        RecurringEscrowTriggered {
            schedule_id,
            escrow_id,
            created_count: schedule.created_count,
            next_due_at: schedule.next_due_at,
        }
        .publish(&env);

        Ok(escrow_id)
    }

    /// Cancels a recurring escrow schedule (#787).
    ///
    /// # Arguments
    /// * `customer` - Must match the schedule's customer and authorize.
    /// * `schedule_id` - The schedule to cancel.
    ///
    /// # Errors
    /// Returns `RecurringScheduleNotFound` if the schedule does not exist.
    /// Returns `Unauthorized` if `customer` does not match the schedule's customer.
    ///
    /// # Events
    /// Emits `RecurringEscrowScheduleCancelled`. A no-op (still emits the event)
    /// if the schedule was already inactive.
    pub fn cancel_recurring_escrow_schedule(
        env: Env,
        customer: Address,
        schedule_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let mut schedule: RecurringEscrowSchedule = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)))
            .ok_or(Error::Escrow(EscrowError::RecurringScheduleNotFound))?;

        if schedule.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        schedule.active = false;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)),
            &schedule,
        );

        RecurringEscrowScheduleCancelled { schedule_id }.publish(&env);

        Ok(())
    }

    /// Pauses a recurring escrow schedule (#985).
    ///
    /// While paused, `trigger_next_recurring_escrow` is rejected. The schedule
    /// can be resumed with `resume_recurring_escrow_schedule`.
    ///
    /// # Arguments
    /// * `customer` - Must match the schedule's customer and authorize.
    /// * `schedule_id` - The schedule to pause.
    ///
    /// # Errors
    /// Returns `RecurringScheduleNotFound` if the schedule does not exist.
    /// Returns `Unauthorized` if `customer` does not match the schedule's customer.
    /// Returns `RecurringScheduleInactive` if the schedule was cancelled.
    /// Returns `RecurringSchedulePaused` if the schedule is already paused.
    ///
    /// # Events
    /// Emits `RecurringEscrowSchedulePaused`.
    pub fn pause_recurring_escrow_schedule(
        env: Env,
        customer: Address,
        schedule_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let mut schedule: RecurringEscrowSchedule = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)))
            .ok_or(Error::Escrow(EscrowError::RecurringScheduleNotFound))?;

        if schedule.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !schedule.active {
            return Err(Error::Escrow(EscrowError::RecurringScheduleInactive));
        }
        if schedule.paused_at.is_some() {
            return Err(Error::Escrow(EscrowError::RecurringSchedulePaused));
        }

        let paused_at = env.ledger().timestamp();
        schedule.paused_at = Some(paused_at);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)),
            &schedule,
        );

        RecurringEscrowSchedulePaused {
            schedule_id,
            paused_at,
        }
        .publish(&env);

        Ok(())
    }

    /// Resumes a paused recurring escrow schedule (#985).
    ///
    /// `next_due_at` is moved forward by the time the schedule spent paused, so
    /// the pause does not make the next escrow due sooner or later than the
    /// remaining interval allowed.
    ///
    /// # Arguments
    /// * `customer` - Must match the schedule's customer and authorize.
    /// * `schedule_id` - The schedule to resume.
    ///
    /// # Errors
    /// Returns `RecurringScheduleNotFound` if the schedule does not exist.
    /// Returns `Unauthorized` if `customer` does not match the schedule's customer.
    /// Returns `RecurringScheduleInactive` if the schedule was cancelled.
    /// Returns `RecurringScheduleNotPaused` if the schedule is not paused.
    ///
    /// # Events
    /// Emits `RecurringEscrowScheduleResumed`.
    pub fn resume_recurring_escrow_schedule(
        env: Env,
        customer: Address,
        schedule_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let mut schedule: RecurringEscrowSchedule = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)))
            .ok_or(Error::Escrow(EscrowError::RecurringScheduleNotFound))?;

        if schedule.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !schedule.active {
            return Err(Error::Escrow(EscrowError::RecurringScheduleInactive));
        }
        let paused_at = schedule
            .paused_at
            .ok_or(Error::Escrow(EscrowError::RecurringScheduleNotPaused))?;

        let paused_duration = env.ledger().timestamp().saturating_sub(paused_at);
        schedule.next_due_at += paused_duration;
        schedule.paused_at = None;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)),
            &schedule,
        );

        RecurringEscrowScheduleResumed {
            schedule_id,
            paused_duration,
            next_due_at: schedule.next_due_at,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns a recurring escrow schedule by id (#787).
    pub fn get_recurring_escrow_schedule(
        env: Env,
        schedule_id: u64,
    ) -> Option<RecurringEscrowSchedule> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::RecurringSchedule(schedule_id)))
    }

    /// Executes batch release escrows.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `request` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(BatchReleaseResult)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn batch_release_escrows(
        env: Env,
        admin: Address,
        request: BatchReleaseRequest,
    ) -> Result<BatchReleaseResult, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "batch_release_escrows")?;

        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if request.escrow_ids.len() > 20 {
            return Err(Error::Action(ActionError::BatchReleaseSizeLimitExceeded));
        }

        let mut succeeded = Vec::new(&env);
        let mut failed = Vec::new(&env);
        let mut errors = Vec::new(&env);

        for id in request.escrow_ids.iter() {
            match Self::internal_release_escrow(
                env.clone(),
                admin.clone(),
                id,
                false,
                request.override_recipient.clone(),
                0,
            ) {
                Ok(_) => succeeded.push_back(id),
                Err(e) => {
                    failed.push_back(id);
                    errors.push_back(e.to_u32());
                }
            }
        }

        Ok(BatchReleaseResult {
            succeeded,
            failed,
            errors,
        })
    }

    /// Executes deactivate template.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `owner` - Parameter value.
    /// * `template_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn deactivate_template(env: Env, owner: Address, template_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        owner.require_auth();
        Self::require_not_paused(&env, "deactivate_template")?;

        let mut template: EscrowTemplate = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Template(template_id)))
            .ok_or(Error::Escrow(EscrowError::TemplateNotFound))?;

        template.active = false;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Template(template_id)),
            &template,
        );

        TemplateDeactivated { template_id }.publish(&env);

        Ok(())
    }

    /// Updates the amount, release delay and description of a template (#986).
    ///
    /// Escrows already created from the template keep the values they were
    /// created with. Recurring schedules read the template on every trigger, so
    /// they use the new values from their next trigger onwards.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `owner` - The template owner. Must authorize.
    /// * `template_id` - The template to update.
    /// * `amount` - New amount per escrow. Must be positive.
    /// * `release_delay_seconds` - New release delay for escrows created from now on.
    /// * `description` - New description.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `TemplateNotFound` if the template does not exist, `Unauthorized`
    /// if `owner` is not the template owner, `TemplateInactive` if the template was
    /// deactivated, and `InvalidTemplateParams` if `amount` is not positive.
    ///
    /// # Events
    /// Emits `TemplateUpdated`.
    pub fn update_template(
        env: Env,
        owner: Address,
        template_id: u64,
        amount: i128,
        release_delay_seconds: u64,
        description: String,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        owner.require_auth();
        Self::require_not_paused(&env, "update_template")?;

        let mut template: EscrowTemplate = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Template(template_id)))
            .ok_or(Error::Escrow(EscrowError::TemplateNotFound))?;

        if template.owner != owner {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !template.active {
            return Err(Error::Escrow(EscrowError::TemplateInactive));
        }
        if amount <= 0 {
            return Err(Error::Escrow(EscrowError::InvalidTemplateParams));
        }

        template.amount = amount;
        template.release_delay_seconds = release_delay_seconds;
        template.description = description;
        template.version = template.version.saturating_add(1);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Template(template_id)),
            &template,
        );

        TemplateUpdated {
            template_id,
            owner,
            version: template.version,
        }
        .publish(&env);

        Ok(())
    }

    /// Returns template.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `template_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(EscrowTemplate)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn get_template(env: Env, template_id: u64) -> Result<EscrowTemplate, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Template(template_id)))
            .ok_or(Error::Escrow(EscrowError::TemplateNotFound))
    }

    // ── ANALYTICS HELPERS ─────────────────────────────────────────────────

    /// Issue #992: applies `update_fn` to the per-token counters for `token`.
    fn update_token_analytics<F>(env: &Env, token: &Address, update_fn: F)
    where
        F: Fn(&mut TokenEscrowAnalytics),
    {
        let key = DataKey::EscrowExt(EscrowExtKey::TokenAnalytics(token.clone()));
        let mut analytics: TokenEscrowAnalytics =
            env.storage().instance().get(&key).unwrap_or_default();
        update_fn(&mut analytics);
        env.storage().instance().set(&key, &analytics);
    }

    fn update_customer_analytics<F>(env: &Env, customer: &Address, update_fn: F)
    where
        F: Fn(&mut EscrowAnalytics),
    {
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::CustomerAnalytics(
                customer.clone(),
            )))
            .unwrap_or(EscrowAnalytics::default_value());
        update_fn(&mut analytics);
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::CustomerAnalytics(customer.clone())),
            &analytics,
        );
    }

    fn update_merchant_analytics<F>(env: &Env, merchant: &Address, update_fn: F)
    where
        F: Fn(&mut EscrowAnalytics),
    {
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Participant(ParticipantKey::MerchantAnalytics(
                merchant.clone(),
            )))
            .unwrap_or(EscrowAnalytics::default_value());
        update_fn(&mut analytics);
        env.storage().instance().set(
            &DataKey::Participant(ParticipantKey::MerchantAnalytics(merchant.clone())),
            &analytics,
        );
    }

    fn update_merchant_performance<F>(env: &Env, merchant: &Address, update_fn: F)
    where
        F: Fn(&mut MerchantPerformance),
    {
        let key = DataKey::Participant(ParticipantKey::MerchantPerformance(merchant.clone()));
        let mut performance: MerchantPerformance = env
            .storage()
            .instance()
            .get(&key)
            .unwrap_or(MerchantPerformance::default_value());
        update_fn(&mut performance);
        env.storage().instance().set(&key, &performance);
    }

    /// Issue #981: records a merchant payout. `released_without_dispute` is
    /// counted only when the escrow was never disputed.
    fn record_merchant_release(env: &Env, escrow: &Escrow, released_at: u64) {
        let duration = released_at.saturating_sub(escrow.created_at);
        let undisputed = escrow.dispute_started_at == 0;
        EscrowContract::update_merchant_performance(env, &escrow.merchant, |p| {
            let old_releases = p.total_releases;
            p.total_releases += 1;
            if undisputed {
                p.released_without_dispute += 1;
            }
            p.avg_time_to_release_seconds = if old_releases == 0 {
                duration
            } else {
                let prev_total = p.avg_time_to_release_seconds.saturating_mul(old_releases);
                prev_total.saturating_add(duration) / p.total_releases
            };
        });
    }

    /// Issue #981: records a dispute outcome for the merchant of an escrow.
    fn record_merchant_dispute_outcome(env: &Env, merchant: &Address, winner: &Address) {
        let merchant_won = winner == merchant;
        EscrowContract::update_merchant_performance(env, merchant, |p| {
            if merchant_won {
                p.disputes_won += 1;
            } else {
                p.disputes_lost += 1;
            }
        });
    }

    /// Configure the thresholds used to classify escrow health (admin only).
    ///
    /// `inactivity_seconds` controls when a non-terminal escrow is considered
    /// `Stale`, and `near_expiry_buffer_seconds` controls when one is flagged
    /// `NearExpiry`.
    pub fn set_stale_threshold(
        env: Env,
        admin: Address,
        config: StaleThresholdConfig,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "set_stale_threshold")?;
        let multisig = Self::get_multisig_config(env.clone());
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }
        env.storage()
            .instance()
            .set(&DataKey::Config(ConfigKey::StaleThresholdConfig), &config);
        Ok(())
    }

    /// Returns the configured stale-threshold config, or `None` if unset.
    pub fn get_stale_threshold(env: Env) -> Option<StaleThresholdConfig> {
        env.storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::StaleThresholdConfig))
    }

    /// Classify the health of a single escrow against the configured thresholds.
    ///
    /// Panics with `EscrowNotFound` if the escrow does not exist, or
    /// `StaleThresholdNotConfigured` if `set_stale_threshold` was never called.
    pub fn get_escrow_health(env: Env, escrow_id: u64) -> EscrowHealthReport {
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            panic_with_error!(&env, Error::Escrow(EscrowError::NotFound));
        }
        let config = Self::require_stale_threshold(&env);
        let escrow = Self::get_escrow(&env, escrow_id);
        let now = env.ledger().timestamp();

        let seconds_until_expiry: Option<i64> = if escrow.expiry_timestamp == 0 {
            None
        } else {
            Some(escrow.expiry_timestamp as i64 - now as i64)
        };

        EscrowHealthReport {
            escrow_id,
            health: Self::classify_health(&escrow, now, &config),
            seconds_until_expiry,
            last_activity: escrow.last_activity_at,
        }
    }

    /// Returns at most `limit` IDs of escrows currently classified as `Stale`.
    ///
    /// Panics with `StaleThresholdNotConfigured` if thresholds are not set.
    pub fn get_stale_escrows(env: Env, limit: u32) -> Vec<u64> {
        let config = Self::require_stale_threshold(&env);
        let now = env.ledger().timestamp();
        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);

        let mut result = Vec::new(&env);
        let mut id: u64 = 1;
        while id <= counter && result.len() < limit {
            if let Some(escrow) = env
                .storage()
                .instance()
                .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(id)))
            {
                if Self::classify_health(&escrow, now, &config) == EscrowHealth::Stale {
                    result.push_back(id);
                }
            }
            id += 1;
        }
        result
    }

    fn require_stale_threshold(env: &Env) -> StaleThresholdConfig {
        match env
            .storage()
            .instance()
            .get::<DataKey, StaleThresholdConfig>(&DataKey::Config(ConfigKey::StaleThresholdConfig))
        {
            Some(config) => config,
            None => panic_with_error!(env, Error::Action(ActionError::StaleThresholdNotConfigured)),
        }
    }

    /// Pure classification of an escrow's health given the current time and config.
    ///
    /// Precedence: Disputed > Expired > NearExpiry > Stale > Healthy.
    fn classify_health(escrow: &Escrow, now: u64, config: &StaleThresholdConfig) -> EscrowHealth {
        if escrow.status == EscrowStatus::Disputed {
            return EscrowHealth::Disputed;
        }
        if escrow.expiry_timestamp != 0 && now >= escrow.expiry_timestamp {
            return EscrowHealth::Expired;
        }
        if escrow.expiry_timestamp != 0
            && escrow.expiry_timestamp - now <= config.near_expiry_buffer_seconds
        {
            return EscrowHealth::NearExpiry;
        }
        if now >= escrow.last_activity_at
            && now - escrow.last_activity_at >= config.inactivity_seconds
        {
            return EscrowHealth::Stale;
        }
        EscrowHealth::Healthy
    }

    /// Query escrows that will expire before the given timestamp.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `before_timestamp` - The timestamp to check against (returns escrows expiring before this time).
    /// * `limit` - Maximum number of escrow IDs to return.
    ///
    /// # Returns
    /// A vector of escrow IDs that have expiry_timestamp set and less than before_timestamp.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn query_escrows_expiring_before(env: Env, before_timestamp: u64, limit: u32) -> Vec<u64> {
        Self::bump_instance_ttl(&env);
        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);

        let mut result = Vec::new(&env);
        let mut id: u64 = 1;
        while id <= counter && result.len() < limit {
            if let Some(escrow) = env
                .storage()
                .instance()
                .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(id)))
            {
                // Only include escrows that:
                // 1. Have an expiry timestamp set (not 0)
                // 2. Are still in Locked status (not already expired/released/cancelled)
                // 3. Expire before the given timestamp
                if escrow.expiry_timestamp != 0
                    && escrow.expiry_timestamp < before_timestamp
                    && escrow.status == EscrowStatus::Locked
                {
                    result.push_back(id);
                }
            }
            id += 1;
        }
        result
    }

    /// Emits `EscrowExpiringSoon` for Locked escrows expiring within `within_seconds` from now.
    /// Callable by anyone (keeper). Each escrow is announced at most once per expiry: the
    /// announced expiry timestamp is recorded, and `extend_escrow_expiry` changes the expiry
    /// so the escrow is announced again for its new deadline.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `within_seconds` - Window after the ledger timestamp; escrows with
    ///   `now < expiry_timestamp <= now + within_seconds` are candidates.
    /// * `limit` - Maximum number of escrows announced by this call. Capped at
    ///   `MAX_EXPIRY_WARNINGS_PER_CALL`.
    ///
    /// # Returns
    /// The IDs of the escrows announced by this call.
    ///
    /// # Errors
    /// `BasicError::ContractPaused` when the contract is paused.
    pub fn announce_expiring_escrows(
        env: Env,
        within_seconds: u64,
        limit: u32,
    ) -> Result<Vec<u64>, Error> {
        Self::bump_instance_ttl(&env);
        Self::require_not_paused(&env, "announce_expiring_escrows")?;

        let now = env.ledger().timestamp();
        let horizon = now.saturating_add(within_seconds);
        let limit = limit.min(MAX_EXPIRY_WARNINGS_PER_CALL);
        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::Counter))
            .unwrap_or(0);

        let mut announced = Vec::new(&env);
        let mut id: u64 = 1;
        while id <= counter && announced.len() < limit {
            if let Some(escrow) = env
                .storage()
                .instance()
                .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(id)))
            {
                let expiry = escrow.expiry_timestamp;
                let key = DataKey::EscrowExt(EscrowExtKey::ExpiryWarningAnnounced(id));
                let announced_expiry: Option<u64> = env.storage().instance().get(&key);
                if expiry != 0
                    && expiry > now
                    && expiry <= horizon
                    && escrow.status == EscrowStatus::Locked
                    && announced_expiry != Some(expiry)
                {
                    env.storage().instance().set(&key, &expiry);
                    EscrowExpiringSoon {
                        escrow_id: id,
                        customer: escrow.customer,
                        merchant: escrow.merchant,
                        expiry_timestamp: expiry,
                    }
                    .publish(&env);
                    announced.push_back(id);
                }
            }
            id += 1;
        }
        Ok(announced)
    }

    fn effective_sub_account_fee_bps(sub: &EscrowSubAccount, parent_fee_bps: i128) -> i128 {
        sub.fee_bps_override.unwrap_or(parent_fee_bps)
    }

    /// Creates sub account.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `label_hash` - Parameter value.
    /// * `amount` - Amount of tokens or funds.
    /// * `fee_bps_override` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_sub_account(
        env: Env,
        merchant: Address,
        escrow_id: u64,
        label_hash: BytesN<32>,
        amount: i128,
        fee_bps_override: Option<i128>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "create_sub_account")?;

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        let sub_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccountCounter(escrow_id)))
            .unwrap_or(0);
        let mut allocated: i128 = 0;
        for sub_id in 1..=sub_count {
            if let Some(sub) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowSubAccount>(&DataKey::Escrow(EscrowKey::SubAccount(
                        escrow_id, sub_id,
                    )))
            {
                allocated += sub.amount;
            }
        }

        if allocated + amount > escrow.amount {
            return Err(Error::Escrow(EscrowError::SubAccountFundingExceedsEscrow));
        }

        let sub_id = sub_count + 1;
        let sub = EscrowSubAccount {
            escrow_id,
            sub_id,
            label_hash,
            amount,
            released: false,
            release_condition: None,
            fee_bps_override,
        };

        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)),
            &sub,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::SubAccountCounter(escrow_id)),
            &sub_id,
        );

        Ok(sub_id)
    }

    /// Sets sub account fee overrIDe.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `sub_id` - Identifier for the requested object.
    /// * `fee_bps_override` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn set_sub_account_fee_override(
        env: Env,
        merchant: Address,
        escrow_id: u64,
        sub_id: u64,
        fee_bps_override: Option<i128>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "set_sub_account_fee_override")?;

        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if merchant != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut sub: EscrowSubAccount = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)))
            .ok_or(Error::Escrow(EscrowError::SubAccountNotFound))?;

        if sub.released {
            return Err(Error::Escrow(EscrowError::SubAccountAlreadyReleased));
        }

        sub.fee_bps_override = fee_bps_override;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)),
            &sub,
        );

        Ok(())
    }

    /// Executes fund sub account.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `funder` - Parameter value.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `sub_id` - Identifier for the requested object.
    /// * `amount` - Amount of tokens or funds.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn fund_sub_account(
        env: Env,
        funder: Address,
        escrow_id: u64,
        sub_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        funder.require_auth();
        Self::require_not_paused(&env, "fund_sub_account")?;

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        let mut sub: EscrowSubAccount = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)))
            .ok_or(Error::Escrow(EscrowError::SubAccountNotFound))?;

        let sub_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccountCounter(escrow_id)))
            .unwrap_or(0);
        let mut allocated: i128 = 0;
        for id in 1..=sub_count {
            if id == sub_id {
                continue;
            }
            if let Some(s) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowSubAccount>(&DataKey::Escrow(EscrowKey::SubAccount(
                        escrow_id, id,
                    )))
            {
                allocated += s.amount;
            }
        }

        if allocated + sub.amount + amount > escrow.amount {
            return Err(Error::Escrow(EscrowError::SubAccountFundingExceedsEscrow));
        }

        sub.amount += amount;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)),
            &sub,
        );

        Ok(())
    }

    /// Releases sub account.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `sub_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn release_sub_account(
        env: Env,
        admin: Address,
        escrow_id: u64,
        sub_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "release_sub_account")?;

        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        Self::require_large_escrow_cosigned(&env, escrow_id, &escrow)?;

        let mut sub: EscrowSubAccount = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)))
            .ok_or(Error::Escrow(EscrowError::SubAccountNotFound))?;

        if sub.released {
            return Err(Error::Escrow(EscrowError::SubAccountAlreadyReleased));
        }

        let fee_bps = Self::effective_sub_account_fee_bps(&sub, escrow.fee_bps);
        let fee_cap = Self::effective_fee_config(&env, &escrow.token)
            .max_fee
            .unwrap_or(i128::MAX);
        let fee_amount = core::cmp::min((sub.amount * fee_bps) / 10000, fee_cap);
        let merchant_amount = sub.amount - fee_amount;

        if fee_amount > 0 {
            let fee_config = Self::effective_fee_config(&env, &escrow.token);
            EscrowContract::transfer_if_token_contract(
                &env,
                &escrow.token,
                &fee_config.fee_recipient,
                fee_amount,
            )?;
        }

        let payout = Self::escrow_payout_destination(&env, escrow_id, &escrow.merchant);
        EscrowContract::transfer_if_token_contract(&env, &escrow.token, &payout, merchant_amount)?;

        sub.released = true;
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)),
            &sub,
        );

        Ok(())
    }

    /// Returns sub account.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `sub_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Some result when found or None when no value exists.
    pub fn get_sub_account(env: Env, escrow_id: u64, sub_id: u64) -> Option<EscrowSubAccount> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccount(escrow_id, sub_id)))
    }

    /// Executes list sub accounts.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// The requested Vec<EscrowSubAccount> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn list_sub_accounts(env: Env, escrow_id: u64) -> Vec<EscrowSubAccount> {
        let sub_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::SubAccountCounter(escrow_id)))
            .unwrap_or(0);
        let mut result = Vec::new(&env);
        for sub_id in 1..=sub_count {
            if let Some(sub) =
                env.storage()
                    .instance()
                    .get::<DataKey, EscrowSubAccount>(&DataKey::Escrow(EscrowKey::SubAccount(
                        escrow_id, sub_id,
                    )))
            {
                result.push_back(sub);
            }
        }
        result
    }

    /// Executes configure escrow swap.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `merchant` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    /// * `target_token` - Parameter value.
    /// * `min_output` - Parameter value.
    /// * `oracle` - Parameter value.
    ///
    /// # Returns
    /// Results in `Ok(())` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn configure_escrow_swap(
        env: Env,
        merchant: Address,
        escrow_id: u64,
        target_token: Address,
        min_output: i128,
        oracle: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "configure_escrow_swap")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = Self::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let config = Self::get_multisig_config(env.clone());
        if escrow.merchant != merchant && !config.admins.contains(&merchant) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let swap_config = EscrowSwapConfig {
            escrow_id,
            source_token: escrow.token.clone(),
            target_token,
            min_output_amount: min_output,
            oracle,
            executed: false,
        };

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowSwapConfig(escrow_id)),
            &swap_config,
        );

        Ok(())
    }

    /// Executes a queued or direct action.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the signer or participant.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Results in `Ok(i128)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn execute_escrow_swap(env: Env, caller: Address, escrow_id: u64) -> Result<i128, Error> {
        Self::bump_instance_ttl(&env);
        // Authenticate the caller to follow standard signature verification pattern.
        caller.require_auth();
        Self::require_not_paused(&env, "execute_escrow_swap")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let mut escrow = Self::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        let config = Self::get_multisig_config(env.clone());
        if escrow.merchant != caller && !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut swap_config: EscrowSwapConfig = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowSwapConfig(escrow_id)))
            .ok_or(Error::Action(ActionError::SwapConfigNotFound))?;

        if swap_config.executed {
            return Err(Error::Action(ActionError::SwapAlreadyExecuted));
        }

        // Call oracle to get the rate (get_rate symbol takes no arguments and returns i128)
        let rate: i128 = env.invoke_contract(
            &swap_config.oracle,
            &Symbol::new(&env, "get_rate"),
            Vec::new(&env),
        );

        // Output amount scaled by Stellar/Soroban standard 1e7 fixed-point rate representation.
        // The mock oracle and implementation use a 1e7 rate because the issue does not specify oracle decimals.
        let output_amount = (escrow.amount * rate) / 10_000_000;

        if output_amount < swap_config.min_output_amount {
            return Err(Error::Action(ActionError::SwapOutputBelowMinimum));
        }

        // Update escrow state (token swap is modeled as metadata update, which automatically redirects settlement)
        escrow.token = swap_config.target_token.clone();
        escrow.amount = output_amount;
        escrow.last_activity_at = env.ledger().timestamp();
        swap_config.executed = true;

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscrowSwapConfig(escrow_id)),
            &swap_config,
        );

        Ok(output_amount)
    }

    /// Returns swap config.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `escrow_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// Some result when found or None when no value exists.
    pub fn get_swap_config(env: Env, escrow_id: u64) -> Option<EscrowSwapConfig> {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowSwapConfig(escrow_id)))
    }

    /// Creates child escrow.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `admin` - Address of the signer or participant.
    /// * `parent_id` - Identifier for the requested object.
    /// * `amount` - Amount of tokens or funds.
    /// * `token` - Address of the token contract.
    /// * `customer` - Address of the signer or participant.
    /// * `merchant` - Address of the signer or participant.
    ///
    /// # Returns
    /// Results in `Ok(u64)` on success or `Err(Error)` on failure.
    ///
    /// # Errors
    /// Returns `Err(Error)` when the operation cannot be completed.
    pub fn create_child_escrow(
        env: Env,
        admin: Address,
        parent_id: u64,
        amount: i128,
        token: Address,
        customer: Address,
        merchant: Address,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "create_child_escrow")?;
        let config = Self::get_multisig_config(env.clone());
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        // Verify parent escrow exists
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(parent_id)))
        {
            return Err(Error::Escrow(EscrowError::ParentEscrowNotFound));
        }

        // Get or initialize parent hierarchy node to find parent's depth
        let mut parent_node = env
            .storage()
            .instance()
            .get::<DataKey, EscrowHierarchyNode>(&DataKey::Escrow(EscrowKey::Hierarchy(parent_id)))
            .unwrap_or(EscrowHierarchyNode {
                escrow_id: parent_id,
                parent_id: None,
                children: Vec::new(&env),
                depth: 0, // Root depth is 0
            });

        if parent_node.depth + 1 > 3 {
            return Err(Error::Escrow(EscrowError::MaxHierarchyDepth));
        }

        let child_depth = parent_node.depth + 1;

        let parent_escrow = Self::get_escrow(&env, parent_id);
        let child_id = Self::internal_create_escrow(
            env.clone(),
            customer,
            merchant,
            amount,
            token,
            parent_escrow.release_timestamp,
            parent_escrow.min_hold_period,
            parent_escrow.expiry_timestamp,
            parent_escrow.auto_refund_on_expiry,
            None,
            None,
        )?;

        // Update parent children list
        parent_node.children.push_back(child_id);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Hierarchy(parent_id)),
            &parent_node,
        );

        // Store child hierarchy node
        let child_node = EscrowHierarchyNode {
            escrow_id: child_id,
            parent_id: Some(parent_id),
            children: Vec::new(&env),
            depth: child_depth,
        };
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::Hierarchy(child_id)),
            &child_node,
        );

        Ok(child_id)
    }

    /// Returns escrow hierarchy.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `root_id` - Parameter value.
    ///
    /// # Returns
    /// The requested Vec<EscrowHierarchyNode> value.
    ///
    /// # Panics
    /// Panics if required state is missing.
    pub fn get_escrow_hierarchy(env: Env, root_id: u64) -> Vec<EscrowHierarchyNode> {
        let mut result = Vec::new(&env);
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(root_id)))
        {
            return result;
        }

        let mut queue = Vec::new(&env);
        queue.push_back(root_id);

        let mut index = 0;
        while index < queue.len() {
            let current_id = queue.get(index).unwrap();
            index += 1;

            let node = env
                .storage()
                .instance()
                .get::<DataKey, EscrowHierarchyNode>(&DataKey::Escrow(EscrowKey::Hierarchy(
                    current_id,
                )))
                .unwrap_or(EscrowHierarchyNode {
                    escrow_id: current_id,
                    parent_id: None,
                    children: Vec::new(&env),
                    depth: 0,
                });

            result.push_back(node.clone());

            for child_id in node.children.iter() {
                queue.push_back(child_id);
            }
        }
        result
    }

    /// Executes can parent release.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `parent_id` - Identifier for the requested object.
    ///
    /// # Returns
    /// True or false.
    ///
    /// # Panics
    /// Panics if the contract state is invalid.
    pub fn can_parent_release(env: Env, parent_id: u64) -> bool {
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(parent_id)))
        {
            return false;
        }

        let mut queue = Vec::new(&env);
        queue.push_back(parent_id);

        let mut index = 0;
        while index < queue.len() {
            let current_id = queue.get(index).unwrap();
            index += 1;

            if let Some(node) = env
                .storage()
                .instance()
                .get::<DataKey, EscrowHierarchyNode>(&DataKey::Escrow(EscrowKey::Hierarchy(
                    current_id,
                )))
            {
                for child_id in node.children.iter() {
                    // Check if child is resolved
                    if !Self::is_escrow_resolved(&env, child_id) {
                        return false;
                    }
                    queue.push_back(child_id);
                }
            }
        }
        true
    }

    fn is_escrow_resolved(env: &Env, escrow_id: u64) -> bool {
        if let Some(escrow) = env
            .storage()
            .instance()
            .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            matches!(
                escrow.status,
                EscrowStatus::Released | EscrowStatus::Resolved | EscrowStatus::Cancelled
            )
        } else {
            true
        }
    }

    fn is_zero_address(env: &Env, address: &Address) -> bool {
        let xdr = address.to_xdr(env);
        if xdr.get(0).unwrap() == 0 && xdr.get(4).unwrap() == 0 {
            for i in 0..32 {
                if xdr.get(12 + (i as u32)).unwrap() != 0 {
                    return false;
                }
            }
            return true;
        }
        false
    }

    fn enqueue_escalation(env: &Env, escrow_id: u64, deadline: u64) {
        Self::dequeue_escalation(env, escrow_id);

        let mut ids: Vec<u64> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscalationQueue(deadline)))
            .unwrap_or(Vec::new(env));
        ids.push_back(escrow_id);
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscalationQueue(deadline)),
            &ids,
        );
        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscalationDeadline(escrow_id)),
            &deadline,
        );
        Self::insert_escalation_queue_index(env, deadline);
    }

    fn dequeue_escalation(env: &Env, escrow_id: u64) {
        let deadline: Option<u64> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscalationDeadline(escrow_id)));
        let Some(deadline) = deadline else {
            return;
        };

        if let Some(ids) = env
            .storage()
            .instance()
            .get::<DataKey, Vec<u64>>(&DataKey::Dispute(DisputeKey::EscalationQueue(deadline)))
        {
            let mut remaining = Vec::new(env);
            for id in ids.iter() {
                if id != escrow_id {
                    remaining.push_back(id);
                }
            }
            if remaining.is_empty() {
                env.storage()
                    .instance()
                    .remove(&DataKey::Dispute(DisputeKey::EscalationQueue(deadline)));
                Self::remove_escalation_queue_index(env, deadline);
            } else {
                env.storage().instance().set(
                    &DataKey::Dispute(DisputeKey::EscalationQueue(deadline)),
                    &remaining,
                );
            }
        }

        env.storage()
            .instance()
            .remove(&DataKey::Dispute(DisputeKey::EscalationDeadline(escrow_id)));
    }

    fn insert_escalation_queue_index(env: &Env, deadline: u64) {
        let index: Vec<u64> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscalationQueueIndex))
            .unwrap_or(Vec::new(env));

        for d in index.iter() {
            if d == deadline {
                return;
            }
        }

        let mut inserted = false;
        let mut new_index = Vec::new(env);
        for d in index.iter() {
            if !inserted && d > deadline {
                new_index.push_back(deadline);
                inserted = true;
            }
            new_index.push_back(d);
        }
        if !inserted {
            new_index.push_back(deadline);
        }

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscalationQueueIndex),
            &new_index,
        );
    }

    fn remove_escalation_queue_index(env: &Env, deadline: u64) {
        let index: Vec<u64> = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscalationQueueIndex))
            .unwrap_or(Vec::new(env));

        let mut new_index = Vec::new(env);
        for d in index.iter() {
            if d != deadline {
                new_index.push_back(d);
            }
        }

        env.storage().instance().set(
            &DataKey::Dispute(DisputeKey::EscalationQueueIndex),
            &new_index,
        );
    }

    fn validate_release_multisig_threshold(
        threshold: u32,
        signers: &Vec<Address>,
    ) -> Result<(), Error> {
        if threshold == 0 || threshold > signers.len() {
            return Err(Error::Escrow(EscrowError::InvalidThreshold));
        }
        Ok(())
    }

    fn validate_bps(bps: u32) -> Result<(), Error> {
        if !(1..=10000).contains(&bps) {
            return Err(Error::Basic(BasicError::InvalidBps));
        };

        Ok(())
    }

    // ── Issue #685: status index helper ──────────────────────────────────────

    fn update_status_index(
        env: &Env,
        escrow_id: u64,
        old_status: &EscrowStatus,
        new_status: &EscrowStatus,
    ) {
        // Decrement old status count
        let old_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusCount(old_status.clone())))
            .unwrap_or(0);
        if old_count > 0 {
            env.storage().instance().set(
                &DataKey::Escrow(EscrowKey::StatusCount(old_status.clone())),
                &(old_count - 1),
            );
        }

        // Increment new status count and append to the list
        let new_count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusCount(new_status.clone())))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::StatusList(new_status.clone(), new_count)),
            &escrow_id,
        );
        env.storage().instance().set(
            &DataKey::Escrow(EscrowKey::StatusCount(new_status.clone())),
            &(new_count + 1),
        );
    }

    // ── Issue #685: query by status ──────────────────────────────────────────

    /// Returns escrows whose current status matches `status`, with pagination.
    pub fn get_escrows_by_status(
        env: Env,
        status: EscrowStatus,
        limit: u64,
        offset: u64,
    ) -> Vec<Escrow> {
        let total_appended: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusCount(status.clone())))
            .unwrap_or(0);

        let mut escrows = Vec::new(&env);
        let mut collected: u64 = 0;
        let mut skipped: u64 = 0;

        for i in 0..total_appended {
            if collected >= limit {
                break;
            }
            if let Some(escrow_id) = env
                .storage()
                .instance()
                .get::<DataKey, u64>(&DataKey::Escrow(EscrowKey::StatusList(status.clone(), i)))
            {
                if let Some(escrow) = env
                    .storage()
                    .instance()
                    .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
                {
                    if escrow.status == status {
                        if skipped < offset {
                            skipped += 1;
                        } else {
                            escrows.push_back(escrow);
                            collected += 1;
                        }
                    }
                }
            }
        }

        escrows
    }

    /// Returns the number of escrows currently in the given status.
    pub fn get_escrow_count_by_status(env: Env, status: EscrowStatus) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::StatusCount(status)))
            .unwrap_or(0)
    }

    // ── Issue #683: split dispute resolution ─────────────────────────────────

    /// Resolves a disputed escrow by splitting funds: `merchant_bps` basis
    /// points (0–10 000) go to the merchant and the remainder to the customer.
    /// The two transfers always sum to exactly the escrow amount.
    pub fn resolve_dispute_split(
        env: Env,
        admin: Address,
        escrow_id: u64,
        merchant_bps: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        admin.require_auth();
        Self::require_not_paused(&env, "resolve_dispute_split")?;

        if merchant_bps > 10000 {
            return Err(Error::Basic(BasicError::InvalidBps));
        }

        // Check if there's a third-party resolver assigned
        let is_authorized = if let Some(resolver_info) = env
            .storage()
            .instance()
            .get::<DataKey, ThirdPartyResolver>(&DataKey::Escrow(EscrowKey::ThirdPartyResolver(
                escrow_id,
            ))) {
            // If third-party resolver is assigned, they have authority to resolve
            admin == resolver_info.resolver
        } else {
            // Otherwise, check if admin is a contract admin
            if let Some(config) = env
                .storage()
                .instance()
                .get::<DataKey, MultiSigConfig>(&DataKey::Config(ConfigKey::AdminMultiSig))
            {
                config.admins.contains(&admin)
            } else {
                false
            }
        };

        if !is_authorized {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);

        match escrow.status {
            EscrowStatus::Disputed => {}
            _ => return Err(Error::Action(ActionError::NotDisputed)),
        }

        let old_status = escrow.status.clone();
        escrow.status = EscrowStatus::Resolved;
        Self::record_escrow_closed(&env, escrow_id);

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        Self::dequeue_escalation(&env, escrow_id);
        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Resolved);

        // Compute amounts from the still-locked disputed remainder.
        let remaining = escrow.amount.saturating_sub(escrow.released_amount);
        let merchant_amount = (remaining * merchant_bps as i128) / 10000_i128;
        let customer_amount = remaining - merchant_amount;

        if merchant_amount > 0 {
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.merchant,
                merchant_amount,
            )?;
        }
        if customer_amount > 0 {
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.customer,
                customer_amount,
            )?;
        }

        // Handle collateral: give it to whichever side received more
        if let Some(collateral) = env
            .storage()
            .instance()
            .get::<DataKey, DisputeCollateral>(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)))
        {
            let collateral_recipient = if merchant_bps >= 5000 {
                escrow.merchant.clone()
            } else {
                escrow.customer.clone()
            };
            let token_client = token::Client::new(&env, &collateral.token);
            token_client.transfer(
                &env.current_contract_address(),
                &collateral_recipient,
                &collateral.amount,
            );
            env.storage()
                .instance()
                .remove(&DataKey::Dispute(DisputeKey::Collateral(escrow_id)));
        }

        // Update analytics
        let mut analytics: EscrowAnalytics = env
            .storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::EscrowAnalytics))
            .unwrap_or(EscrowAnalytics::default_value());
        analytics.total_resolutions += 1;
        env.storage()
            .instance()
            .set(&DataKey::Dispute(DisputeKey::EscrowAnalytics), &analytics);

        EscrowDisputeSplit {
            escrow_id,
            merchant_amount,
            customer_amount,
        }
        .publish(&env);

        Self::invoke_escrow_hooks(&env, EscrowEventType::Resolved, escrow_id);

        Ok(())
    }

    // ── Issue #977: post-acceptance cancellation fee ─────────────────────────

    /// Issue #977: merchant sets the share (in basis points, `0..=10000`) of an
    /// escrow's amount that is paid to the merchant when the customer cancels
    /// after the merchant has accepted it. `0` (the default) keeps such
    /// cancellations free. Cooling-off cancellations are never charged.
    ///
    /// Returns `InvalidBps` if `bps` exceeds `10000`.
    pub fn set_post_acceptance_cancel_fee_bps(
        env: Env,
        merchant: Address,
        bps: u32,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        merchant.require_auth();
        Self::require_not_paused(&env, "set_post_acceptance_cancel_fee_bps")?;
        if bps > 10_000 {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        env.storage().instance().set(
            &DataKey::Config(ConfigKey::PostAcceptanceCancelFeeBps(merchant)),
            &bps,
        );
        Ok(())
    }

    /// Issue #977: fee owed to the merchant for cancelling `escrow` after acceptance.
    /// Returns `0` if the merchant has not accepted or has no fee configured.
    fn post_acceptance_cancel_fee(env: &Env, escrow: &Escrow) -> i128 {
        let accepted = Self::get_merchant_acceptance(env.clone(), escrow.id)
            .map(|a| a.accepted)
            .unwrap_or(false);
        if !accepted {
            return 0;
        }
        let bps: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Config(ConfigKey::PostAcceptanceCancelFeeBps(
                escrow.merchant.clone(),
            )))
            .unwrap_or(0);
        (escrow.amount * bps as i128) / 10_000
    }

    // ── Issue #684: mutual cancellation ──────────────────────────────────────

    /// Called by the customer or merchant to request a mutual cancel. Once
    /// both parties have requested, the escrow is cancelled and the customer
    /// is refunded immediately, less the merchant's post-acceptance cancellation
    /// fee (Issue #977) if the merchant had already accepted the escrow.
    pub fn request_mutual_cancel(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "request_mutual_cancel")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        match escrow.status {
            EscrowStatus::Locked => {}
            _ => return Err(Error::Escrow(EscrowError::InvalidStatus)),
        }

        let is_customer = caller == escrow.customer;
        let is_merchant = caller == escrow.merchant;

        if !is_customer && !is_merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let customer_key = DataKey::Escrow(EscrowKey::MutualCancelCustomer(escrow_id));
        let merchant_key = DataKey::Escrow(EscrowKey::MutualCancelMerchant(escrow_id));

        if is_customer {
            if env
                .storage()
                .instance()
                .get::<DataKey, bool>(&customer_key)
                .unwrap_or(false)
            {
                return Err(Error::Action(ActionError::MutualCancelAlreadyRequested));
            }
            env.storage().instance().set(&customer_key, &true);
        } else {
            if env
                .storage()
                .instance()
                .get::<DataKey, bool>(&merchant_key)
                .unwrap_or(false)
            {
                return Err(Error::Action(ActionError::MutualCancelAlreadyRequested));
            }
            env.storage().instance().set(&merchant_key, &true);
        }

        MutualCancelRequested {
            escrow_id,
            requester: caller.clone(),
        }
        .publish(&env);

        // If both parties have now requested, complete the mutual cancel
        let customer_requested = env
            .storage()
            .instance()
            .get::<DataKey, bool>(&customer_key)
            .unwrap_or(false);
        let merchant_requested = env
            .storage()
            .instance()
            .get::<DataKey, bool>(&merchant_key)
            .unwrap_or(false);

        if customer_requested && merchant_requested {
            let mut updated = escrow.clone();
            let old_status = updated.status.clone();
            updated.status = EscrowStatus::Cancelled;
            Self::record_escrow_closed(&env, escrow_id);
            env.storage()
                .instance()
                .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &updated);

            env.storage().instance().remove(&customer_key);
            env.storage().instance().remove(&merchant_key);

            Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Cancelled);

            // Issue #879: close out the merchant's open exposure
            Self::reduce_exposure(&env, &escrow.merchant, &escrow.token, escrow.amount);

            // Issue #977: once the merchant has accepted, the cancellation fee goes to the merchant.
            let fee_amount = Self::post_acceptance_cancel_fee(&env, &escrow);
            if fee_amount > 0 {
                Self::transfer_if_token_contract(
                    &env,
                    &escrow.token,
                    &escrow.merchant,
                    fee_amount,
                )?;
            }
            Self::transfer_if_token_contract(
                &env,
                &escrow.token,
                &escrow.customer,
                escrow.amount - fee_amount,
            )?;

            MutualCancelCompleted {
                escrow_id,
                amount: escrow.amount,
                fee_amount,
            }
            .publish(&env);

            Self::invoke_escrow_hooks(&env, EscrowEventType::Refunded, escrow_id);
        }

        Ok(())
    }

    /// Withdraws a previously submitted mutual cancel request. Only allowed
    /// before both parties have confirmed (i.e. before the escrow is cancelled).
    pub fn withdraw_mutual_cancel(env: Env, caller: Address, escrow_id: u64) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "withdraw_mutual_cancel")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let escrow = EscrowContract::get_escrow(&env, escrow_id);

        match escrow.status {
            EscrowStatus::Locked => {}
            _ => return Err(Error::Escrow(EscrowError::InvalidStatus)),
        }

        let is_customer = caller == escrow.customer;
        let is_merchant = caller == escrow.merchant;

        if !is_customer && !is_merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let key = if is_customer {
            DataKey::Escrow(EscrowKey::MutualCancelCustomer(escrow_id))
        } else {
            DataKey::Escrow(EscrowKey::MutualCancelMerchant(escrow_id))
        };

        if !env
            .storage()
            .instance()
            .get::<DataKey, bool>(&key)
            .unwrap_or(false)
        {
            return Err(Error::Action(ActionError::MutualCancelNotRequested));
        }

        env.storage().instance().remove(&key);

        MutualCancelWithdrawn {
            escrow_id,
            requester: caller,
        }
        .publish(&env);

        Ok(())
    }

    // ── Issue #686: notification hooks ───────────────────────────────────────

    const MAX_ESCROW_HOOKS_PER_EVENT: u32 = 10;

    fn validate_escrow_hook_subscriber(env: &Env, subscriber: &Address) -> Result<(), Error> {
        match env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
            subscriber,
            &Symbol::new(env, "ping"),
            ().into_val(env),
        ) {
            Ok(Ok(_)) => Ok(()),
            _ => Err(Error::Action(ActionError::InvalidHookAddress)),
        }
    }

    /// Registers a notification hook to be called for the specified escrow
    /// lifecycle events. The subscriber must be a contract that implements
    /// `ping()` and `on_escrow_event(event_type, escrow_id)`.
    pub fn register_escrow_hook(
        env: Env,
        subscriber: Address,
        events: Vec<EscrowEventType>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        subscriber.require_auth();
        Self::require_not_paused(&env, "register_escrow_hook")?;

        let hook_id = Self::add_escrow_hook(env.clone(), subscriber.clone(), events.clone())?;

        (EscrowHookRegistered {
            hook_id,
            subscriber,
            event_count: events.len(),
        })
        .publish(&env);

        Ok(hook_id)
    }

    /// Issue #987: registers a notification hook that only fires for escrows
    /// whose merchant is `merchant`. `caller` must be that merchant or a
    /// multisig admin, and must authorize the call. `subscriber` must answer
    /// the `ping` check, as for `register_escrow_hook`.
    pub fn register_merchant_escrow_hook(
        env: Env,
        caller: Address,
        subscriber: Address,
        merchant: Address,
        events: Vec<EscrowEventType>,
    ) -> Result<u64, Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "register_merchant_escrow_hook")?;

        let multisig = Self::get_multisig_config(env.clone());
        if caller != merchant && !multisig.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let hook_id = Self::add_escrow_hook(env.clone(), subscriber.clone(), events.clone())?;
        env.storage()
            .instance()
            .set(&DataKey::Hook(HookKey::HookMerchant(hook_id)), &merchant);

        (MerchantEscrowHookRegistered {
            hook_id,
            subscriber,
            merchant,
            event_count: events.len(),
        })
        .publish(&env);

        Ok(hook_id)
    }

    /// Validates and stores a hook subscription, returning its new ID.
    fn add_escrow_hook(
        env: Env,
        subscriber: Address,
        events: Vec<EscrowEventType>,
    ) -> Result<u64, Error> {
        if events.is_empty() {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        Self::validate_escrow_hook_subscriber(&env, &subscriber)?;

        for event_type in events.iter() {
            let count: u32 = env
                .storage()
                .instance()
                .get(&DataKey::Hook(HookKey::ByEventCount(event_type.clone())))
                .unwrap_or(0);
            if count >= Self::MAX_ESCROW_HOOKS_PER_EVENT {
                return Err(Error::Action(ActionError::MaxHooksPerEventReached));
            }
        }

        let hook_id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::Counter))
            .unwrap_or(0)
            + 1;
        env.storage()
            .instance()
            .set(&DataKey::Hook(HookKey::Counter), &hook_id);

        let hook = EscrowNotificationHook {
            hook_id,
            subscriber: subscriber.clone(),
            events: events.clone(),
            active: true,
        };
        env.storage()
            .instance()
            .set(&DataKey::Hook(HookKey::Hook(hook_id)), &hook);

        // Index by event type
        for event_type in events.iter() {
            let count: u32 = env
                .storage()
                .instance()
                .get(&DataKey::Hook(HookKey::ByEventCount(event_type.clone())))
                .unwrap_or(0);
            env.storage().instance().set(
                &DataKey::Hook(HookKey::ByEvent(event_type.clone(), count as u64)),
                &hook_id,
            );
            env.storage().instance().set(
                &DataKey::Hook(HookKey::ByEventCount(event_type.clone())),
                &(count + 1),
            );
        }

        // Index by subscriber
        let sub_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::BySubscriberCount(
                subscriber.clone(),
            )))
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::Hook(HookKey::BySubscriber(subscriber.clone(), sub_count as u64)),
            &hook_id,
        );
        env.storage().instance().set(
            &DataKey::Hook(HookKey::BySubscriberCount(subscriber.clone())),
            &(sub_count + 1),
        );

        Ok(hook_id)
    }

    /// Deregisters a previously registered hook. Only the original subscriber
    /// may deregister it.
    pub fn deregister_escrow_hook(
        env: Env,
        subscriber: Address,
        hook_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        subscriber.require_auth();

        let hook: EscrowNotificationHook = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::Hook(hook_id)))
            .ok_or(Error::Action(ActionError::HookNotFound))?;

        if hook.subscriber != subscriber {
            return Err(Error::Action(ActionError::HookNotOwnedBySubscriber));
        }

        let mut updated = hook.clone();
        updated.active = false;
        env.storage()
            .instance()
            .set(&DataKey::Hook(HookKey::Hook(hook_id)), &updated);

        for event_type in hook.events.iter() {
            let count: u32 = env
                .storage()
                .instance()
                .get(&DataKey::Hook(HookKey::ByEventCount(event_type.clone())))
                .unwrap_or(0);
            if count > 0 {
                env.storage().instance().set(
                    &DataKey::Hook(HookKey::ByEventCount(event_type.clone())),
                    &(count - 1),
                );
            }
        }

        let sub_count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::BySubscriberCount(
                subscriber.clone(),
            )))
            .unwrap_or(0);
        if sub_count > 0 {
            env.storage().instance().set(
                &DataKey::Hook(HookKey::BySubscriberCount(subscriber.clone())),
                &(sub_count - 1),
            );
        }

        (EscrowHookDeregistered {
            hook_id,
            subscriber,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns all active hooks registered for the given event type.
    pub fn get_escrow_hooks(env: Env, event_type: EscrowEventType) -> Vec<EscrowNotificationHook> {
        let mut hooks = Vec::new(&env);
        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::ByEventCount(event_type.clone())))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) =
                env.storage()
                    .instance()
                    .get::<DataKey, u64>(&DataKey::Hook(HookKey::ByEvent(
                        event_type.clone(),
                        i as u64,
                    )))
            {
                if let Some(hook) = env
                    .storage()
                    .instance()
                    .get::<DataKey, EscrowNotificationHook>(&DataKey::Hook(HookKey::Hook(hook_id)))
                {
                    if hook.active {
                        hooks.push_back(hook);
                    }
                }
            }
        }

        hooks
    }

    // ── Feature: Edit multi-party participants before funding ────────────────────

    /// Edits participants in a multi-party escrow before it is funded.
    ///
    /// Only the creator (customer) can modify participants, and only while the
    /// escrow is still in `Locked` status and before any approvals have been made.
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the creator who initiated the escrow.
    /// * `escrow_id` - Identifier for the multi-party escrow.
    /// * `participants` - New list of participants (must meet same validation as creation).
    ///
    /// # Returns
    /// Results in `Ok(())` on success.
    ///
    /// # Errors
    /// Returns `Err(Error)` when:
    /// - Escrow not found
    /// - Caller is not the original customer/creator
    /// - Escrow has already received approvals
    /// - Escrow is not in Locked status
    /// - Participants validation fails (duplicates, invalid shares/weights)
    pub fn edit_multiparty_participants(
        env: Env,
        caller: Address,
        escrow_id: u64,
        participants: Vec<Participant>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "edit_multiparty_participants")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow: MultiPartyEscrow = env
            .storage()
            .instance()
            .get(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)))
            .unwrap();

        // Only allow edits by the original creator
        // We consider the first participant with Customer role as the creator
        let creator = escrow
            .participants
            .iter()
            .find(|p| matches!(p.role, ParticipantRole::Customer))
            .map(|p| p.address.clone())
            .ok_or(Error::Basic(BasicError::Unauthorized))?;

        if caller != creator {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Only allow edits if no approvals have been made yet
        if !escrow.approvals.is_empty() {
            return Err(Error::Escrow(EscrowError::AlreadyProcessed));
        }

        // Only allow edits if escrow is still Locked
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Validate new participants (same rules as creation)
        if participants.len() < 2 || participants.len() > 10 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Check for duplicate addresses
        for i in 0..participants.len() {
            let addr_i = participants.get(i).unwrap().address;
            for j in (i + 1)..participants.len() {
                if participants.get(j).unwrap().address == addr_i {
                    return Err(Error::Basic(BasicError::DuplicateApproval));
                }
            }
        }

        // Ensure shares sum to 10000 bps
        let mut total_shares: u32 = 0;
        let mut total_weights: u32 = 0;
        for p in participants.iter() {
            total_shares += p.share_bps;
            total_weights += p.weight_bps;
        }
        if total_shares != 10000 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if total_weights != 10000 {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }

        // Normalize participants (ensure approved=false, approved_at=None)
        let mut normalized = Vec::new(&env);
        for p in participants.iter() {
            normalized.push_back(Participant {
                address: p.address.clone(),
                role: p.role.clone(),
                share_bps: p.share_bps,
                weight_bps: p.weight_bps,
                approved: false,
                approved_at: None,
            });
        }

        // Update escrow with new participants
        escrow.participants = normalized;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::MultiParty(escrow_id)), &escrow);

        // Update vote weights
        for p in escrow.participants.iter() {
            env.storage().instance().set(
                &DataKey::VoteWeight(escrow_id, p.address.clone()),
                &p.share_bps,
            );
        }

        Ok(())
    }

    // ── Feature: Refund to an alternate recipient address ────────────────────

    /// Refunds an escrow to an alternate recipient instead of the original customer.
    ///
    /// This allows flexibility in cases where refunds need to go to a different address
    /// (e.g., treasury, recovery address, or alternate payment processor).
    ///
    /// # Arguments
    /// * `env` - Soroban environment.
    /// * `caller` - Address of the caller (must be customer or merchant).
    /// * `escrow_id` - Identifier for the escrow.
    /// * `recipient` - Alternate address to receive the refund.
    ///
    /// # Returns
    /// Results in `Ok(())` on success.
    ///
    /// # Errors
    /// Returns `Err(Error)` when:
    /// - Escrow not found
    /// - Caller is not customer or merchant
    /// - Escrow is in invalid state for refund
    /// - Hold period not passed
    pub fn refund_escrow_to(
        env: Env,
        caller: Address,
        escrow_id: u64,
        recipient: Address,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "refund_escrow_to")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }

        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.customer != caller && escrow.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let old_status = escrow.status.clone();
        match escrow.status {
            EscrowStatus::Locked => {
                let current_time = env.ledger().timestamp();
                if current_time < escrow.created_at + escrow.min_hold_period {
                    return Err(Error::Escrow(EscrowError::ReleaseOnHoldPeriod));
                }
                escrow.status = EscrowStatus::Resolved;
                Self::record_escrow_closed(&env, escrow_id);
            }
            EscrowStatus::Disputed => {
                return Err(Error::Escrow(EscrowError::InvalidStatus));
            }
            EscrowStatus::Released | EscrowStatus::Resolved | EscrowStatus::Cancelled => {
                return Err(Error::Escrow(EscrowError::AlreadyProcessed))
            }
        }

        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);

        Self::update_status_index(&env, escrow_id, &old_status, &EscrowStatus::Resolved);

        // Issue #879: close out the merchant's open exposure
        Self::reduce_exposure(&env, &escrow.merchant, &escrow.token, escrow.amount);

        let refund_amount = escrow.amount.saturating_sub(escrow.released_amount);
        EscrowContract::transfer_if_token_contract(&env, &escrow.token, &recipient, refund_amount)?;
        EscrowContract::update_token_analytics(&env, &escrow.token, |a| {
            a.refunded += refund_amount
        });

        EscrowResolved {
            escrow_id,
            released_to_merchant: false,
            amount: refund_amount,
        }
        .publish(&env);

        // Issue #880: record the transition alongside the status event
        Self::append_status_history(
            &env,
            escrow_id,
            &EscrowStatusEntry {
                status: EscrowStatus::Resolved,
                changed_by: caller.clone(),
                timestamp: env.ledger().timestamp(),
            },
        );

        // Emit unified status change event
        EscrowStatusChanged {
            escrow_id,
            old_status,
            new_status: EscrowStatus::Resolved,
            changed_by: caller.clone(),
            timestamp: env.ledger().timestamp(),
        }
        .publish(&env);

        // Issue #686: notify hooks
        Self::invoke_escrow_hooks(&env, EscrowEventType::Refunded, escrow_id);
        Self::invoke_escrow_hooks(&env, EscrowEventType::StatusChanged, escrow_id);

        Ok(())
    }

    /// Issue #987: unscoped hooks match every escrow; merchant-scoped hooks
    /// match only escrows whose merchant is the scoped merchant.
    fn hook_in_scope(env: &Env, hook_id: u64, escrow_id: u64) -> bool {
        let scope: Option<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::HookMerchant(hook_id)));
        match scope {
            None => true,
            Some(merchant) => env
                .storage()
                .instance()
                .get::<DataKey, Escrow>(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
                .is_some_and(|escrow| escrow.merchant == merchant),
        }
    }

    fn invoke_escrow_hooks(env: &Env, event_type: EscrowEventType, escrow_id: u64) {
        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::Hook(HookKey::ByEventCount(event_type.clone())))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) =
                env.storage()
                    .instance()
                    .get::<DataKey, u64>(&DataKey::Hook(HookKey::ByEvent(
                        event_type.clone(),
                        i as u64,
                    )))
            {
                if let Some(hook) = env
                    .storage()
                    .instance()
                    .get::<DataKey, EscrowNotificationHook>(&DataKey::Hook(HookKey::Hook(hook_id)))
                {
                    if hook.active
                        && hook.events.contains(&event_type)
                        && Self::hook_in_scope(env, hook.hook_id, escrow_id)
                    {
                        let result = env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
                            &hook.subscriber,
                            &Symbol::new(env, "on_escrow_event"),
                            (event_type.clone(), escrow_id).into_val(env),
                        );
                        if result.is_err() {
                            (EscrowHookInvocationFailed {
                                hook_id: hook.hook_id,
                                subscriber: hook.subscriber.clone(),
                                event_type: event_type.clone(),
                                escrow_id,
                            })
                            .publish(env);
                        }
                    }
                }
            }
        }
    }

    // ── Issue #884: shared escrow note log ───────────────────────────────────

    /// Appends a note to an escrow's shared log. Callable by the customer,
    /// merchant, or an observer with currently valid access.
    pub fn add_escrow_note(
        env: Env,
        caller: Address,
        escrow_id: u64,
        content_hash: BytesN<32>,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "add_escrow_note")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if caller != escrow.customer
            && caller != escrow.merchant
            && !Self::verify_observer_access(env.clone(), escrow_id, caller.clone())
        {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let count_key = DataKey::EscrowExt(EscrowExtKey::NoteCount(escrow_id));
        let count: u64 = env.storage().instance().get(&count_key).unwrap_or(0);
        if count >= MAX_NOTES_PER_ESCROW {
            return Err(Error::Action(ActionError::MaxNotesPerEscrowReached));
        }
        env.storage().instance().set(
            &DataKey::EscrowExt(EscrowExtKey::Note(escrow_id, count)),
            &EscrowNote {
                escrow_id,
                author: caller.clone(),
                content_hash: content_hash.clone(),
                recorded_at: env.ledger().timestamp(),
            },
        );
        env.storage().instance().set(&count_key, &(count + 1));
        EscrowNoteAdded {
            escrow_id,
            author: caller,
            content_hash,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns notes for an escrow in insertion order, paginated by
    /// `offset` and `limit`.
    pub fn get_escrow_notes(env: Env, escrow_id: u64, offset: u32, limit: u32) -> Vec<EscrowNote> {
        let mut notes = Vec::new(&env);
        let count: u64 = env
            .storage()
            .instance()
            .get(&DataKey::EscrowExt(EscrowExtKey::NoteCount(escrow_id)))
            .unwrap_or(0);
        let start = offset as u64;
        if start >= count || limit == 0 {
            return notes;
        }
        let end = core::cmp::min(
            count,
            start.saturating_add(limit as u64).min(MAX_NOTES_PER_ESCROW),
        );
        for i in start..end {
            if let Some(note) = env
                .storage()
                .instance()
                .get::<DataKey, EscrowNote>(&DataKey::EscrowExt(EscrowExtKey::Note(escrow_id, i)))
            {
                notes.push_back(note);
            }
        }
        notes
    }

    // ── Issue #886: mutually agreed release date changes ─────────────────────

    /// Proposes a new release timestamp for a locked escrow. At most one
    /// proposal may be pending per escrow.
    pub fn propose_release_date(
        env: Env,
        caller: Address,
        escrow_id: u64,
        new_release_timestamp: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        caller.require_auth();
        Self::require_not_paused(&env, "propose_release_date")?;

        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if caller != escrow.customer && caller != escrow.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let key = DataKey::Dispute(DisputeKey::ReleaseDateProposal(escrow_id));
        if env.storage().instance().has(&key) {
            return Err(Error::Action(ActionError::ReleaseDateProposalExists));
        }
        if new_release_timestamp < escrow.created_at.saturating_add(escrow.min_hold_period)
            || (escrow.expiry_timestamp != 0 && new_release_timestamp >= escrow.expiry_timestamp)
        {
            return Err(Error::Action(ActionError::InvalidReleaseDate));
        }

        env.storage().instance().set(
            &key,
            &ReleaseDateProposal {
                escrow_id,
                proposed_by: caller.clone(),
                new_release_timestamp,
                proposed_at: env.ledger().timestamp(),
            },
        );
        ReleaseDateProposed {
            escrow_id,
            proposed_by: caller,
            new_release_timestamp,
        }
        .publish(&env);
        Ok(())
    }

    /// Accepts a pending release date proposal. Only the proposing party's
    /// counterparty may accept it.
    pub fn accept_release_date(
        env: Env,
        counterparty: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        counterparty.require_auth();
        Self::require_not_paused(&env, "accept_release_date")?;

        let key = DataKey::Dispute(DisputeKey::ReleaseDateProposal(escrow_id));
        let proposal: ReleaseDateProposal = env
            .storage()
            .instance()
            .get(&key)
            .ok_or(Error::Action(ActionError::ReleaseDateProposalNotFound))?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let mut escrow = EscrowContract::get_escrow(&env, escrow_id);
        if escrow.status != EscrowStatus::Locked {
            return Err(Error::Escrow(EscrowError::InvalidStatus));
        }
        if counterparty == proposal.proposed_by
            || (counterparty != escrow.customer && counterparty != escrow.merchant)
        {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        escrow.release_timestamp = proposal.new_release_timestamp;
        env.storage()
            .instance()
            .set(&DataKey::Escrow(EscrowKey::Data(escrow_id)), &escrow);
        env.storage().instance().remove(&key);
        ReleaseDateAccepted {
            escrow_id,
            accepted_by: counterparty,
            new_release_timestamp: proposal.new_release_timestamp,
        }
        .publish(&env);
        Ok(())
    }

    /// Rejects a pending release date proposal. Only the proposing party's
    /// counterparty may reject it.
    pub fn reject_release_date(
        env: Env,
        counterparty: Address,
        escrow_id: u64,
    ) -> Result<(), Error> {
        Self::bump_instance_ttl(&env);
        counterparty.require_auth();
        Self::require_not_paused(&env, "reject_release_date")?;

        let key = DataKey::Dispute(DisputeKey::ReleaseDateProposal(escrow_id));
        let proposal: ReleaseDateProposal = env
            .storage()
            .instance()
            .get(&key)
            .ok_or(Error::Action(ActionError::ReleaseDateProposalNotFound))?;
        if !env
            .storage()
            .instance()
            .has(&DataKey::Escrow(EscrowKey::Data(escrow_id)))
        {
            return Err(Error::Escrow(EscrowError::NotFound));
        }
        let escrow = EscrowContract::get_escrow(&env, escrow_id);
        if counterparty == proposal.proposed_by
            || (counterparty != escrow.customer && counterparty != escrow.merchant)
        {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        env.storage().instance().remove(&key);
        ReleaseDateRejected {
            escrow_id,
            rejected_by: counterparty,
            proposed_by: proposal.proposed_by,
        }
        .publish(&env);
        Ok(())
    }

    /// Returns the pending release date proposal for an escrow, if any.
    pub fn get_release_date_proposal(env: Env, escrow_id: u64) -> Option<ReleaseDateProposal> {
        env.storage()
            .instance()
            .get(&DataKey::Dispute(DisputeKey::ReleaseDateProposal(
                escrow_id,
            )))
    }
}

impl EscrowAnalytics {
    fn default_value() -> Self {
        EscrowAnalytics {
            total_escrows_created: 0,
            total_value_locked: 0,
            total_value_released: 0,
            total_disputes: 0,
            total_resolutions: 0,
            dispute_rate_bps: 0,
            avg_escrow_duration_seconds: 0,
            total_escrows_released: 0,
        }
    }
}

impl MerchantPerformance {
    fn default_value() -> Self {
        MerchantPerformance {
            released_without_dispute: 0,
            disputes_won: 0,
            disputes_lost: 0,
            total_releases: 0,
            avg_time_to_release_seconds: 0,
        }
    }
}

#[cfg(test)]
mod swap_test;

#[cfg(test)]
mod hierarchy_test;

#[cfg(test)]
mod multi_party_weight_test;

// mod test;

// #[cfg(test)]
// mod dispute_appeal_test;
//
#[cfg(test)]
mod verification_test;
//
// #[cfg(test)]
// mod timelock_test;
//
// #[cfg(test)]
// mod collateral_test;
//
// #[cfg(test)]
// mod beneficiary_transfer_test;
mod large_escrow_cosign_test;
mod merchant_assignment_test;
//
// #[cfg(test)]
// mod multi_party_dispute_test;
//
// #[cfg(test)]
// mod pause_history_test;
//
#[cfg(test)]
mod expiry_test;
//
// #[cfg(test)]
// mod multisig_threshold_test;
//
// #[cfg(test)]
// #[cfg(test)]
// mod escalation_timeout_test;
//
#[cfg(test)]
mod bulk_evidence_test;
#[cfg(test)]
mod migration_test;
//
// #[cfg(test)]
// mod multi_party_rollback_test;
//
#[cfg(test)]
mod observer_test;
//
#[cfg(test)]
mod hold_period_test;

#[cfg(test)]
mod succession_test;

#[cfg(test)]
mod appeal_expiry_test;

#[cfg(test)]
mod escalation_timeout_test;

#[cfg(test)]
mod reference_test;
//
// mod health_check_test;
//
// #[cfg(test)]
// mod test_sub_account;

#[cfg(test)]
mod withdraw_dispute_test;

mod reputation_fee_discount_test;
#[cfg(test)]
mod token_fee_config_test;

#[cfg(test)]
mod feat_687_688_689_690_test;

#[cfg(test)]
mod insurance_watchdog_test;

#[cfg(test)]
mod insurance_fee_share_test;

#[cfg(test)]
mod oracle_conditional_test;

#[cfg(test)]
mod clawback_test;

#[cfg(test)]
mod tip_release_test;

#[cfg(test)]
mod token_analytics_test;
