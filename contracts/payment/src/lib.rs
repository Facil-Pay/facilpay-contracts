// This contract uses a multi-level enum structure for DataKey and Error to stay within
// Soroban's 50-variant XDR limit. Each sub-enum must have <= 50 variants.
#![no_std]
// Contract entry points are the public ABI (and Soroban's generated client
// mirrors their arity), so their parameter lists can't be collapsed.
#![allow(clippy::too_many_arguments)]
use escrow::EscrowContractClient;
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, xdr::ToXdr, Address,
    Bytes, BytesN, Env, IntoVal, Map, String, Symbol, TryFromVal, Val, Vec,
};

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum Currency {
    XLM,
    USDC,
    USDT,
    BTC,
    ETH,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum PayoutFrequency {
    Immediate,
    Daily,
    Weekly,
    Monthly,
}

#[derive(Clone)]
#[contracttype]
pub enum ConfigKey {
    Admin,
    MultiSigConfig,
    FeeConfig,
    RateLimitConfig,
    DunningConfig,
    LoyaltyConfig,
    RiskFeeConfig,
    FinalityConfig,
    FeeRebateConfig,
    TierThresholds,
    LargePaymentThreshold,
    GlobalMerchantCount,
    PauseStateKey,
    MinSplitAmount,
    SchemaVersion,
    AllowedTokens,
    MaxForwardDepth,
    // Issue #669: reject payments to unregistered or deactivated merchants
    RequireRegisteredMerchants,
    // Issue #809: refund contract allowed to call `record_refund`
    RefundContract,
    // Issue #772: configurable batch size limit for recurring payments
    RecurringPaymentBatchLimit,
    // Issue #903: cap on open payment requests per (merchant, customer)
    MaxOpenRequests,
    // Issue #971: loyalty tiers as (lifetime_volume_threshold, multiplier_bps), ascending
    LoyaltyTiers,
}

#[derive(Clone)]
#[contracttype]
pub enum PaymentKey {
    Data(u64),
    Counter,
    Metadata(u64),
    Memo(u64),
    MemoVersion(u64),
    Tag(u64),
    Invoice(u64),
    InvoiceCounter,
    InvoicePaymentId(u64),
    PartialPaymentCounter(u64),
    OutstandingBalance(u64),
    PendingSettlement(u64),
    AccumulatedFees,
    LargePaymentCounter,
    Discount(u64),
    Tip(u64),
    StatusHistory(u64),
    // Issue #673: installment schedule
    InstallmentSchedule(u64),
    // Issue #674: hook counter and storage
    NotificationHookCounter,
    NotificationHook(u64),
    // Issue #662: merchant-initiated payment requests
    RequestCounter,
    Request(u64),
    // Issue #903: ids of open payment requests per (merchant, customer)
    OpenRequests(Address, Address),
    // Issue #809: refund-contract refund ids already applied to a payment
    RefundSynced(u64),
    // Reusable merchant payment links
    PaymentLinkCounter,
    PaymentLink(u64),
    // Issue #904: per-link revenue stats and payer-seen markers
    PaymentLinkStats(u64),
    PaymentLinkPayer(u64, Address),
    // Issue #966: accepted (token, amount) pairs, stored only for multi-token links
    PaymentLinkTokens(u64),
    // Issue #966: per-token stats and payer-seen markers for multi-token links
    PaymentLinkTokenStats(u64, Address),
    PaymentLinkTokenPayer(u64, Address, Address),
    // Issue #900: partial payments on payment requests
    RequestAllowPartial(u64),
    RequestPaidAmount(u64),
    RequestContributions(u64),
    // Issue #900: payment whose funds are already held by the contract
    Prefunded(u64),
    // Issue #961: referrer and commission snapshot for a payment within the window
    Referral(u64),
}

pub const MAX_MEMO_VERSIONS: u32 = 10;

/// Upper bound on status-history entries kept per payment (#682). A payment's
/// lifecycle has only a handful of transitions, so the oldest entry is dropped
/// once this bound is reached.
pub const MAX_STATUS_HISTORY: u32 = 10;

/// Rolling window, in seconds, over which a merchant's skip cap is counted (#666).
pub const SKIP_WINDOW_SECONDS: u64 = 365 * 86400;

/// Seconds a renewal above the customer's ceiling waits for approval before it
/// enters the dunning flow (#967).
pub const RENEWAL_APPROVAL_GRACE_SECONDS: u64 = 7 * 86400;

// Issue #965: subscriptions are normalised to a 30-day month when computing MRR.
const SECONDS_PER_MRR_MONTH: u64 = 30 * 86400;

/// Maximum number of (token, amount) pairs a multi-token payment link accepts (#966).
pub const MAX_PAYMENT_LINK_TOKENS: u32 = 10;

#[derive(Clone)]
#[contracttype]
pub enum SubscriptionKey {
    Data(u64),
    Counter,
    Metered(u64),
    MeteredCounter,
    Group(u64),
    GroupCounter,
    GroupMembership(u64),
    SkipUsage(u64),
    // Issue #680: token to switch to at the next billing cycle
    NextToken(u64),
    // Issue #665: pending merchant price proposal for a subscription
    PriceProposal(u64),
    // Issue #756: pull-payment mandates
    Mandate(u64),
    MandateCounter,
    // Issue #753: seat-based subscriptions
    Seats(u64),
    SeatCredit(u64),
    // Issue #902: merchant-set min/max seat bounds
    SeatBounds(u64),
    // Issue #973: seat count to apply at the next successful renewal
    ScheduledQuantity(u64),
    // Issue #770: churn reason recorded on cancellation
    CancellationReason(u64),
    // Issue #967: customer ceiling on a single renewal charge
    RenewalCeiling(u64),
    // Issue #967: renewal held above the ceiling, awaiting customer approval
    PendingRenewal(u64),
    // Issue #965: monthly amount this subscription currently contributes to its merchant's MRR
    MrrContribution(u64),
}

#[derive(Clone)]
#[contracttype]
pub enum FeatureKey {
    PaymentAnalytics,
    PlatformAnalyticsDaily(u64),
    PaymentForwardConfig(Address),
    OracleRateConfig(Currency),
    ConversionRate(Currency),
    MerchantRateLimit(Address),
    CustomerLoyaltyBalance(Address),
    CustomerSpendLimit(Address),
    PaymentChannel(u64),
    PaymentChannelCounter,
    SplitConfig(u64),
    SweepRecipient,
    SweepCounter,
    SweepHistory(u64),
    RouteOptions(Address, Address),
    PendingChannelSettlement(u64),
    SubscriptionLastAnnouncedCycle(u64),
    // Issue #974: request expiry warnings
    PaymentRequestExpiryAnnounced(u64),
    PaymentRequestExpiryCursor,
}

#[derive(Clone)]
#[contracttype]
pub enum DataKey {
    Config(ConfigKey),
    Payment(PaymentKey),
    Subscription(SubscriptionKey),
    Feature(FeatureKey),
    Customer(CustomerDataKey),
    Merchant(MerchantDataKey),
    State(StateDataKey),
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum BasicError {
    Unauthorized = 100,
    MetadataTooLarge = 101,
    NotesTooLarge = 102,
    InvalidCurrency = 103,
    InvalidBatchSize = 104,
    BatchPartialFailure = 105,
    RateLimitExceeded = 106,
    DailyVolumeExceeded = 107,
    AddressFlagged = 108,
    AddressAlreadyFlagged = 109,
    AmountExceedsLimit = 110,
    MultiSigNotInitialized = 111,
    InsufficientAdmins = 112,
    NotAnAdmin = 113,
    AlreadyApproved = 114,
    OracleCallFailed = 115,
    ContractPaused = 116,
    FunctionPaused = 117,
    InvalidTierThresholds = 118,
    OracleFeedStale = 119,
    OracleNotConfigured = 120,
    InvalidAmount = 121,
    VerificationLevelNotFound = 122,
    TierLimitsNotConfigured = 123,
    InvalidInterval = 124,
    InvalidBps = 125,
    SchemaAlreadyAtTarget = 126,
    InvalidInput = 127,
    NotFound = 128,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum PaymentError {
    NotFound = 200,
    InvalidStatus = 201,
    AlreadyProcessed = 202,
    Expired = 203,
    NotExpired = 204,
    NoExpiration = 205,
    TransferFailed = 206,
    RefundExceedsPayment = 207,
    NotYetDue = 208,
    ScheduledPaymentCancelled = 209,
    MetadataAlreadySet = 210,
    MetadataNotFound = 211,
    HashMismatch = 212,
    AlreadyFullyPaid = 213,
    InstallmentExceedsRemaining = 214,
    PartialPaymentNotFound = 215,
    MerchantRateLimitExceeded = 216,
    AmountRateLimitExceeded = 217,
    PayoutScheduleNotFound = 218,
    PayoutNotYetDue = 219,
    NothingToSettle = 220,
    BillingOverflow = 221,
    InvalidLineItem = 222,
    InvalidScheduleTime = 223,
    TokenNotAllowed = 224,
    // Issue #671
    InvalidStatusFilter = 225,
    // Issue #672
    InvalidExpiryDuration = 226,
    // Issue #673
    InstallmentScheduleAlreadySet = 227,
    InstallmentScheduleNotFound = 228,
    InstallmentScheduleTotalMismatch = 229,
    // Issue #674
    MaxHooksPerEventReached = 230,
    HookNotFound = 231,
    HookNotOwnedBySubscriber = 232,
    InvalidHookAddress = 233,
    NoEventsSpecified = 234,
    // Issue #662: merchant-initiated payment requests
    RequestNotFound = 235,
    RequestAlreadyPaid = 236,
    RequestCancelled = 237,
    RequestExpired = 238,
    RequestCustomerMismatch = 239,
    // Issue #669: merchant registry
    MerchantAlreadyRegistered = 240,
    MerchantNotRegistered = 241,
    MerchantInactive = 242,
    InvalidMerchantName = 243,
    // Issue #809: refund sync from the refund contract
    RefundContractNotSet = 244,
    // Reusable merchant payment links
    InvalidPaymentLinkAmount = 245,
    PaymentLinkNotFound = 246,
    PaymentLinkInactive = 247,
    PaymentLinkExpired = 248,
    PaymentLinkUsageCapReached = 249,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum SubscriptionError {
    NotFound = 300,
    NotActive = 301,
    PaymentNotDue = 302,
    MaxRetriesExceeded = 303,
    Ended = 304,
    DunningNotFound = 305,
    NotInDunning = 306,
    RetryNotDue = 307,
    GracePeriodExpired = 308,
    RetryTooEarly = 309,
    MeteredNotFound = 310,
    BillingCapExceeded = 311,
    GroupNotFound = 312,
    AlreadyInGroup = 313,
    GroupSizeLimitExceeded = 314,
    TrialExpired = 315,
    MaxTrialDurationExceeded = 316,
    MerchantPaused = 317,
    UsageCapExceeded = 318,
    SkipCapExceeded = 319,
    // Issue #667: exceeded max_pauses_per_year
    PauseLimitExceeded = 320,
    // Issue #756: pull-payment mandates
    InvalidMandate = 321,
    MandateNotFound = 322,
    MandateRevoked = 323,
    MandateExpired = 324,
    MandatePerChargeExceeded = 325,
    MandateTotalExceeded = 326,
    MandatePeriodCapExceeded = 327,
    // Issue #753: seat-based subscriptions
    InvalidQuantity = 328,
    // Subscription transfers
    SubscriptionNotTransferable = 329,
    InvalidTransferRecipient = 330,
    // Issue #906: price lock and price proposals
    PriceLocked = 331,
    PriceProposalNotFound = 332,
    PriceProposalExpired = 333,
    InvalidPriceLock = 334,
    // Issue #902: seat bounds on seat-based subscriptions
    SeatsOutOfBounds = 335,
    InvalidSeatBounds = 336,
    // Issue #967: renewal approval
    NotAwaitingApproval = 337,
    RenewalAwaitingApproval = 338,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum ProposalError {
    NotFound = 400,
    Expired = 401,
    AlreadyExecuted = 402,
    ThresholdNotMet = 403,
    RequiresMultiSig = 404,
    InsufficientApprovals = 405,
    ProposalExpired = 406,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum FeatureError {
    EscrowMappingNotFound = 500,
    EscrowBridgeFailed = 501,
    FeeConfigNotFound = 502,
    InsufficientFees = 503,
    ConditionNotMet = 504,
    ConditionAlreadyEvaluated = 505,
    AutoEscrowRuleNotFound = 506,
    AutoEscrowBelowMinimum = 507,
    AutoEscrowAlreadyTriggered = 508,
    ConditionEvaluationFailed = 509,
    ConditionRuntimeNotMet = 510,
    InvalidFeeConfig = 511,
    ChannelNotFound = 512,
    InvalidSignature = 513,
    InvalidNonce = 514,
    ChannelClosed = 515,
    ChannelExpired = 516,
    ChannelNotExpired = 517,
    InvalidSplitShares = 518,
    TooManyRecipients = 519,
    InvalidCounterparty = 540,
    SplitConfigNotFound = 520,
    SplitAlreadyExecuted = 521,
    LoyaltyNotConfigured = 522,
    InsufficientPoints = 523,
    PointsExpired = 524,
    NothingToSweep = 525,
    SweepRecipientNotSet = 526,
    SpendLimitExceeded = 527,
    SpendLimitNotConfigured = 528,
    SettlementNotReady = 529,
    FinalityConfigNotFound = 530,
    SettlementAlreadyFinalized = 531,
    RebateThresholdNotMet = 532,
    RebateAlreadyClaimed = 533,
    RebateConfigNotFound = 534,
    ForwardConfigNotFound = 535,
    ForwardLoop = 536,
    InvalidForwardBps = 537,
    SenderIsRecipient = 538,
    BelowMinSplitAmount = 539,
    // Issue #385: claimed settlement amounts must sum exactly to the channel deposit.
    BalanceSumMismatch = 541,
    // Issue #678: challenge window settlement
    ChallengeWindowOpen = 542,
    ChallengeWindowClosed = 543,
    NoPendingSettlement = 544,
    // Issue #680: subscription token change
    TokenNotAllowedForMerchant = 545,
    // Issue #767: auto-complete escrowed payment after confirmation timeout
    NoConfirmationTimeout = 546,
    ConfirmationTimeoutNotExpired = 547,
    // Issue #900: partial payments on payment requests
    RequestOverpayment = 548,
    PartialPaymentNotAllowed = 549,
}

// Overflow feature errors: `FeatureError` is at the Soroban 50-case limit.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum FeatureExtError {
    // Issue #903: merchant reached the open payment request cap for a customer
    OpenRequestLimitReached = 550,
    // Issue #901: rolling reserve on merchant payouts
    InvalidRollingReserve = 551,
    NoReleasableReserve = 552,
    // Issue #969: scheduled payment series
    InvalidSeriesCount = 553,
    SeriesNotFound = 554,
    SeriesAlreadyCancelled = 555,
}

// Payment link errors: kept out of `PaymentError`, which is at the 50-case limit.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
#[contracterror]
pub enum PaymentLinkError {
    // Issue #966: the token is not one of the link's accepted tokens
    TokenNotAccepted = 553,
    // Issue #966: empty, duplicate or too many tokens in a multi-token link
    InvalidPaymentLinkTokens = 554,
    // Issue #966: per-link stats are not defined for multi-token links; use the per-token getter
    MultiTokenStatsRequired = 555,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Error {
    Basic(BasicError),
    Payment(PaymentError),
    Subscription(SubscriptionError),
    Proposal(ProposalError),
    Feature(FeatureError),
    FeatureExt(FeatureExtError),
    PaymentLink(PaymentLinkError),
}

impl Error {
    /// Converts this error variant to its raw `u32` discriminant for Soroban's
    /// `InvokeError` compatibility.
    ///
    /// # Returns
    /// The `u32` discriminant corresponding to this error variant.
    pub fn to_u32(&self) -> u32 {
        match self {
            Error::Basic(e) => *e as u32,
            Error::Payment(e) => *e as u32,
            Error::Subscription(e) => *e as u32,
            Error::Proposal(e) => *e as u32,
            Error::Feature(e) => *e as u32,
            Error::FeatureExt(e) => *e as u32,
            Error::PaymentLink(e) => *e as u32,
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
            if (550..=557).contains(&code) {
                return Ok(Error::FeatureExt(unsafe {
                    core::mem::transmute::<u32, FeatureExtError>(code)
                }));
            }
            if (349..=350).contains(&code) {
                return Ok(Error::Plan(unsafe {
                    core::mem::transmute::<u32, PlanError>(code)
                }));
            }
            if (500..=549).contains(&code) {
                return Ok(Error::Feature(unsafe {
                    core::mem::transmute::<u32, FeatureError>(code)
                }));
            }
            if (400..=406).contains(&code) {
                return Ok(Error::Proposal(unsafe {
                    core::mem::transmute::<u32, ProposalError>(code)
                }));
            }
            if (300..=338).contains(&code) {
                return Ok(Error::Subscription(unsafe {
                    core::mem::transmute::<u32, SubscriptionError>(code)
                }));
            }
            if (200..=249).contains(&code) {
                return Ok(Error::Payment(unsafe {
                    core::mem::transmute::<u32, PaymentError>(code)
                }));
            }
            if (100..=128).contains(&code) {
                return Ok(Error::Basic(unsafe {
                    core::mem::transmute::<u32, BasicError>(code)
                }));
            }
        }
        Err(error)
    }
}

// impl FromVal<Env, Error> for Val {
//     fn from_val(env: &Env, v: &Error) -> Self {
//         soroban_sdk::Error::from(v).into_val(env)
//     }
// }

impl TryFromVal<Env, Val> for Error {
    type Error = soroban_sdk::ConversionError;
    fn try_from_val(env: &Env, val: &Val) -> Result<Self, Self::Error> {
        let error: soroban_sdk::Error =
            soroban_sdk::Error::try_from_val(env, val).map_err(|_| soroban_sdk::ConversionError)?;
        Error::try_from(error).map_err(|_| soroban_sdk::ConversionError)
    }
}

// Core payment data keys (≤50 variants for Soroban XDR spec limit)

// Customer-specific data keys
#[derive(Clone)]
#[contracttype]
pub enum CustomerDataKey {
    Payments(Address, u64),
    PaymentCount(Address),
    Subscriptions(Address, u64),
    SubscriptionCount(Address),
    Analytics(Address),
    RateLimit(Address),
    FlagReason(Address),
    Allowlist(Address),
    FeeWaiver(Address),
    MerchantVolume(Address, Address),
    MerchantList(Address, u64),
    MerchantCount(Address),
    MonthlyVolume(Address, u64),
    HourCount(Address, u32),
}

// Merchant-specific data keys
#[derive(Clone)]
#[contracttype]
pub enum MerchantDataKey {
    Payments(Address, u64),
    PaymentCount(Address),
    Subscriptions(Address, u64),
    SubscriptionCount(Address),
    Analytics(Address),
    FeeRecord(Address),
    AnalyticsBucket(Address, u64),
    GlobalList(u64),
    PayoutSchedule(Address),
    RebateAccrual(Address),
    PendingSettlementCount(Address),
    PendingSettlementIndex(Address, u64),
    VerificationLevel(Address),
    VerificationTierLimit(MerchantVerificationLevel),
    MerchantPaymentsPage(Address, u64),
    MerchantPaused(Address),
    MerchantActiveSubscriptions(Address, u64),
    MerchantActiveSubscriptionCount(Address),
    ActiveSubscriptionIndex(u64),
    SkipCap(Address),
    // Issue #963: admin payout hold; value is the reason code
    PayoutHold(Address),
    // Issue #956: payout split (merchant, token) -> [(recipient, share_bps)]
    PayoutSplit(Address, Address),
    // Issue #954: minimum accumulated amount for a scheduled payout (absent = 0)
    PayoutMinAmount(Address),
    // Issue #680: merchant-level token allowlist for subscriptions
    MerchantAllowedTokens(Address),
    // Issue #681: refund the unused portion when a subscription is cancelled
    RefundUnusedOnCancel(Address),
    // Issue #672: per-merchant default expiry seconds
    DefaultPaymentExpiry(Address),
    // Issue #674: notification hook indices
    HooksByEvent(PaymentEventType, u64),
    HooksByEventCount(PaymentEventType),
    SubscriberHooks(Address, u64),
    SubscriberHookCount(Address),
    // Issue #669: merchant registry profile
    Profile(Address),
    // Issue #770: churn counters, per merchant and per cancellation reason
    ChurnTotal(Address),
    ChurnCount(Address, u32),
    // Issue #765: per-day merchant settlement bucket
    DailySettlement(Address, u64),
    // Issue #906: price lock for subscriptions created before a cutoff
    PriceLock(Address),
    // Issue #951: plan ids per merchant (100 per page) and the total count
    MerchantPlanPage(Address, u64),
    MerchantPlanCount(Address),
    // Issue #901: rolling reserve config, held slices (merchant, index) with a
    // head/count cursor, and the total currently held per (merchant, token).
    RollingReserveConfig(Address),
    RollingReserveSlice(Address, u64),
    RollingReserveHead(Address),
    RollingReserveCount(Address),
    RollingReserveHeld(Address, Address),
    // Issue #965: monthly recurring revenue of active subscriptions, per (merchant, token)
    MrrTotal(Address, Address),
    // Rolling reserve held across all merchants, per token (solvency reporting).
    RollingReserveHeldTotal(Address),
}

// State and proposal data keys
#[derive(Clone)]
#[contracttype]
pub enum StateDataKey {
    DunningState(u64),
    EscrowedPayment(u64),
    EscrowedPaymentDispute(u64),
    ConditionalPayment(u64),
    ScheduledPayment(u64),
    AdminProposal(String),
    LargePaymentProposal(u64),
    PauseHistoryEntry(u64),
    PauseHistoryCount,
    // Auto-escrow
    AutoEscrowRule(Address),
    AutoEscrowTriggered(u64),
    PartialPaymentRecord(u64, u32), // payment_id, installment_number
    SettlementFinalized(u64),
    ScheduledPaymentCounter,
    // Issue #969: scheduled payment series
    PaymentSeries(u64),
    PaymentSeriesCounter,
    // Issue #775: index of subscriptions by `next_payment_at` so keepers can
    // query due subscriptions without scanning every one.
    SubscriptionDueIndex,
    SubscriptionDueBucket(u64), // next_payment_at -> Vec<subscription_id>
}

// Issue #648: storage tier routing.
//
// Instance storage is a single ledger entry that is loaded in full on every
// invocation and has a hard size limit, so it only holds small, bounded,
// contract-global state (config, pause state, global counters). Every key that
// grows with usage — anything keyed by a record id or a user address — lives in
// persistent storage, where each entry is independent and carries its own TTL.

/// Approximate number of ledgers closed per day (5-second ledgers).
const LEDGERS_PER_DAY: u32 = 17_280;
/// Persistent entries are extended once their TTL drops below this (~30 days).
pub const PERSISTENT_TTL_THRESHOLD: u32 = 30 * LEDGERS_PER_DAY;
/// Persistent entries are extended to this TTL on read and write (~90 days).
pub const PERSISTENT_TTL_EXTEND_TO: u32 = 90 * LEDGERS_PER_DAY;

impl DataKey {
    /// Returns `true` for keys kept in instance storage: small, bounded,
    /// contract-global state. All other keys are per-record or per-user and are
    /// kept in persistent storage.
    pub fn is_instance(&self) -> bool {
        match self {
            DataKey::Config(_) => true,
            DataKey::Payment(k) => matches!(
                k,
                PaymentKey::Counter
                    | PaymentKey::AccumulatedFees
                    | PaymentKey::LargePaymentCounter
                    | PaymentKey::NotificationHookCounter
                    | PaymentKey::RequestCounter
                    | PaymentKey::PaymentLinkCounter
            ),
            DataKey::Subscription(k) => matches!(
                k,
                SubscriptionKey::Counter
                    | SubscriptionKey::MeteredCounter
                    | SubscriptionKey::GroupCounter
                    | SubscriptionKey::MandateCounter
                    | SubscriptionKey::PlanCounter
            ),
            DataKey::Feature(k) => matches!(
                k,
                FeatureKey::PaymentAnalytics
                    | FeatureKey::PaymentChannelCounter
                    | FeatureKey::SweepRecipient
                    | FeatureKey::SweepCounter
                    | FeatureKey::OracleRateConfig(_)
                    | FeatureKey::ConversionRate(_)
            ),
            DataKey::Customer(_) => false,
            DataKey::Merchant(k) => matches!(
                k,
                MerchantDataKey::VerificationTierLimit(_) | MerchantDataKey::HooksByEventCount(_)
            ),
            DataKey::State(k) => matches!(
                k,
                StateDataKey::PauseHistoryCount
                    | StateDataKey::ScheduledPaymentCounter
                    | StateDataKey::PaymentSeriesCounter
            ),
        }
    }
}

/// Storage accessor that routes each [`DataKey`] to its storage tier (see
/// [`DataKey::is_instance`]) and extends the TTL of persistent entries on every
/// read and write, so call sites never name the storage type themselves.
pub(crate) struct Store<'a>(&'a Env);

impl Store<'_> {
    pub(crate) fn get<V: TryFromVal<Env, Val>>(&self, key: &DataKey) -> Option<V> {
        if key.is_instance() {
            return self.0.storage().instance().get(key);
        }
        let persistent = self.0.storage().persistent();
        let value = persistent.get(key);
        if value.is_some() {
            persistent.extend_ttl(key, PERSISTENT_TTL_THRESHOLD, PERSISTENT_TTL_EXTEND_TO);
        }
        value
    }

    pub(crate) fn set<V: IntoVal<Env, Val>>(&self, key: &DataKey, val: &V) {
        if key.is_instance() {
            self.0.storage().instance().set(key, val);
        } else {
            let persistent = self.0.storage().persistent();
            persistent.set(key, val);
            persistent.extend_ttl(key, PERSISTENT_TTL_THRESHOLD, PERSISTENT_TTL_EXTEND_TO);
        }
    }

    pub(crate) fn has(&self, key: &DataKey) -> bool {
        if key.is_instance() {
            self.0.storage().instance().has(key)
        } else {
            self.0.storage().persistent().has(key)
        }
    }

    pub(crate) fn remove(&self, key: &DataKey) {
        if key.is_instance() {
            self.0.storage().instance().remove(key);
        } else {
            self.0.storage().persistent().remove(key);
        }
    }
}

pub(crate) trait StoreExt {
    /// Tier-routed access to the contract's [`DataKey`] storage.
    fn store(&self) -> Store<'_>;
}

impl StoreExt for Env {
    fn store(&self) -> Store<'_> {
        Store(self)
    }
}

#[derive(Clone)]
#[contracttype]
pub struct PayoutSchedule {
    pub merchant: Address,
    pub token: Address,
    pub frequency: PayoutFrequency,
    pub next_payout_at: u64,
    pub accumulated: i128,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum PaymentStatus {
    Pending,
    Completed,
    Refunded,
    PartialRefunded,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum SubscriptionStatus {
    Active,
    Paused,
    Cancelled,
    Expired,
    InDunning,
    Suspended,
    // Issue #967: renewal exceeded the customer's ceiling and awaits approval
    AwaitingApproval,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum ConditionType {
    TimestampAfter(u64),
    TimestampBefore(u64),
    OraclePrice(Address, String, i128, PriceComparison),
    CrossContractState(Address, BytesN<32>),
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub enum PriceComparison {
    GreaterThan,
    LessThan,
    EqualTo,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct SubscriptionTrialData {
    pub period_seconds: u64,
    pub ends_at: u64,
    pub converted: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct SubscriptionPauseData {
    pub last_paused_at: u64,
    pub total_pause_duration: u64,
    pub proration_enabled: bool,
    pub max_pause_seconds: u64,   // 0 = unlimited (issue #667)
    pub max_pauses_per_year: u32, // 0 = unlimited (issue #667)
    pub pauses_this_year: u32,    // count of pauses in the current year window
    pub year_window_start: u64,   // timestamp when the current year window began
}

#[derive(Clone)]
#[contracttype]
pub struct Subscription {
    pub id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub currency: Currency,
    pub interval: u64, // seconds between payments
    pub duration: u64, // total seconds the subscription lives (0 = indefinite)
    pub status: SubscriptionStatus,
    pub created_at: u64,
    pub next_payment_at: u64,
    pub ends_at: u64,       // 0 = no hard end
    pub payment_count: u64, // successful executions so far
    pub retry_count: u64,   // consecutive failed attempts on current cycle
    pub max_retries: u64,   // max retries before marking failed cycle skipped
    pub metadata: String,
    pub trial_data: SubscriptionTrialData,
    pub pause_data: SubscriptionPauseData,
    pub cancel_at_period_end: bool, // issue #664: schedule cancellation at next billing date
}

// issue #665: pending merchant price-change proposal awaiting customer acceptance
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct SubscriptionPriceProposal {
    pub new_amount: i128,
    pub effective_from: u64, // billing-cycle timestamp; 0 = apply on next billing
    /// Set by `accept_subscription_price`; only accepted proposals are applied.
    pub accepted: bool,
}

/// Merchant-level price lock (#906): subscriptions created before
/// `created_before` keep their price until `lock_until`.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct MerchantPriceLock {
    pub created_before: u64,
    pub lock_until: u64,
}

// issue #753: seat count and per-seat price of a subscription. The billed
// `Subscription::amount` is always `unit_amount * quantity`. Subscriptions
// without a stored record are treated as `quantity = 1, unit_amount = amount`.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct SubscriptionSeats {
    pub quantity: u32,
    pub unit_amount: i128,
}

// Issue #902: optional seat bounds on a seat-based subscription.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct SeatBounds {
    pub min_seats: Option<u32>,
    pub max_seats: Option<u32>,
}

/// Issue #965: the MRR a subscription currently adds to its merchant's total for `token`.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct MrrContribution {
    pub merchant: Address,
    pub token: Address,
    pub monthly_amount: i128,
}

/// Reason a subscription was cancelled (#770).
///
/// Cancellations made through the legacy `cancel_subscription` entry point are
/// recorded as [`CancellationReason::Unspecified`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum CancellationReason {
    Unspecified,
    TooExpensive,
    MissingFeatures,
    PoorQuality,
    TechnicalIssues,
    CustomerSupport,
    SwitchingProvider,
    BusinessClosure,
    Other,
}

impl CancellationReason {
    /// Stable numeric code for the reason, used as a storage key component.
    pub fn code(&self) -> u32 {
        match self {
            CancellationReason::Unspecified => 0,
            CancellationReason::TooExpensive => 1,
            CancellationReason::MissingFeatures => 2,
            CancellationReason::PoorQuality => 3,
            CancellationReason::TechnicalIssues => 4,
            CancellationReason::CustomerSupport => 5,
            CancellationReason::SwitchingProvider => 6,
            CancellationReason::BusinessClosure => 7,
            CancellationReason::Other => 8,
        }
    }

    /// Reverse of [`CancellationReason::code`].
    pub fn from_code(code: u32) -> Option<CancellationReason> {
        match code {
            0 => Some(CancellationReason::Unspecified),
            1 => Some(CancellationReason::TooExpensive),
            2 => Some(CancellationReason::MissingFeatures),
            3 => Some(CancellationReason::PoorQuality),
            4 => Some(CancellationReason::TechnicalIssues),
            5 => Some(CancellationReason::CustomerSupport),
            6 => Some(CancellationReason::SwitchingProvider),
            7 => Some(CancellationReason::BusinessClosure),
            8 => Some(CancellationReason::Other),
            _ => None,
        }
    }
}

/// Per-merchant churn summary (#770).
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct ChurnAnalytics {
    pub merchant: Address,
    /// Total number of subscriptions cancelled for this merchant.
    pub total_cancellations: u64,
    /// Number of cancellations per reason.
    pub by_reason: Map<CancellationReason, u64>,
}

/// One entry in a payment's status history (#682).
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct PaymentStatusEntry {
    pub status: PaymentStatus,
    pub timestamp: u64,
    pub actor: Address,
}

/// Skips consumed by a subscription within the current rolling year (#666).
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct SubscriptionSkipUsage {
    pub window_start: u64,
    pub count: u32,
}

/// A customer's standing authorization for a merchant to pull variable
/// amounts, bounded by per-charge, per-period and lifetime caps (#756).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Mandate {
    pub mandate_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub max_per_charge: i128,
    pub max_total: i128,
    pub period_seconds: u64,
    pub max_per_period: i128,
    pub expires_at: u64,
    pub created_at: u64,
    /// Sum of every charge made against the mandate.
    pub total_charged: i128,
    /// Start of the current period; periods are aligned to `created_at`.
    pub period_start: u64,
    /// Sum of the charges made in the current period.
    pub period_charged: i128,
    pub charge_count: u32,
    pub revoked: bool,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TestError {
    PaymentNotFound = 1,
    InvalidStatus = 2,
    AlreadyProcessed = 3,
    Unauthorized = 4,
    PaymentExpired = 5,
    NotExpired = 6,
    NoExpiration = 7,
    TransferFailed = 8,
    MetadataTooLarge = 9,
    NotesTooLarge = 10,
    InvalidCurrency = 11,
    RefundExceedsPayment = 12,
    SubscriptionNotFound = 13,
    SubscriptionNotActive = 14,
    PaymentNotDue = 15,
    MaxRetriesExceeded = 16,
    SubscriptionEnded = 17,
    InvalidBatchSize = 18,
    BatchPartialFailure = 19,
    RateLimitExceeded = 20,
    DailyVolumeExceeded = 21,
    AddressFlagged = 60,
    AddressAlreadyFlagged = 61,
    AmountExceedsLimit = 23,
    DunningNotFound = 24,
    SubscriptionNotInDunning = 25,
    RetryNotDue = 26,
    GracePeriodExpired = 27,
    EscrowMappingNotFound = 28,
    EscrowBridgeFailed = 29,
    MultiSigNotInitialized = 30,
    ProposalNotFound = 31,
    ProposalExpired = 32,
    ProposalAlreadyExecuted = 33,
    MultiSigThresholdNotMet = 34,
    InsufficientAdmins = 35,
    NotAnAdmin = 36,
    AlreadyApproved = 37,
    FeeConfigNotFound = 38,
    InsufficientFees = 39,
    ConditionNotMet = 40,
    ConditionAlreadyEvaluated = 41,
    OracleCallFailed = 42,
    ContractPaused = 43,
    FunctionPaused = 44,
    InvalidTierThresholds = 45,
    AutoEscrowRuleNotFound = 46,
    AutoEscrowBelowMinimum = 47,
    AutoEscrowAlreadyTriggered = 48,
    PaymentNotYetDue = 54,
    ScheduledPaymentCancelled = 55,
    OracleFeedStale = 58,
    OracleNotConfigured = 59,
    ConditionEvaluationFailed = 62,
    ConditionRuntimeNotMet = 63,
    RetryTooEarly = 56,
    PaymentRequiresMultiSig = 64,
    InsufficientPaymentApprovals = 65,
    PaymentProposalExpired = 66,
    MetadataAlreadySet = 67,
    MetadataNotFound = 68,
    HashMismatch = 69,
    PaymentAlreadyFullyPaid = 52,
    InstallmentExceedsRemaining = 53,
    PartialPaymentNotFound = 70,
    MerchantRateLimitExceeded = 50,
    AmountRateLimitExceeded = 51,
    InvalidFeeConfig = 71,
    InvalidAmount = 72,
    ChannelNotFound = 73,
    InvalidSignature = 74,
    InvalidNonce = 75,
    ChannelClosed = 76,
    ChannelExpired = 77,
    ChannelNotExpired = 78,
    MeteredSubscriptionNotFound = 79,
    BillingCapExceeded = 80,
    InvalidSplitShares = 85,
    TooManyRecipients = 86,
    SplitConfigNotFound = 87,
    SplitAlreadyExecuted = 88,
    LoyaltyNotConfigured = 100,
    InsufficientPoints = 101,
    PointsExpired = 102,
    // Fee sweep (#216)
    NothingToSweep = 114,
    SweepRecipientNotSet = 115,
    // Customer spend limits (#217)
    SpendLimitExceeded = 116,
    SpendLimitNotConfigured = 117,
    // Subscription groups (#218)
    GroupNotFound = 118,
    SubscriptionAlreadyInGroup = 119,
    GroupSizeLimitExceeded = 120,
    // Finality delay (#219)
    SettlementNotReady = 121,
    FinalityConfigNotFound = 122,
    SettlementAlreadyFinalized = 123,
    VerificationLevelNotFound = 95,
    TierLimitsNotConfigured = 96,
    // Fee rebate programme
    RebateThresholdNotMet = 106,
    RebateAlreadyClaimed = 107,
    RebateConfigNotFound = 108,
    PayoutScheduleNotFound = 89,
    PayoutNotYetDue = 90,
    NothingToSettle = 91,
    // Payment forwarding (#220)
    ForwardConfigNotFound = 109,
    ForwardLoop = 110,
    InvalidForwardBps = 111,
    // Arithmetic safety
    BillingOverflow = 124,
    InvalidInterval = 125,
    // Subscription transfer
    SubscriptionTransferNotAllowed = 126,
    InvalidTransferRecipient = 127,
    SubscriptionNotTransferable = 128,
}

// Manual trait implementations replacing #[contracterror] (105 variants exceed the 50-variant XDR spec limit)
// impl From<Error> for soroban_sdk::Error {
//     #[inline(always)]
//     fn from(val: Error) -> soroban_sdk::Error {
//         <_ as From<&Error>>::from(&val)
//     }
// }
// impl From<&Error> for soroban_sdk::Error {
//     #[inline(always)]
//     fn from(val: &Error) -> soroban_sdk::Error {
//         soroban_sdk::Error::from_contract_error(*val.to_u32())
//     }
// }
// impl TryFrom<soroban_sdk::Error> for Error {
//     type Error = soroban_sdk::Error;
//     #[inline(always)]
//     fn try_from(error: soroban_sdk::Error) -> Result<Self, soroban_sdk::Error> {
//         if error.is_type(soroban_sdk::xdr::ScErrorType::Contract) {
//             let code = error.get_code();
//             if matches!(code, 1..=21 | 23..=48 | 50..=56 | 58..=80 | 85..=91 | 95..=96 | 100..=102 | 106..=111 | 114..=125)
//             {
//                 // SAFETY: Error is #[repr(u32)] and all valid discriminants are covered by the matches! guard above
//                 Ok(unsafe { core::mem::transmute::<u32, Error>(code) })
//             } else {
//                 Err(error)
//             }
//         } else {
//             Err(error)
//         }
//     }
// }
impl TryFrom<&soroban_sdk::Error> for Error {
    type Error = soroban_sdk::Error;
    #[inline(always)]
    fn try_from(error: &soroban_sdk::Error) -> Result<Self, soroban_sdk::Error> {
        <_ as TryFrom<soroban_sdk::Error>>::try_from(*error)
    }
}
impl From<Error> for soroban_sdk::InvokeError {
    #[inline(always)]
    fn from(val: Error) -> soroban_sdk::InvokeError {
        <_ as From<&Error>>::from(&val)
    }
}
// impl From<&Error> for soroban_sdk::InvokeError {
//     #[inline(always)]
//     fn from(val: &Error) -> soroban_sdk::InvokeError {
//         soroban_sdk::InvokeError::Contract(*val as u32)
//     }
// }

impl From<&Error> for soroban_sdk::InvokeError {
    fn from(e: &Error) -> Self {
        soroban_sdk::InvokeError::Contract(e.to_u32())
    }
}

impl TryFrom<soroban_sdk::InvokeError> for Error {
    type Error = soroban_sdk::InvokeError;
    #[inline(always)]
    fn try_from(error: soroban_sdk::InvokeError) -> Result<Self, soroban_sdk::InvokeError> {
        match error {
            soroban_sdk::InvokeError::Abort => Err(error),
            soroban_sdk::InvokeError::Contract(code) => {
                soroban_sdk::Error::from_contract_error(code)
                    .try_into()
                    .map_err(|_| error)
            }
        }
    }
}
impl TryFrom<&soroban_sdk::InvokeError> for Error {
    type Error = soroban_sdk::InvokeError;
    #[inline(always)]
    fn try_from(error: &soroban_sdk::InvokeError) -> Result<Self, soroban_sdk::InvokeError> {
        <_ as TryFrom<soroban_sdk::InvokeError>>::try_from(*error)
    }
}
// impl soroban_sdk::TryFromVal<soroban_sdk::Env, soroban_sdk::Val> for Error {
//     type Error = soroban_sdk::ConversionError;
//     #[inline(always)]
//     fn try_from_val(
//         env: &soroban_sdk::Env,
//         val: &soroban_sdk::Val,
//     ) -> Result<Self, soroban_sdk::ConversionError> {
//         use soroban_sdk::TryIntoVal;
//         let error: soroban_sdk::Error = val.try_into_val(env)?;
//         error.try_into().map_err(|_| soroban_sdk::ConversionError)
//     }
// }
impl soroban_sdk::TryFromVal<soroban_sdk::Env, Error> for soroban_sdk::Val {
    type Error = soroban_sdk::ConversionError;
    #[inline(always)]
    fn try_from_val(
        _env: &soroban_sdk::Env,
        val: &Error,
    ) -> Result<Self, soroban_sdk::ConversionError> {
        let error: soroban_sdk::Error = val.into();
        Ok(error.into())
    }
}
impl soroban_sdk::TryFromVal<soroban_sdk::Env, &Error> for soroban_sdk::Val {
    type Error = soroban_sdk::ConversionError;
    #[inline(always)]
    fn try_from_val(
        env: &soroban_sdk::Env,
        val: &&Error,
    ) -> Result<Self, soroban_sdk::ConversionError> {
        <_ as soroban_sdk::TryFromVal<soroban_sdk::Env, Error>>::try_from_val(env, *val)
    }
}

// Issue #756: pull-payment mandates
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MandateCreated {
    pub mandate_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub max_per_charge: i128,
    pub max_total: i128,
    pub period_seconds: u64,
    pub max_per_period: i128,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MandateCharged {
    pub mandate_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub memo: String,
    pub total_charged: i128,
    pub period_charged: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MandateRevoked {
    pub mandate_id: u64,
    pub customer: Address,
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentCreated {
    pub payment_id: u64,
    pub customer: Address,
    /// Address that funded the payment (#771). Equals `customer` unless the
    /// payment was created through `create_payment_for`.
    pub payer: Address,
    pub merchant: Address,
    pub amount: i128,
}

// Issue #969: scheduled payment series
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentSeriesScheduled {
    pub series_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub count: u32,
    pub first_payment_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentSeriesCancelled {
    pub series_id: u64,
    pub cancelled_count: u32,
    pub refunded_amount: i128,
}

// Issue #662: merchant-initiated payment requests
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestCreated {
    pub request_id: u64,
    pub merchant: Address,
    pub customer: Option<Address>,
    pub amount: i128,
    pub token: Address,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestPaid {
    pub request_id: u64,
    pub payment_id: u64,
    pub customer: Address,
}

/// Emitted when the admin sets the open payment request cap (#903).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaxOpenRequestsSet {
    pub max_open_requests: u32,
    pub set_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestCancelled {
    pub request_id: u64,
    pub merchant: Address,
}

// Issue #900: merchant toggled partial payments on a payment request
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestPartialSet {
    pub request_id: u64,
    pub merchant: Address,
    pub allow_partial: bool,
}

// Issue #900: a customer paid part of a payment request
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestPartiallyPaid {
    pub request_id: u64,
    pub customer: Address,
    pub amount: i128,
    pub paid_amount: i128,
}

// Issue #900: a partial contribution was returned when a request was cancelled
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestPartialRefunded {
    pub request_id: u64,
    pub payer: Address,
    pub amount: i128,
}

// Issue #974: an open payment request is about to expire (emitted at most once per request)
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequestExpiringSoon {
    pub request_id: u64,
    pub merchant: Address,
    pub customer: Option<Address>,
    pub expires_at: u64,
}

// Issue #669: merchant registry
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantRegistered {
    pub merchant: Address,
    pub name: String,
    pub metadata_hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantProfileUpdated {
    pub merchant: Address,
    pub name: String,
    pub metadata_hash: BytesN<32>,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantDeactivated {
    pub merchant: Address,
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantReactivated {
    pub merchant: Address,
    pub admin: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RequireRegisteredMerchantsSet {
    pub required: bool,
    pub admin: Address,
}

// Issue #963: admin payout hold for merchants under review
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantPayoutsHeld {
    pub merchant: Address,
    pub admin: Address,
    pub reason_code: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantPayoutsReleased {
    pub merchant: Address,
    pub admin: Address,
}

// Issue #956: payout split across multiple addresses
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayoutSplitSet {
    pub merchant: Address,
    pub token: Address,
    pub recipient_count: u32,
}

// Issue #954: scheduled payout skipped because the accumulated balance is below the threshold
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayoutDeferred {
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub min_payout_amount: i128,
}

// Reusable payment link events
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentLinkCreated {
    pub link_id: u64,
    pub merchant: Address,
    pub amount: i128,
    pub usage_cap: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentLinkUsed {
    pub link_id: u64,
    pub payment_id: u64,
    pub customer: Address,
    pub usage_count: u32,
    /// Running total collected through the link (#904).
    pub total_collected: i128,
    /// Running count of distinct payers (#904).
    pub unique_payers: u32,
}

/// Emitted by `create_multi_token_payment_link` (#966) in place of `PaymentLinkCreated`.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MultiTokenPaymentLinkCreated {
    pub link_id: u64,
    pub merchant: Address,
    pub token_count: u32,
    pub usage_cap: u32,
}

/// Emitted by `use_payment_link` on a multi-token link (#966) in place of `PaymentLinkUsed`.
/// `total_collected` and `unique_payers` are scoped to `token`; `usage_count` is link-wide.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentLinkTokenUsed {
    pub link_id: u64,
    pub token: Address,
    pub payment_id: u64,
    pub customer: Address,
    pub usage_count: u32,
    pub total_collected: i128,
    pub unique_payers: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentLinkDeactivated {
    pub link_id: u64,
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentLinkReactivated {
    pub link_id: u64,
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentCompleted {
    pub payment_id: u64,
    pub merchant: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRefunded {
    pub payment_id: u64,
    pub customer: Address,
    /// Address the refund was returned to (#771). Equals `customer` unless the
    /// payment was created through `create_payment_for`.
    pub payer: Address,
    pub amount: i128,
}

/// Emitted when the registered refund contract records a processed refund (#809).
#[contractevent]
#[derive(Clone, Debug, PartialEq)]
pub struct PaymentRefundSynced {
    pub payment_id: u64,
    pub refund_id: u64,
    pub amount: i128,
    pub refunded_amount: i128,
    pub status: PaymentStatus,
}

/// Emitted when the admin registers the refund contract (#809).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RefundContractSet {
    pub refund_contract: Address,
    pub set_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentCancelled {
    pub payment_id: u64,
    pub cancelled_by: Address,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentExpired {
    pub payment_id: u64,
    pub customer: Address,
    /// Address the expired payment was returned to (#771).
    pub payer: Address,
    pub refunded_amount: i128,
    pub expired_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallmentPaid {
    pub payment_id: u64,
    pub installment_number: u32,
    pub amount: i128,
    pub remaining: i128,
    pub payer: Address,
    pub paid_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentFullyPaid {
    pub payment_id: u64,
    pub total_installments: u32,
    pub completed_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowedPaymentCreated {
    pub payment_id: u64,
    pub escrow_id: u64,
    pub escrow_contract: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowedPaymentCompleted {
    pub payment_id: u64,
    pub escrow_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowedPaymentCancelled {
    pub payment_id: u64,
    pub escrow_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowedPaymentDisputed {
    pub payment_id: u64,
    pub raised_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentDisputeResolved {
    pub payment_id: u64,
    pub favor_customer: bool,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionCreated {
    pub subscription_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub interval: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringPaymentExecuted {
    pub subscription_id: u64,
    pub payment_count: u64,
    pub amount: i128,
    pub next_payment_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecurringPaymentFailed {
    pub subscription_id: u64,
    pub retry_count: u64,
}

// Issue #772: result for batch recurring payment execution
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct BatchRecurringPaymentResult {
    pub subscription_id: u64,
    pub success: bool,
    pub error_code: u32, // 0 = success, non-zero maps to Error enum
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionCancelled {
    pub subscription_id: u64,
    pub cancelled_by: Address,
}

/// Emitted when a subscription is cancelled with a churn reason (#770).
#[contractevent(topics = ["sub_cancelled_with_reason"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionCancelledWithReason {
    pub subscription_id: u64,
    pub cancelled_by: Address,
    pub reason: CancellationReason,
}

// Issue #968: optional trial and minimum term arguments for `create_subscription_v2`.
#[derive(Clone)]
#[contracttype]
pub struct SubscriptionOptions {
    pub trial_period_seconds: u64, // free trial duration in seconds (0 = no trial)
    pub min_cycles: u64, // successful charges required before cancelling is free (0 = none)
    pub early_cancel_fee: i128, // fee paid by the customer to the merchant if cancelled earlier
}

// Issue #968: minimum term commitment stored per subscription. Kept under its own
// storage key so existing `Subscription` records keep their layout.
#[derive(Clone)]
#[contracttype]
pub struct SubscriptionCommitment {
    pub min_cycles: u64, // successful charges required before cancelling is free
    pub early_cancel_fee: i128, // paid by the customer to the merchant if cancelled earlier
}

/// Emitted when a customer cancels inside the minimum term and pays the fee (#968).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EarlyCancellationFeeCharged {
    pub subscription_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub fee_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionTransferred {
    pub subscription_id: u64,
    pub from_customer: Address,
    pub to_customer: Address,
    pub transferred_by: Address,
    pub transferred_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskFeeApplied {
    pub payment_id: u64,
    pub base_fee_bps: u32,
    pub risk_surcharge_bps: u32,
    pub total_fee_bps: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentChannel {
    pub channel_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub deposited: i128,
    pub settled: i128,
    pub settled_nonce: u64,
    pub open: bool,
    pub expires_at: u64,
    pub customer_pk: BytesN<32>,
    pub challenge_window_seconds: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct MeteredSubscription {
    pub subscription_id: u64,
    pub merchant: Address,
    pub customer: Address,
    pub token: Address,
    pub price_per_unit: i128,
    pub unit_name: String,
    pub accumulated_units: u64,
    pub billing_cap: Option<i128>,
    pub last_reset_at: u64,
    pub max_units_per_period: Option<u64>,
}

/// One graduated pricing tier for a metered subscription.
///
/// Units are priced cumulatively: the first tier covers units `1..=up_to_units`,
/// the next tier covers the units after that, and so on. `up_to_units` is `None`
/// only on the final tier, which is unbounded.
#[derive(Clone)]
#[contracttype]
pub struct MeteredPriceTier {
    pub up_to_units: Option<u64>,
    pub price_per_unit: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct SplitRecipient {
    pub address: Address,
    pub share_bps: u32,
    /// Issue #955: fixed amount paid before bps shares. When `Some`, `share_bps` must be 0.
    pub fixed_amount: Option<i128>,
}

#[derive(Clone)]
#[contracttype]
pub struct PaymentSplitConfig {
    pub payment_id: u64,
    pub recipients: Vec<SplitRecipient>,
    pub executed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub struct PaymentForwardConfig {
    pub merchant: Address,
    pub forward_to: Address,
    pub forward_bps: u32,
    pub active: bool,
}

/// A merchant's referral programme (#961).
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub struct ReferralProgram {
    pub commission_bps: u32,
    pub duration_seconds: u64,
}

/// The referrer who first brought a customer to a merchant (#961).
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub struct CustomerReferral {
    pub referrer: Address,
    pub started_at: u64,
}

/// Referrer and commission rate locked in for a payment made within the
/// programme window (#961).
#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub struct PaymentReferral {
    pub referrer: Address,
    pub commission_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelOpened {
    pub channel_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelToppedUp {
    pub channel_id: u64,
    pub amount: i128,
    pub new_deposited: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelSettled {
    pub channel_id: u64,
    pub merchant_amount: i128,
    pub customer_refund: i128,
}

/// Emitted when a channel is closed cooperatively by both parties (#766).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelClosedCooperatively {
    pub channel_id: u64,
    pub merchant_amount: i128,
    pub customer_refund: i128,
    pub nonce: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChannelExpiredClosed {
    pub channel_id: u64,
    pub refunded_to: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UsageReported {
    pub subscription_id: u64,
    pub units: u64,
    pub accumulated: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeteredBillingExecuted {
    pub subscription_id: u64,
    pub amount: i128,
    pub units_billed: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BillingCapReached {
    pub subscription_id: u64,
    pub cap: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeteredPriceTiersSet {
    pub subscription_id: u64,
    pub tier_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionPaused {
    pub subscription_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionResumed {
    pub subscription_id: u64,
    pub next_payment_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionCycleSkipped {
    pub subscription_id: u64,
    pub customer: Address,
    pub skipped_payment_at: u64,
    pub next_payment_at: u64,
    pub skips_used: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SkipCapSet {
    pub merchant: Address,
    pub max_skips_per_year: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentTipAdded {
    pub payment_id: u64,
    pub tip_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentTipSettled {
    pub payment_id: u64,
    pub merchant: Address,
    pub tip_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentTipReturned {
    pub payment_id: u64,
    pub customer: Address,
    pub tip_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionResumedProrated {
    pub subscription_id: u64,
    pub pause_duration: u64,
    pub new_next_billing_date: u64,
    pub prorated_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrialStarted {
    pub subscription_id: u64,
    pub trial_ends_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrialConverted {
    pub subscription_id: u64,
    pub converted_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrialCancelled {
    pub subscription_id: u64,
    pub cancelled_at: u64,
}

// issue #663: subscription plan upgrade / downgrade
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionPlanChanged {
    pub subscription_id: u64,
    pub old_amount: i128,
    pub new_amount: i128,
    pub old_interval: u64,
    pub new_interval: u64,
    pub proration_amount: i128, // positive = charged, negative = credited (not transferred here)
    pub next_payment_at: u64,
}

// issue #664: cancel at end of period
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionCancelScheduled {
    pub subscription_id: u64,
    pub cancels_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionCancelUndone {
    pub subscription_id: u64,
}

// Issue #902: merchant set seat bounds on a subscription
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionSeatBoundsSet {
    pub subscription_id: u64,
    pub merchant: Address,
    pub min_seats: Option<u32>,
    pub max_seats: Option<u32>,
}

// Issue #952: merchant set graduated seat price tiers on a subscription
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionSeatTiersSet {
    pub subscription_id: u64,
    pub merchant: Address,
    pub tiers: Vec<(u32, i128)>,
}

// Issue #951: merchant created a subscription plan
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanCreated {
    pub plan_id: u64,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub interval: u64,
    pub trial_seconds: u64,
}

// Issue #951: merchant deactivated a subscription plan
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlanDeactivated {
    pub plan_id: u64,
    pub merchant: Address,
}

// issue #753: seat count changed mid-cycle
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionQuantityChanged {
    pub subscription_id: u64,
    pub old_quantity: u32,
    pub new_quantity: u32,
    pub unit_amount: i128,
    pub new_amount: i128,
    pub proration_amount: i128, // positive = charged now, negative = credited to the next charges
}

// Issue #973: seat change scheduled for the next successful renewal
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuantityChangeScheduled {
    pub subscription_id: u64,
    pub current_quantity: u32,
    pub new_quantity: u32,
    pub effective_at: u64,
}

// Issue #973: scheduled seat change applied by a successful renewal
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuantityChangeApplied {
    pub subscription_id: u64,
    pub old_quantity: u32,
    pub new_quantity: u32,
    pub new_amount: i128,
}

// issue #665: merchant-proposed price change requiring customer consent
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionPriceProposed {
    pub subscription_id: u64,
    pub new_amount: i128,
    pub effective_from: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionPriceAccepted {
    pub subscription_id: u64,
    pub new_amount: i128,
    pub effective_from: u64,
}

// issue #906: merchant set or cleared a price lock for existing subscribers
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionPriceLockSet {
    pub merchant: Address,
    pub created_before: u64,
    pub lock_until: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AddressFlagged {
    pub address: Address,
    pub reason: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AddressUnflagged {
    pub address: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RateLimitBreached {
    pub address: Address,
    pub payment_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionEnteredDunning {
    pub subscription_id: u64,
    pub attempt: u32,
    pub next_retry_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DunningRetryScheduled {
    pub subscription_id: u64,
    pub retry_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionSuspended {
    pub subscription_id: u64,
    pub reason: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DunningResolved {
    pub subscription_id: u64,
    pub resolved_at: u64,
}

// Issue #967: a renewal above the customer's ceiling was held for approval.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenewalAwaitingApproval {
    pub subscription_id: u64,
    pub amount: i128,
    pub max_amount: i128,
    pub approval_deadline: u64,
}

// Issue #673: installment schedule events
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallmentScheduleSet {
    pub payment_id: u64,
    pub installment_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallmentOverdue {
    pub payment_id: u64,
    pub installment_index: u32,
    pub due_at: u64,
    pub amount: i128,
    pub late_fee: i128,
    pub checked_at: u64,
}

// Issue #674: payment lifecycle hook events
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentHookRegistered {
    pub hook_id: u64,
    pub subscriber: Address,
    pub event_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentHookDeregistered {
    pub hook_id: u64,
    pub subscriber: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentHookInvocationFailed {
    pub hook_id: u64,
    pub subscriber: Address,
    pub event_type: PaymentEventType,
    pub payment_id: u64,
}

// Issue #672: default expiry set event
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantDefaultExpirySet {
    pub merchant: Address,
    pub seconds: u64,
}

// Issue #962: merchant fee category assignment event
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantCategorySet {
    pub merchant: Address,
    pub category: u32,
}

// Issue #674: payment lifecycle event types for hooks
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum PaymentEventType {
    Created,
    Completed,
    Refunded,
    Cancelled,
}

// Issue #674: notification hook stored per subscriber
#[derive(Clone)]
#[contracttype]
pub struct PaymentNotificationHook {
    pub hook_id: u64,
    pub subscriber: Address,
    pub events: Vec<PaymentEventType>,
    pub active: bool,
}

// Issue #673: a single due-date installment entry
#[derive(Clone)]
#[contracttype]
pub struct InstallmentEntry {
    pub due_at: u64,
    pub amount: i128,
    pub paid: bool,
}

// Issue #673: the full schedule attached to a payment
#[derive(Clone)]
#[contracttype]
pub struct InstallmentScheduleData {
    pub payment_id: u64,
    pub entries: Vec<InstallmentEntry>,
    // flat late fee in token units (0 = no late fee)
    pub late_fee_flat: i128,
    // late fee in basis points applied to the installment amount (0 = none)
    pub late_fee_bps: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct RateLimitConfig {
    pub max_payments_per_window: u32,
    pub window_duration: u64,
    pub max_payment_amount: i128,
    pub max_daily_volume: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct AddressRateLimit {
    pub address: Address,
    pub payment_count: u32,
    pub window_start: u64,
    pub daily_volume: i128,
    pub last_payment_at: u64,
    pub flagged: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantRateLimit {
    pub merchant: Address,
    pub max_transactions_per_hour: u32,
    pub max_amount_per_hour: i128,
    pub current_transactions: u32,
    pub current_amount: i128,
    pub window_start: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum MerchantVerificationLevel {
    Unverified,
    Basic,
    Standard,
    Premium,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub struct VerificationTierLimits {
    pub level: MerchantVerificationLevel,
    pub tx_per_period: u32,
    pub volume_limit: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct DunningConfig {
    pub initial_backoff_seconds: u64,
    pub max_retries: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct DunningState {
    pub subscription_id: u64,
    pub retry_count: u32,
    pub next_retry_at: u64,
    pub backoff_seconds: u64,
    pub max_retries: u32,
    pub last_failed_at: u64,
}

// Issue #967: a renewal held because it exceeds the customer's ceiling.
#[derive(Clone)]
#[contracttype]
pub struct PendingRenewal {
    /// Unapproved renewals enter dunning once this timestamp has passed.
    pub grace_ends_at: u64,
    pub approved: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct PartialPaymentRecord {
    pub payment_id: u64,
    pub installment_number: u32,
    pub amount_paid: i128,
    pub total_amount: i128,
    pub remaining: i128,
    pub paid_at: u64,
    pub payer: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct Payment {
    pub id: u64,
    pub customer: Address,
    /// Address that actually funds the payment (#771).
    ///
    /// Equal to `customer` for payments created with `create_payment`. When a
    /// third party pays on behalf of a customer (`create_payment_for`) the
    /// `customer` stays the *beneficiary* — the address the payment is
    /// attributed to in analytics — while `payer` is the address whose funds
    /// are used and to which refunds and expiry returns are sent.
    pub payer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub currency: Currency,
    pub status: PaymentStatus,
    pub created_at: u64,
    pub expires_at: u64,
    pub metadata: String,
    pub notes: String,
    pub refunded_amount: i128,
}

/// Lifecycle of a merchant-initiated payment request (#662).
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum PaymentRequestStatus {
    Open,
    Paid,
    Cancelled,
}

/// A payable request (invoice link) issued by a merchant (#662).
///
/// Paying it creates a normal `Payment` on these terms, so `customer` may be
/// left `None` to let any customer pay, or pinned to a single address.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct PaymentRequest {
    pub id: u64,
    pub merchant: Address,
    pub customer: Option<Address>,
    pub amount: i128,
    pub token: Address,
    pub currency: Currency,
    /// Ledger timestamp after which the request can no longer be paid (0 = never).
    pub expires_at: u64,
    pub metadata: String,
    pub status: PaymentRequestStatus,
    pub created_at: u64,
    /// Id of the payment created when the request was paid.
    pub payment_id: Option<u64>,
}

/// One entry of `create_payment_requests_batch` (#970), with the same meaning as
/// the matching arguments of `create_payment_request`.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct PaymentRequestInput {
    pub amount: i128,
    pub token: Address,
    pub currency: Currency,
    pub expires_at: u64,
    pub metadata: String,
    pub customer: Option<Address>,
}

/// Status of a reusable payment link.
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub enum PaymentLinkStatus {
    Active,
    Inactive,
    Expired,
}

/// A reusable payment link with a usage cap.
/// Allows merchants to create a link that can be used multiple times
/// up to a specified limit before it expires or is deactivated.
///
/// For a multi-token link (#966) `token` and `amount` hold the first accepted
/// pair; the full list is returned by `get_payment_link_tokens`.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct PaymentLink {
    pub id: u64,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub currency: Currency,
    /// Maximum number of times this link can be used (0 = unlimited).
    pub usage_cap: u32,
    /// Current number of times this link has been used.
    pub usage_count: u32,
    /// Ledger timestamp after which the link can no longer be used (0 = never).
    pub expires_at: u64,
    pub metadata: String,
    pub description: String,
    pub status: PaymentLinkStatus,
    pub created_at: u64,
    pub last_used_at: Option<u64>,
}

/// Revenue stats for a payment link (#904), updated in the same call as
/// `use_payment_link`.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct PaymentLinkStats {
    pub link_id: u64,
    /// Number of payments created through the link.
    pub usage_count: u32,
    /// Sum of payment amounts created through the link, in token base units.
    pub total_collected: i128,
    /// Number of distinct customers that have paid through the link.
    pub unique_payers: u32,
    pub last_used_at: Option<u64>,
}

/// Maximum length, in bytes, of a registered merchant's display name (#669).
pub const MAX_MERCHANT_NAME_LEN: u32 = 64;

/// On-chain profile of an onboarded merchant (#669).
///
/// `metadata_hash` commits to an off-chain profile document (logo, website,
/// contact details). `active` is cleared by `deactivate_merchant`; when
/// `require_registered_merchants` is on, only active merchants can be paid.
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct MerchantProfile {
    pub merchant: Address,
    pub name: String,
    pub metadata_hash: BytesN<32>,
    pub active: bool,
    pub registered_at: u64,
    pub updated_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowedPayment {
    pub payment_id: u64,
    pub escrow_id: u64,
    pub escrow_contract: Address,
    pub auto_release_on_complete: bool,
    pub confirmation_timeout_seconds: Option<u64>,
    pub created_at: u64,
}

/// Optional settings for `create_escrowed_payment_v2` (#905).
#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct EscrowedPaymentOptions {
    /// Timestamp after which escrow funds can be released.
    pub release_timestamp: u64,
    /// Minimum seconds funds must remain in escrow.
    pub min_hold_period: u64,
    pub metadata: String,
    /// Release the escrow automatically when the payment completes.
    pub auto_release_on_complete: bool,
    /// Seconds after creation before `auto_complete_escrowed_payment` may run.
    pub confirmation_timeout_seconds: Option<u64>,
}

#[derive(Clone)]
#[contracttype]
pub struct EscrowedPaymentDispute {
    pub payment_id: u64,
    pub raised_by: Address,
    pub reason: String,
    pub raised_at: u64,
    pub resolved: bool,
    pub resolved_at: Option<u64>,
    pub favor_customer: Option<bool>,
}

#[derive(Clone)]
#[contracttype]
pub struct ConditionalPayment {
    pub payment_id: u64,
    pub condition: ConditionType,
    pub condition_met: bool,
    pub evaluated_at: Option<u64>,
}

#[derive(Clone)]
#[contracttype]
pub struct AutoEscrowRule {
    pub merchant: Address,
    pub escrow_bps: u32,
    pub min_amount: i128,
    pub token: Address,
    pub active: bool,
    pub escrow_contract: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct ScheduledPayment {
    pub payment_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub scheduled_at: u64,
    pub executed: bool,
    pub cancelled: bool,
    /// The series this payment belongs to (#969), or `None` for a standalone payment.
    pub series_id: Option<u64>,
}

// Issue #969: a fixed run of scheduled payments created in one call. Its payments
// use consecutive IDs starting at `first_payment_id`.
#[derive(Clone)]
#[contracttype]
pub struct PaymentSeries {
    pub series_id: u64,
    pub customer: Address,
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub first_at: u64,
    pub interval: u64,
    pub count: u32,
    pub first_payment_id: u64,
    pub cancelled: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct OracleRateConfig {
    pub oracle_address: Address,
    pub currency: Currency,
    pub price_feed_id: BytesN<32>,
    pub max_staleness_seconds: u64,
    pub enabled: bool,
}

// Dynamic fee calculation structures (#124)
#[derive(Clone)]
#[contracttype]
pub struct RiskFeeConfig {
    pub base_fee_bps: u32,
    pub large_amount_threshold: i128,
    pub large_amount_surcharge_bps: u32,
    pub new_customer_surcharge_bps: u32,
    pub high_risk_currency_surcharge: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct AnalyticsBucket {
    pub bucket_start: u64,
    pub bucket_end: u64,
    pub total_payments: u64,
    pub total_volume: i128,
    pub total_refunds: i128,
    pub failed_count: u64,
}

/// Per-merchant, per-day settlement summary (#765).
///
/// Buckets are keyed by `(merchant, day_index)` where `day_index` is the
/// number of whole UTC days since the Unix epoch, so a bucket rolls over
/// exactly at a UTC day boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct MerchantDailySettlement {
    pub merchant: Address,
    /// Ordinal of the UTC day (days since the Unix epoch).
    pub day_index: u64,
    /// Ledger timestamp of the first second of the day.
    pub day_start: u64,
    /// Ledger timestamp of the first second of the next day.
    pub day_end: u64,
    /// Number of payments created for the merchant on that day.
    pub payment_count: u64,
    /// Total value of the payments created on that day.
    pub gross_volume: i128,
    /// Platform fees collected on that day.
    pub total_fees: i128,
    /// Value refunded on that day (refunds count against the day they are processed).
    pub refund_volume: i128,
    /// `gross_volume - total_fees - refund_volume`.
    pub net_volume: i128,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct LoyaltyConfig {
    pub points_per_unit: u32,
    pub redemption_rate: u32,
    pub expiry_seconds: u64,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq)]
#[contracttype]
pub struct CustomerLoyaltyBalance {
    pub customer: Address,
    pub points: u64,
    pub last_updated: u64,
    pub expires_at: u64,
}

/// Emitted when a customer's loyalty tier changes (Issue #971).
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoyaltyTierChanged {
    pub customer: Address,
    /// Previous tier index into the configured tiers, or `None` if below the first threshold.
    pub old_tier: Option<u32>,
    /// New tier index into the configured tiers, or `None` if below the first threshold.
    pub new_tier: Option<u32>,
    pub lifetime_volume: i128,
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
    /// Replace the contract WASM; `data` carries the 32-byte WASM hash (#641).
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
pub struct LargePaymentProposal {
    pub payment_id: u64,
    pub approvals: Vec<Address>,
    pub required: u32,
    pub proposed_at: u64,
    pub expires_at: u64,
    pub executed: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchPaymentEntry {
    pub customer: Address,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub currency: Currency,
    pub expiration_duration: u64,
    pub metadata: String,
}

#[derive(Clone)]
#[contracttype]
pub struct BatchResult {
    pub payment_id: u64,
    pub success: bool,
    pub error_code: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[contracttype]
pub enum FeeTier {
    Standard,
    Premium,    // >= configured premium volume
    Enterprise, // >= configured enterprise volume
}

#[derive(Clone)]
#[contracttype]
pub struct FeeConfig {
    pub fee_bps: u32,
    pub min_fee: i128,
    pub max_fee: i128,
    pub treasury: Address,
    pub fee_token: Address,
    pub active: bool,
}

/// A time-bound platform fee rate (#958). Applies while
/// `starts_at <= now < ends_at`.
#[derive(Clone)]
#[contracttype]
pub struct FeePromotion {
    pub fee_bps: u32,
    pub starts_at: u64,
    pub ends_at: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantFeeRecord {
    pub merchant: Address,
    pub total_fees_paid: i128,
    pub total_volume: i128,
    pub fee_tier: FeeTier,
    /// Volume baseline set on manual tier downgrade; automatic upgrades only
    /// consider volume earned after this point.
    pub tier_volume_baseline: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct FeeWaiver {
    pub merchant: Address,
    pub waiver_bps: u32, // reduction in basis points
    pub valid_until: u64,
    pub reason: String,
    pub granted_by: Address,
}

/// Negotiated fee rate that replaces a merchant's tier-derived rate until `expires_at`.
#[derive(Clone)]
#[contracttype]
pub struct MerchantFeeOverride {
    pub merchant: Address,
    pub fee_bps: u32,
    pub expires_at: u64,
    pub set_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct FeeRebateConfig {
    pub threshold_volume: i128,
    pub rebate_bps: u32,
    pub rebate_period_seconds: u64,
    pub active: bool,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantRebateAccrual {
    pub merchant: Address,
    pub accrued_rebate: i128,
    pub period_start: u64,
    pub period_volume: i128,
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

/// Event emitted when the contract's WASM is replaced in place (#641).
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
pub struct FeeCollected {
    pub payment_id: u64,
    pub fee_amount: i128,
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeesWithdrawn {
    pub amount: i128,
    pub treasury: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantTierUpgraded {
    pub merchant: Address,
    pub old_tier: FeeTier,
    pub new_tier: FeeTier,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeWaiverGranted {
    pub merchant: Address,
    pub waiver_bps: u32,
    pub valid_until: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeWaiverRevoked {
    pub merchant: Address,
    pub revoked_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeWaiverExpired {
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MerchantFeeOverrideSet {
    pub merchant: Address,
    pub fee_bps: u32,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenFeeBpsSet {
    pub token: Address,
    pub fee_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenFeeBpsRemoved {
    pub token: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConditionEvaluated {
    pub payment_id: u64,
    pub met: bool,
    pub evaluated_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConditionalPaymentCreated {
    pub payment_id: u64,
    pub condition_type: String,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeeConfigUpdated {
    pub fee_bps: u32,
    pub treasury: Address,
}

// Issue #958: time-bound platform fee promotions
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeePromotionScheduled {
    pub fee_bps: u32,
    pub starts_at: u64,
    pub ends_at: u64,
    pub scheduled_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeePromotionCancelled {
    pub cancelled_by: Address,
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

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AutoEscrowTriggered {
    pub payment_id: u64,
    pub merchant: Address,
    pub escrow_id: u64,
    pub amount: i128,
    pub escrow_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LargePaymentProposed {
    pub payment_id: u64,
    pub proposer: Address,
    pub required_approvals: u32,
    pub expires_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LargePaymentApproved {
    pub payment_id: u64,
    pub approver: Address,
    pub approval_count: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LargePaymentExecuted {
    pub payment_id: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LargePaymentThresholdUpdated {
    pub threshold: i128,
    pub updated_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentMetadataSet {
    pub payment_id: u64,
    pub content_ref: String,
    pub encrypted: bool,
    pub set_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentMetadataUpdated {
    pub payment_id: u64,
    pub content_ref: String,
    pub updated_by: Address,
    pub version: u32,
}

#[derive(Clone)]
#[contracttype]
pub struct PaymentMetadata {
    pub payment_id: u64,
    pub content_ref: String,      // IPFS CID or similar
    pub content_hash: BytesN<32>, // SHA-256 of plaintext for verification
    pub encrypted: bool,
    pub updated_at: u64,
    pub version: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentMemoSet {
    pub payment_id: u64,
    pub memo_ref: String,
    pub set_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentMemoUpdated {
    pub payment_id: u64,
    pub memo_ref: String,
    pub updated_by: Address,
    pub version: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentMemoVerified {
    pub payment_id: u64,
    pub memo_hash: BytesN<32>,
    pub verified_at: u64,
    pub verified_by: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentForwardConfigSet {
    pub merchant: Address,
    pub forward_to: Address,
    pub forward_bps: u32,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentForwardConfigRemoved {
    pub merchant: Address,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentForwarded {
    pub payment_id: u64,
    pub merchant: Address,
    pub forward_to: Address,
    pub forward_amount: i128,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReferralCommissionPaid {
    pub payment_id: u64,
    pub merchant: Address,
    pub referrer: Address,
    pub commission_amount: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct PaymentMemo {
    pub payment_id: u64,
    pub memo_ref: String,      // Reference to memo content (IPFS CID, URL, etc.)
    pub memo_hash: BytesN<32>, // SHA-256 hash of memo plaintext (immutable)
    pub reference_hash: BytesN<32>, // Hash linking memo to payment (for integrity)
    pub created_at: u64,
    pub updated_at: u64,
    pub version: u32,
    pub created_by: Address,
}

#[derive(Clone)]
#[contracttype]
pub struct PaymentAnalytics {
    pub total_payments_created: u64,
    pub total_payments_completed: u64,
    pub total_payments_cancelled: u64,
    pub total_payments_refunded: u64,
    pub total_volume: i128,
    pub total_refunded_volume: i128,
    pub unique_customers: u64,
    pub unique_merchants: u64,
}

#[derive(Clone)]
#[contracttype]
pub struct MerchantAnalytics {
    pub total_payments: u64,
    pub total_volume: i128,
    pub total_completed: u64,
    pub total_cancelled: u64,
    pub total_refunded: u64,
    pub total_refunded_volume: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct CustomerAnalytics {
    pub total_payments: u64,
    pub total_volume: i128,
    pub total_refunds: i128,
    pub avg_transaction_size: i128,
    pub peak_hour: u32,
    pub top_merchant: Option<Address>,
    pub top_merchant_volume: i128,
    pub first_payment_at: u64,
    pub last_payment_at: u64,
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

#[contracttype]
#[derive(Clone)]
pub struct FeeSweepRecord {
    pub sweep_id: u64,
    pub amount: i128,
    pub token: Address,
    pub recipient: Address,
    pub swept_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub struct CustomerSpendLimit {
    pub customer: Address,
    pub limit_amount: i128,
    pub period_seconds: u64,
    pub used: i128,
    pub period_start: u64,
}

#[contracttype]
#[derive(Clone)]
pub struct SubscriptionGroup {
    pub group_id: u64,
    pub owner: Address,
    pub subscription_ids: Vec<u64>,
    pub discount_bps: u32,
    pub active: bool,
}

#[contracttype]
#[derive(Clone)]
pub struct FinalityConfig {
    pub delay_seconds: u64,
    pub min_amount_threshold: i128,
    pub active: bool,
}

#[contracttype]
#[derive(Clone)]
pub struct PendingSettlement {
    pub payment_id: u64,
    pub merchant: Address,
    pub amount: i128,
    pub token: Address,
    pub release_at: u64,
}

/// Rolling reserve withheld from a merchant's settlements (#901).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingReserveConfig {
    /// Share of each settlement withheld, in basis points (1..=10_000).
    pub bps: u32,
    /// Seconds each withheld slice is held before it can be released.
    pub hold_seconds: u64,
}

/// One withheld portion of a settlement, released after `release_at` (#901).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingReserveSlice {
    pub token: Address,
    pub amount: i128,
    pub held_at: u64,
    pub release_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingReserveSet {
    pub merchant: Address,
    pub bps: u32,
    pub hold_seconds: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingReserveWithheld {
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
    pub release_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RollingReserveReleased {
    pub merchant: Address,
    pub token: Address,
    pub amount: i128,
}

// Issue #678: channel settlement awaiting the end of its challenge window.
#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct PendingChannelSettlement {
    pub channel_id: u64,
    pub merchant_amount: i128,
    pub nonce: u64,
    pub window_ends_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementInitiated {
    pub channel_id: u64,
    pub merchant_amount: i128,
    pub nonce: u64,
    pub window_ends_at: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementChallenged {
    pub channel_id: u64,
    pub new_nonce: u64,
    pub new_merchant_amount: i128,
}

// Issue #679: emitted once per billing cycle ahead of a renewal.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionRenewalUpcoming {
    pub subscription_id: u64,
    pub next_payment_at: u64,
    pub cycle: u64,
}

// Issue #680: subscription token change applied.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionTokenChanged {
    pub subscription_id: u64,
    pub new_token: Address,
}

// Issue #681: unused portion refunded on cancellation.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubscriptionProratedRefund {
    pub subscription_id: u64,
    pub refund_amount: i128,
}

// Issue #118: Payment routing optimization
#[derive(Clone)]
#[contracttype]
pub struct RouteOption {
    pub input_token: Address,
    pub output_token: Address,
    pub input_amount: i128,
    pub output_amount: i128,
    pub fee_bps: u32,
    pub effective_cost: i128,
}

// Issue #210: Payment tagging system
#[derive(Clone)]
#[contracttype]
pub struct PaymentTagSet {
    pub payment_id: u64,
    pub tags: Vec<BytesN<32>>,
}

// Issue #205: Invoice-based payment with line items
#[derive(Clone)]
#[contracttype]
pub struct LineItem {
    pub description_hash: BytesN<32>,
    pub quantity: u32,
    pub unit_price: i128,
    pub amount: i128,
}

#[derive(Clone)]
#[contracttype]
pub struct PaymentInvoice {
    pub invoice_id: u64,
    pub payment_id: u64,
    pub items: Vec<LineItem>,
    pub subtotal: i128,
    pub tax: i128,
    pub total: i128,
    pub issued_at: u64,
}

#[contract]
pub struct PaymentContract;

// Constants for size limits
const MAX_METADATA_SIZE: u32 = 512;
const MAX_NOTES_SIZE: u32 = 1024;
/// Maximum length, in bytes, of the memo attached to a mandate charge (#756).
pub const MAX_MANDATE_MEMO_SIZE: u32 = 256;
const DEFAULT_MAX_RETRIES: u64 = 3;
const SECONDS_PER_DAY: u64 = 86400;
const MAX_TRIAL_DURATION: u64 = 90 * SECONDS_PER_DAY; // 90 days max trial
/// Maximum number of payments in one scheduled payment series (#969).
pub const MAX_SERIES_COUNT: u32 = 24;

// Fee tier volume thresholds (raw token units)
const PREMIUM_VOLUME_THRESHOLD: i128 = 10_000;
const ENTERPRISE_VOLUME_THRESHOLD: i128 = 100_000;
// Schema version assumed for deployments that predate schema tracking.
const INITIAL_SCHEMA_VERSION: u32 = 1;
// v2 (Issue #648): per-record and per-user keys moved from instance to
// persistent storage (see `DataKey::is_instance`).
const CURRENT_SCHEMA_VERSION: u32 = 2;

#[contractimpl]
impl PaymentContract {
    /// Initializes the payment contract with a single admin and default multisig config.
    ///
    /// # Arguments
    /// * `admin` - The initial admin address
    ///
    /// # Panics
    /// Panics if the contract has already been initialized.
    pub fn initialize(env: Env, admin: Address) {
        if env.store().has(&DataKey::Config(ConfigKey::MultiSigConfig)) {
            panic!("already initialized");
        }
        let config = MultiSigConfig {
            admins: Vec::from_array(&env, [admin.clone()]),
            required_signatures: 1,
            total_admins: 1,
            proposal_ttl: 604800,
        };
        env.store()
            .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);
        // Keep Admin key for backward compat
        env.store().set(&DataKey::Config(ConfigKey::Admin), &admin);
        env.store().set(
            &DataKey::Config(ConfigKey::SchemaVersion),
            &CURRENT_SCHEMA_VERSION,
        );
        (AdminAdded { admin }).publish(&env);
    }

    /// Returns the current schema version of the contract storage.
    ///
    /// # Returns
    /// The current schema version as a `u32`.
    pub fn get_schema_version(env: Env) -> u32 {
        env.store()
            .get(&DataKey::Config(ConfigKey::SchemaVersion))
            .unwrap_or(INITIAL_SCHEMA_VERSION)
    }

    /// Replace the contract's code with an already-uploaded WASM (Issue #641).
    ///
    /// Single-signature shortcut: allowed only when the multisig threshold is 1.
    /// With a higher threshold, propose `ActionType::UpgradeContract` (with the
    /// 32-byte hash as `data`) through `propose_action` / `approve_action` /
    /// `execute_action` instead. The address and stored data are kept.
    ///
    /// # Errors
    /// Returns `Unauthorized` if `admin` is not a multisig admin or the threshold
    /// requires more than one signature.
    pub fn upgrade(env: Env, admin: Address, new_wasm_hash: BytesN<32>) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;
        if !config.admins.contains(&admin) || config.required_signatures > 1 {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        Self::do_upgrade(&env, new_wasm_hash, admin);
        Ok(())
    }

    fn do_upgrade(env: &Env, new_wasm_hash: BytesN<32>, upgraded_by: Address) {
        let old_schema_version = Self::get_schema_version(env.clone());
        env.deployer()
            .update_current_contract_wasm(new_wasm_hash.clone());
        (ContractUpgraded {
            old_schema_version,
            new_wasm_hash,
            upgraded_by,
        })
        .publish(env);
    }

    /// Migrates the contract storage schema to a target version.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing the migration (must be in the multisig admin list)
    /// * `target_version` - The schema version to migrate to
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the caller is not an admin, the target version
    /// is not greater than the current version, or multisig is not initialized.
    pub fn migrate_schema(env: Env, admin: Address, target_version: u32) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let current = Self::get_schema_version(env.clone());
        if current >= target_version {
            return Err(Error::Basic(BasicError::SchemaAlreadyAtTarget));
        }

        env.store()
            .set(&DataKey::Config(ConfigKey::SchemaVersion), &target_version);
        Ok(())
    }

    /// Sets the verification level for a specific merchant.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this change (must be in the multisig admin list)
    /// * `merchant` - The merchant whose verification level is being set
    /// * `level` - The new verification level to assign
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the caller is not an admin or multisig is not initialized.
    pub fn set_merchant_verification_level(
        env: Env,
        admin: Address,
        merchant: Address,
        level: MerchantVerificationLevel,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::VerificationLevel(merchant)),
            &level,
        );

        Ok(())
    }

    /// Retrieves the verification level for a given merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    ///
    /// # Returns
    /// The merchant's verification level, defaulting to `Unverified` if not set.
    pub fn get_merchant_verification_level(
        env: Env,
        merchant: Address,
    ) -> MerchantVerificationLevel {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::VerificationLevel(
                merchant,
            )))
            .unwrap_or(MerchantVerificationLevel::Unverified)
    }

    /// Configures the transaction limits for a specific verification tier.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this change (must be in the multisig admin list)
    /// * `limits` - The tier limits to store, including the tier level and its associated limits
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the caller is not an admin or multisig is not initialized.
    pub fn set_verification_tier_limits(
        env: Env,
        admin: Address,
        limits: VerificationTierLimits,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::VerificationTierLimit(limits.level.clone())),
            &limits,
        );

        Ok(())
    }

    /// Retrieves the transaction limits configured for a given verification tier.
    ///
    /// # Arguments
    /// * `level` - The verification tier level to query
    ///
    /// # Returns
    /// `Some(VerificationTierLimits)` if configured for the tier, or `None` otherwise.
    pub fn get_tier_limits(
        env: Env,
        level: MerchantVerificationLevel,
    ) -> Option<VerificationTierLimits> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::VerificationTierLimit(
                level,
            )))
    }

    /// Returns the current multisig configuration.
    ///
    /// # Returns
    /// The `MultiSigConfig` containing admin list, required signatures, and proposal TTL.
    ///
    /// # Panics
    /// Panics if the multisig configuration has not been initialized.
    pub fn get_multisig_config(env: Env) -> MultiSigConfig {
        env.store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .expect("MultiSig not initialized")
    }

    /// Proposes a new admin action for multisig approval.
    ///
    /// # Arguments
    /// * `proposer` - The admin proposing the action (must be in the multisig admin list)
    /// * `action_type` - The type of action being proposed
    /// * `target` - The target address for the action
    /// * `data` - Arbitrary data payload for the action
    ///
    /// # Returns
    /// `Ok(proposal_id)` on success, or an error if the proposer is not an admin
    /// or multisig is not initialized.
    pub fn propose_action(
        env: Env,
        proposer: Address,
        action_type: ActionType,
        target: Address,
        data: Bytes,
    ) -> Result<String, Error> {
        proposer.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&proposer) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let counter: u64 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::LargePaymentCounter))
            .unwrap_or(0)
            + 1;
        env.store()
            .set(&DataKey::Payment(PaymentKey::LargePaymentCounter), &counter);

        let proposal_id = PaymentContract::u64_to_string(&env, counter);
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

        env.store().set(
            &DataKey::State(StateDataKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        (ActionProposed {
            proposal_id: proposal_id.clone(),
            proposer,
            action_type,
        })
        .publish(&env);

        Ok(proposal_id)
    }

    /// Approves a pending admin proposal.
    ///
    /// # Arguments
    /// * `approver` - The admin approving the proposal (must be in the multisig admin list)
    /// * `proposal_id` - The ID of the proposal to approve
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the approver is not an admin, the proposal
    /// is not found, has already been executed/rejected, is expired, or was already approved
    /// by this admin.
    pub fn approve_action(env: Env, approver: Address, proposal_id: String) -> Result<(), Error> {
        approver.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&approver) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut proposal: AdminProposal = env
            .store()
            .get(&DataKey::State(StateDataKey::AdminProposal(
                proposal_id.clone(),
            )))
            .ok_or(Error::Proposal(ProposalError::NotFound))?;

        if proposal.executed || proposal.rejected {
            return Err(Error::Proposal(ProposalError::AlreadyExecuted));
        }

        if env.ledger().timestamp() > proposal.expires_at {
            return Err(Error::Proposal(ProposalError::Expired));
        }

        if proposal.approvals.contains(&approver) {
            return Err(Error::Basic(BasicError::AlreadyApproved));
        }

        proposal.approvals.push_back(approver.clone());
        proposal.approval_count += 1;

        env.store().set(
            &DataKey::State(StateDataKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        (ActionApproved {
            proposal_id,
            approver,
            approval_count: proposal.approval_count,
        })
        .publish(&env);

        Ok(())
    }

    /// Executes a fully approved admin proposal.
    ///
    /// # Arguments
    /// * `proposal_id` - The ID of the proposal to execute
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the proposal is not found, has already been
    /// executed/rejected, is expired, or has not reached the required signature threshold.
    pub fn execute_action(env: Env, proposal_id: String) -> Result<(), Error> {
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        let mut proposal: AdminProposal = env
            .store()
            .get(&DataKey::State(StateDataKey::AdminProposal(
                proposal_id.clone(),
            )))
            .ok_or(Error::Proposal(ProposalError::NotFound))?;

        if proposal.executed || proposal.rejected {
            return Err(Error::Proposal(ProposalError::AlreadyExecuted));
        }

        if env.ledger().timestamp() > proposal.expires_at {
            return Err(Error::Proposal(ProposalError::Expired));
        }

        if proposal.approval_count < config.required_signatures {
            return Err(Error::Proposal(ProposalError::ThresholdNotMet));
        }

        proposal.executed = true;
        env.store().set(
            &DataKey::State(StateDataKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        PaymentContract::dispatch_action(&env, &proposal)?;

        (ActionExecuted { proposal_id }).publish(&env);

        Ok(())
    }

    /// Rejects a pending admin proposal, preventing its execution.
    ///
    /// # Arguments
    /// * `rejecter` - The admin rejecting the proposal (must be in the multisig admin list)
    /// * `proposal_id` - The ID of the proposal to reject
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the rejecter is not an admin, the proposal
    /// is not found, or has already been executed/rejected.
    pub fn reject_action(env: Env, rejecter: Address, proposal_id: String) -> Result<(), Error> {
        rejecter.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&rejecter) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut proposal: AdminProposal = env
            .store()
            .get(&DataKey::State(StateDataKey::AdminProposal(
                proposal_id.clone(),
            )))
            .ok_or(Error::Proposal(ProposalError::NotFound))?;

        if proposal.executed || proposal.rejected {
            return Err(Error::Proposal(ProposalError::AlreadyExecuted));
        }

        proposal.rejected = true;
        env.store().set(
            &DataKey::State(StateDataKey::AdminProposal(proposal_id.clone())),
            &proposal,
        );

        (ActionRejected {
            proposal_id,
            rejected_by: rejecter,
        })
        .publish(&env);

        Ok(())
    }

    /// Adds a new admin to the multisig configuration.
    ///
    /// # Arguments
    /// * `caller` - The existing admin adding the new admin (must be in the multisig admin list)
    /// * `new_admin` - The address of the new admin to add
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the caller is not an admin or multisig is not initialized.
    /// No-op if the address is already an admin.
    pub fn add_admin(env: Env, caller: Address, new_admin: Address) -> Result<(), Error> {
        caller.require_auth();

        let mut config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if !config.admins.contains(&new_admin) {
            config.admins.push_back(new_admin.clone());
            config.total_admins += 1;
            env.store()
                .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);
            (AdminAdded { admin: new_admin }).publish(&env);
        }

        Ok(())
    }

    /// Removes an admin from the multisig configuration.
    ///
    /// # Arguments
    /// * `caller` - The existing admin performing the removal (must be in the multisig admin list)
    /// * `admin` - The address of the admin to remove
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the caller is not an admin, the target is not
    /// an admin, removing them would leave fewer admins than required signatures, or multisig
    /// is not initialized.
    pub fn remove_admin(env: Env, caller: Address, admin: Address) -> Result<(), Error> {
        caller.require_auth();

        let mut config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if config.total_admins <= config.required_signatures {
            return Err(Error::Basic(BasicError::InsufficientAdmins));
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
        env.store()
            .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);
        (AdminRemoved { admin }).publish(&env);

        Ok(())
    }

    /// Updates the required number of admin signatures for multisig proposals.
    ///
    /// # Arguments
    /// * `caller` - The admin updating the requirement (must be in the multisig admin list)
    /// * `required` - The new number of required signatures (must be > 0 and <= total admins)
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the caller is not an admin, the required count
    /// is invalid, or multisig is not initialized.
    pub fn update_required_signatures(
        env: Env,
        caller: Address,
        required: u32,
    ) -> Result<(), Error> {
        caller.require_auth();

        let mut config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&caller) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        if required == 0 || required > config.total_admins {
            return Err(Error::Basic(BasicError::InsufficientAdmins));
        }

        config.required_signatures = required;
        env.store()
            .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);

        Ok(())
    }

    /// Creates a new payment from a customer to a merchant.
    ///
    /// # Arguments
    /// * `customer` - The customer making the payment (must authorize)
    /// * `merchant` - The merchant receiving the payment
    /// * `amount` - The payment amount in base token units
    /// * `token` - The SPL token address for the payment
    /// * `currency` - The fiat currency associated with the payment
    /// * `expiration_duration` - Seconds until the payment expires (0 for no expiration)
    /// * `metadata` - Arbitrary metadata string for the payment
    ///
    /// # Returns
    /// `Ok(payment_id)` on success, or an error if the token is not allowed, currency is
    /// invalid, metadata is too large, the customer is flagged, rate limits are exceeded,
    /// or the contract is paused.
    pub fn create_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        expiration_duration: u64,
        metadata: String,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_payment")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        customer.require_auth();
        PaymentContract::do_create_payment(
            &env,
            customer.clone(),
            customer,
            merchant,
            amount,
            token,
            currency,
            expiration_duration,
            metadata,
        )
    }

    /// Creates a payment funded by a third-party payer on behalf of a customer
    /// (#771).
    ///
    /// Parents, employers or sponsors can pay for another customer's purchase.
    /// Only the `payer` authorizes the call — the `beneficiary` (the customer
    /// the purchase is for) never has to sign for it.
    ///
    /// * The payment's `customer` is the `beneficiary`, so every customer-facing
    ///   index and analytic (payment history, volume, loyalty, spend reports)
    ///   is attributed to the beneficiary.
    /// * The payment's `payer` is the address that funds the purchase: the
    ///   merchant's proceeds and the platform fee are drawn from the payer, and
    ///   refunds, cancellations and expiry returns are sent back to the payer.
    ///
    /// # Arguments
    /// * `payer` - The address funding the payment (must authorize)
    /// * `beneficiary` - The customer the payment is made for
    /// * `merchant` - The merchant receiving the payment
    /// * `amount` - The payment amount in base token units
    /// * `token` - The SPL token address for the payment
    /// * `currency` - The fiat currency associated with the payment
    /// * `expiration_duration` - Seconds until the payment expires (0 for no expiration)
    /// * `metadata` - Arbitrary metadata string for the payment
    ///
    /// # Returns
    /// `Ok(payment_id)` on success, or an error if the token is not allowed, currency is
    /// invalid, metadata is too large, the payer or beneficiary is flagged, rate limits
    /// are exceeded, or the contract is paused.
    pub fn create_payment_for(
        env: Env,
        payer: Address,
        beneficiary: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        expiration_duration: u64,
        metadata: String,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_payment")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        payer.require_auth();
        PaymentContract::do_create_payment(
            &env,
            payer,
            beneficiary,
            merchant,
            amount,
            token,
            currency,
            expiration_duration,
            metadata,
        )
    }

    /// Issues a payment request (invoice link) that a customer can pay later (#662).
    ///
    /// # Arguments
    /// * `merchant` - The merchant issuing the request (must authorize)
    /// * `amount` - The amount to be paid in base token units (`> 0`)
    /// * `token` - The token the payment must be made in
    /// * `currency` - The fiat currency associated with the payment
    /// * `expires_at` - Ledger timestamp after which the request can no longer be
    ///   paid, or `0` for no expiry
    /// * `metadata` - Arbitrary metadata copied onto the resulting payment
    /// * `customer` - Restricts the request to a single payer, or `None` to let
    ///   any customer pay it
    ///
    /// # Returns
    /// `Ok(request_id)` on success, or an error if the amount is not positive, the
    /// token is not allowed, the currency is invalid, the metadata is too large,
    /// `expires_at` is not in the future, the contract or merchant is paused, or
    /// the merchant already has `get_max_open_requests` open requests for
    /// `customer` (`OpenRequestLimitReached`, #903).
    pub fn create_payment_request(
        env: Env,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        expires_at: u64,
        metadata: String,
        customer: Option<Address>,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_payment_request")?;
        let mut requests = Vec::new(&env);
        requests.push_back(PaymentRequestInput {
            amount,
            token,
            currency,
            expires_at,
            metadata,
            customer,
        });
        let request_ids = Self::store_payment_requests(&env, merchant, requests)?;
        Ok(request_ids.get(0).unwrap())
    }

    /// Issues several payment requests for `merchant` in one transaction (#970).
    ///
    /// The batch is atomic: every entry is validated, and the open request cap
    /// (`set_max_open_requests`) is checked per customer across the whole batch,
    /// before anything is stored. If any entry fails, no request is created.
    ///
    /// # Arguments
    /// * `merchant` - The merchant issuing the requests (must authorize)
    /// * `requests` - 1 to 50 entries, each validated exactly as `create_payment_request`
    ///   validates its arguments
    ///
    /// # Returns
    /// `Ok(request_ids)` in the same order as `requests`. Ids are assigned sequentially.
    ///
    /// # Errors
    /// - `InvalidBatchSize` if the batch is empty or has more than 50 entries
    /// - Any error `create_payment_request` returns for an entry (for example
    ///   `InvalidAmount`, `TokenNotAllowed`, `RequestExpired`)
    /// - `OpenRequestLimitReached` if the batch would take a customer past the cap
    ///
    /// # Events
    /// Emits `PaymentRequestCreated` for each request, in order.
    pub fn create_payment_requests_batch(
        env: Env,
        merchant: Address,
        requests: Vec<PaymentRequestInput>,
    ) -> Result<Vec<u64>, Error> {
        Self::require_not_paused(&env, "create_payment_request")?;
        PaymentContract::validate_batch_size(requests.len())?;
        Self::store_payment_requests(&env, merchant, requests)
    }

    /// Pays an open payment request, creating a normal payment on its terms (#662).
    ///
    /// The resulting payment is identical to one made with `create_payment` for the
    /// request's merchant, amount, token, currency and metadata, and follows the
    /// normal payment lifecycle from there. A request can be paid exactly once.
    ///
    /// # Arguments
    /// * `customer` - The paying customer (must authorize)
    /// * `request_id` - The request to pay
    ///
    /// # Returns
    /// `Ok(payment_id)` of the created payment, or an error if the request does not
    /// exist, was already paid, was cancelled, has expired, is restricted to a
    /// different customer, or any `create_payment` check fails.
    pub fn pay_payment_request(env: Env, customer: Address, request_id: u64) -> Result<u64, Error> {
        Self::require_not_paused(&env, "pay_payment_request")?;
        Self::require_not_paused(&env, "create_payment")?;
        customer.require_auth();

        let key = DataKey::Payment(PaymentKey::Request(request_id));
        let mut request: PaymentRequest = env
            .store()
            .get(&key)
            .ok_or(Error::Payment(PaymentError::RequestNotFound))?;
        match request.status {
            PaymentRequestStatus::Open => {}
            PaymentRequestStatus::Paid => {
                return Err(Error::Payment(PaymentError::RequestAlreadyPaid))
            }
            PaymentRequestStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::RequestCancelled))
            }
        }
        if request.expires_at != 0 && env.ledger().timestamp() >= request.expires_at {
            return Err(Error::Payment(PaymentError::RequestExpired));
        }
        if let Some(allowed) = &request.customer {
            if *allowed != customer {
                return Err(Error::Payment(PaymentError::RequestCustomerMismatch));
            }
        }

        // Issue #900: a partially paid request is settled by paying the remainder.
        let paid_amount = Self::get_payment_request_paid_amount(env.clone(), request_id);
        if paid_amount > 0 {
            let remaining = request.amount - paid_amount;
            Self::do_pay_payment_request_partial(&env, customer, request_id, remaining)?;
            return Self::get_payment_request(env, request_id)?
                .payment_id
                .ok_or(Error::Payment(PaymentError::RequestNotFound));
        }

        let payment_id = PaymentContract::do_create_payment(
            &env,
            customer.clone(),
            customer.clone(),
            request.merchant.clone(),
            request.amount,
            request.token.clone(),
            request.currency.clone(),
            0,
            request.metadata.clone(),
        )?;

        request.status = PaymentRequestStatus::Paid;
        request.payment_id = Some(payment_id);
        env.store().set(&key, &request);
        Self::release_open_request(&env, &request);

        (PaymentRequestPaid {
            request_id,
            payment_id,
            customer,
        })
        .publish(&env);

        Ok(payment_id)
    }

    /// Cancels an open payment request so it can no longer be paid (#662).
    ///
    /// # Arguments
    /// * `merchant` - The merchant that issued the request (must authorize)
    /// * `request_id` - The request to cancel
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the request does not exist, the caller is
    /// not its merchant, or the request was already paid or cancelled.
    pub fn cancel_payment_request(
        env: Env,
        merchant: Address,
        request_id: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let key = DataKey::Payment(PaymentKey::Request(request_id));
        let mut request: PaymentRequest = env
            .store()
            .get(&key)
            .ok_or(Error::Payment(PaymentError::RequestNotFound))?;
        if request.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        match request.status {
            PaymentRequestStatus::Open => {}
            PaymentRequestStatus::Paid => {
                return Err(Error::Payment(PaymentError::RequestAlreadyPaid))
            }
            PaymentRequestStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::RequestCancelled))
            }
        }

        request.status = PaymentRequestStatus::Cancelled;
        env.store().set(&key, &request);
        Self::release_open_request(&env, &request);

        // Issue #900: return any partial payments to the payers that made them.
        let contributions_key = DataKey::Payment(PaymentKey::RequestContributions(request_id));
        if let Some(contributions) = env.store().get::<Map<Address, i128>>(&contributions_key) {
            let token_client = token::Client::new(&env, &request.token);
            let contract_address = env.current_contract_address();
            for (payer, amount) in contributions.iter() {
                if amount > 0 {
                    token_client.transfer(&contract_address, &payer, &amount);
                    (PaymentRequestPartialRefunded {
                        request_id,
                        payer,
                        amount,
                    })
                    .publish(&env);
                }
            }
            env.store().remove(&contributions_key);
            env.store()
                .remove(&DataKey::Payment(PaymentKey::RequestPaidAmount(request_id)));
        }

        (PaymentRequestCancelled {
            request_id,
            merchant,
        })
        .publish(&env);

        Ok(())
    }

    /// Lets customers pay a payment request in several transfers (#900).
    ///
    /// Only the issuing merchant may change this, only while the request is
    /// `Open`, and partial payments cannot be disabled once any have been made.
    ///
    /// # Errors
    /// `RequestNotFound`, `Unauthorized` (not the request's merchant),
    /// `RequestAlreadyPaid` / `RequestCancelled`, or `InvalidStatus` when
    /// disabling a request that already has partial payments.
    pub fn set_payment_request_partial(
        env: Env,
        merchant: Address,
        request_id: u64,
        allow_partial: bool,
    ) -> Result<(), Error> {
        merchant.require_auth();
        let request = Self::get_payment_request(env.clone(), request_id)?;
        if request.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        match request.status {
            PaymentRequestStatus::Open => {}
            PaymentRequestStatus::Paid => {
                return Err(Error::Payment(PaymentError::RequestAlreadyPaid))
            }
            PaymentRequestStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::RequestCancelled))
            }
        }
        if !allow_partial && Self::get_payment_request_paid_amount(env.clone(), request_id) > 0 {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        let key = DataKey::Payment(PaymentKey::RequestAllowPartial(request_id));
        if allow_partial {
            env.store().set(&key, &true);
        } else {
            env.store().remove(&key);
        }
        (PaymentRequestPartialSet {
            request_id,
            merchant,
            allow_partial,
        })
        .publish(&env);
        Ok(())
    }

    /// Whether partial payments are enabled on a request (#900).
    pub fn get_request_allows_partial(env: Env, request_id: u64) -> bool {
        env.store()
            .get(&DataKey::Payment(PaymentKey::RequestAllowPartial(
                request_id,
            )))
            .unwrap_or(false)
    }

    /// Total paid so far towards a payment request through partial payments (#900).
    pub fn get_payment_request_paid_amount(env: Env, request_id: u64) -> i128 {
        env.store()
            .get(&DataKey::Payment(PaymentKey::RequestPaidAmount(request_id)))
            .unwrap_or(0)
    }

    /// Pays part of an open payment request that allows partial payments (#900).
    ///
    /// `amount` is transferred from `customer` into the contract and added to
    /// the request's `paid_amount`. When `paid_amount` reaches the request's
    /// `amount`, the request becomes `Paid` and a payment record is created
    /// for the full amount with `customer` (the final payer) as its customer,
    /// exactly as `pay_payment_request` does.
    ///
    /// # Returns
    /// The request's `paid_amount` after this payment.
    ///
    /// # Errors
    /// `RequestNotFound`, `RequestAlreadyPaid`, `RequestCancelled`,
    /// `RequestExpired`, `RequestCustomerMismatch`, `InvalidAmount`
    /// (`amount <= 0`), `PartialPaymentNotAllowed` (merchant has not opted in),
    /// `RequestOverpayment` (`paid_amount + amount > request.amount`), or any
    /// `create_payment` check when the final payment completes the request.
    pub fn pay_payment_request_partial(
        env: Env,
        customer: Address,
        request_id: u64,
        amount: i128,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "pay_payment_request")?;
        Self::require_not_paused(&env, "create_payment")?;
        customer.require_auth();
        Self::do_pay_payment_request_partial(&env, customer, request_id, amount)
    }

    fn do_pay_payment_request_partial(
        env: &Env,
        customer: Address,
        request_id: u64,
        amount: i128,
    ) -> Result<i128, Error> {
        let env = env.clone();
        let key = DataKey::Payment(PaymentKey::Request(request_id));
        let mut request: PaymentRequest = env
            .store()
            .get(&key)
            .ok_or(Error::Payment(PaymentError::RequestNotFound))?;
        match request.status {
            PaymentRequestStatus::Open => {}
            PaymentRequestStatus::Paid => {
                return Err(Error::Payment(PaymentError::RequestAlreadyPaid))
            }
            PaymentRequestStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::RequestCancelled))
            }
        }
        if request.expires_at != 0 && env.ledger().timestamp() >= request.expires_at {
            return Err(Error::Payment(PaymentError::RequestExpired));
        }
        if let Some(allowed) = &request.customer {
            if *allowed != customer {
                return Err(Error::Payment(PaymentError::RequestCustomerMismatch));
            }
        }
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        if !Self::get_request_allows_partial(env.clone(), request_id) {
            return Err(Error::Feature(FeatureError::PartialPaymentNotAllowed));
        }
        let paid_amount = Self::get_payment_request_paid_amount(env.clone(), request_id)
            .checked_add(amount)
            .ok_or(Error::Feature(FeatureError::RequestOverpayment))?;
        if paid_amount > request.amount {
            return Err(Error::Feature(FeatureError::RequestOverpayment));
        }

        token::Client::new(&env, &request.token).transfer(
            &customer,
            env.current_contract_address(),
            &amount,
        );

        let contributions_key = DataKey::Payment(PaymentKey::RequestContributions(request_id));
        let mut contributions: Map<Address, i128> = env
            .store()
            .get(&contributions_key)
            .unwrap_or_else(|| Map::new(&env));
        let previous = contributions.get(customer.clone()).unwrap_or(0);
        contributions.set(customer.clone(), previous + amount);

        (PaymentRequestPartiallyPaid {
            request_id,
            customer: customer.clone(),
            amount,
            paid_amount,
        })
        .publish(&env);

        if paid_amount < request.amount {
            env.store().set(&contributions_key, &contributions);
            env.store().set(
                &DataKey::Payment(PaymentKey::RequestPaidAmount(request_id)),
                &paid_amount,
            );
            return Ok(paid_amount);
        }

        // Fully paid: create the payment record now.
        let payment_id = PaymentContract::do_create_payment(
            &env,
            customer.clone(),
            customer.clone(),
            request.merchant.clone(),
            request.amount,
            request.token.clone(),
            request.currency.clone(),
            0,
            request.metadata.clone(),
        )?;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Prefunded(payment_id)), &true);
        env.store().remove(&contributions_key);
        env.store().set(
            &DataKey::Payment(PaymentKey::RequestPaidAmount(request_id)),
            &paid_amount,
        );
        request.status = PaymentRequestStatus::Paid;
        request.payment_id = Some(payment_id);
        env.store().set(&key, &request);

        (PaymentRequestPaid {
            request_id,
            payment_id,
            customer,
        })
        .publish(&env);

        Ok(paid_amount)
    }

    /// Sets the maximum number of open payment requests a merchant may have
    /// outstanding for a single customer (#903).
    ///
    /// A request is open while it is unpaid, uncancelled and unexpired, so paying,
    /// cancelling or letting a request expire frees its slot. Requests created with
    /// `customer = None` are not counted.
    ///
    /// # Arguments
    /// * `admin` - The contract admin (must authorize)
    /// * `max_open_requests` - The cap per (merchant, customer), or `0` for no cap
    ///
    /// # Returns
    /// `Ok(())` on success, or `BasicError::Unauthorized` if `admin` is not the
    /// contract admin.
    ///
    /// # Events
    /// Emits `MaxOpenRequestsSet`.
    pub fn set_max_open_requests(
        env: Env,
        admin: Address,
        max_open_requests: u32,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .store()
            .get(&DataKey::Config(ConfigKey::Admin))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store().set(
            &DataKey::Config(ConfigKey::MaxOpenRequests),
            &max_open_requests,
        );
        (MaxOpenRequestsSet {
            max_open_requests,
            set_by: admin,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns the open payment request cap per (merchant, customer), or `0` when
    /// no cap is set (#903).
    pub fn get_max_open_requests(env: Env) -> u32 {
        env.store()
            .get(&DataKey::Config(ConfigKey::MaxOpenRequests))
            .unwrap_or(0)
    }

    /// Returns the number of open (unpaid, uncancelled, unexpired) payment
    /// requests `merchant` has issued to `customer` (#903).
    pub fn get_open_request_count(env: Env, merchant: Address, customer: Address) -> u32 {
        Self::live_open_requests(&env, &merchant, &customer).len()
    }

    /// Returns a payment request by id (#662).
    ///
    /// # Returns
    /// The `PaymentRequest`, or `RequestNotFound` if it does not exist.
    pub fn get_payment_request(env: Env, request_id: u64) -> Result<PaymentRequest, Error> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::Request(request_id)))
            .ok_or(Error::Payment(PaymentError::RequestNotFound))
    }

    /// Emits `PaymentRequestExpiringSoon` for open payment requests that expire within
    /// `within_seconds` from now, so a keeper can warn customers before they lapse (#974).
    ///
    /// Each request is announced at most once. Requests are visited in id order from an
    /// on-chain cursor: each call inspects at most `limit` request ids, then advances the
    /// cursor, wrapping back to the first id after the last one. Call repeatedly to cover
    /// all requests.
    ///
    /// Requests that are not `Open`, have no expiry (`expires_at == 0`), have already
    /// expired, or expire after the window are skipped and not marked as announced.
    ///
    /// # Arguments
    /// * `within_seconds` - How far ahead (in seconds from now) to look.
    /// * `limit` - Maximum number of request ids to inspect in this call.
    ///
    /// # Errors
    /// Returns `InvalidBatchSize` if `limit` is `0`.
    pub fn announce_expiring_requests(
        env: Env,
        within_seconds: u64,
        limit: u32,
    ) -> Result<(), Error> {
        if limit == 0 {
            return Err(Error::Basic(BasicError::InvalidBatchSize));
        }

        let now = env.ledger().timestamp();
        let window_end = now.saturating_add(within_seconds);
        let last_id: u64 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::RequestCounter))
            .unwrap_or(0);
        let cursor_key = DataKey::Feature(FeatureKey::PaymentRequestExpiryCursor);
        let cursor: u64 = env.store().get(&cursor_key).unwrap_or(0);
        let end = cursor.saturating_add(limit as u64).min(last_id);

        for request_id in (cursor + 1)..=end {
            let request: PaymentRequest = match env
                .store()
                .get(&DataKey::Payment(PaymentKey::Request(request_id)))
            {
                Some(r) => r,
                None => continue,
            };

            if request.status != PaymentRequestStatus::Open
                || request.expires_at == 0
                || now >= request.expires_at
                || request.expires_at > window_end
            {
                continue;
            }

            let announced_key =
                DataKey::Feature(FeatureKey::PaymentRequestExpiryAnnounced(request_id));
            if env.store().has(&announced_key) {
                continue;
            }
            env.store().set(&announced_key, &true);

            (PaymentRequestExpiringSoon {
                request_id,
                merchant: request.merchant,
                customer: request.customer,
                expires_at: request.expires_at,
            })
            .publish(&env);
        }

        // Start the next call after `end`, or from the beginning once the last id is reached.
        let next_cursor = if end >= last_id { 0 } else { end };
        env.store().set(&cursor_key, &next_cursor);

        Ok(())
    }

    /// Creates a reusable payment link with a usage cap.
    ///
    /// # Arguments
    /// * `merchant` - The merchant creating the link (must authorize)
    /// * `amount` - The payment amount (must be positive)
    /// * `token` - The token address for payments
    /// * `currency` - The currency type
    /// * `usage_cap` - Maximum number of uses (0 = unlimited)
    /// * `expiry_seconds` - Seconds until expiration (0 = never expires)
    /// * `metadata` - Optional metadata string
    /// * `description` - Description of what the link is for
    ///
    /// # Returns
    /// The created link's ID, or an error if parameters are invalid.
    pub fn create_payment_link(
        env: Env,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        usage_cap: u32,
        expiry_seconds: u64,
        metadata: String,
        description: String,
    ) -> Result<u64, Error> {
        merchant.require_auth();
        Self::require_not_paused(&env, "create_payment_link")?;

        if amount <= 0 {
            return Err(Error::Payment(PaymentError::InvalidPaymentLinkAmount));
        }

        // Get and increment counter
        let counter_key = DataKey::Payment(PaymentKey::PaymentLinkCounter);
        let link_id: u64 = env.store().get(&counter_key).unwrap_or(0) + 1;
        env.store().set(&counter_key, &link_id);

        let current_time = env.ledger().timestamp();
        let expires_at = if expiry_seconds > 0 {
            current_time + expiry_seconds
        } else {
            0
        };

        let link = PaymentLink {
            id: link_id,
            merchant: merchant.clone(),
            amount,
            token,
            currency,
            usage_cap,
            usage_count: 0,
            expires_at,
            metadata,
            description,
            status: PaymentLinkStatus::Active,
            created_at: current_time,
            last_used_at: None,
        };

        env.store()
            .set(&DataKey::Payment(PaymentKey::PaymentLink(link_id)), &link);

        PaymentLinkCreated {
            link_id,
            merchant,
            amount,
            usage_cap,
        }
        .publish(&env);

        Ok(link_id)
    }

    /// Creates a reusable payment link that accepts a choice of tokens (#966).
    ///
    /// Each token has its own amount. Usage cap and expiry are shared by all
    /// tokens. Payers pick the token in `use_payment_link`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant creating the link (must authorize)
    /// * `tokens` - Accepted `(token, amount)` pairs: 1 to `MAX_PAYMENT_LINK_TOKENS`
    ///   entries, no duplicate tokens, every amount positive and every token on
    ///   the allowed-token list
    /// * `currency` - The currency type
    /// * `usage_cap` - Maximum number of uses across all tokens (0 = unlimited)
    /// * `expiry_seconds` - Seconds until expiration (0 = never expires)
    /// * `metadata` - Optional metadata string
    /// * `description` - Description of what the link is for
    ///
    /// # Returns
    /// The created link's ID, or an error if parameters are invalid.
    pub fn create_multi_token_payment_link(
        env: Env,
        merchant: Address,
        tokens: Vec<(Address, i128)>,
        currency: Currency,
        usage_cap: u32,
        expiry_seconds: u64,
        metadata: String,
        description: String,
    ) -> Result<u64, Error> {
        merchant.require_auth();
        Self::require_not_paused(&env, "create_payment_link")?;

        let count = tokens.len();
        if count == 0 || count > MAX_PAYMENT_LINK_TOKENS {
            return Err(Error::PaymentLink(
                PaymentLinkError::InvalidPaymentLinkTokens,
            ));
        }
        for (i, (token, amount)) in tokens.iter().enumerate() {
            if amount <= 0 {
                return Err(Error::Payment(PaymentError::InvalidPaymentLinkAmount));
            }
            if !PaymentContract::is_token_allowed(&env, &token) {
                return Err(Error::Payment(PaymentError::TokenNotAllowed));
            }
            for (earlier, _) in tokens.iter().take(i) {
                if earlier == token {
                    return Err(Error::PaymentLink(
                        PaymentLinkError::InvalidPaymentLinkTokens,
                    ));
                }
            }
        }

        // Get and increment counter
        let counter_key = DataKey::Payment(PaymentKey::PaymentLinkCounter);
        let link_id: u64 = env.store().get(&counter_key).unwrap_or(0) + 1;
        env.store().set(&counter_key, &link_id);

        let current_time = env.ledger().timestamp();
        let expires_at = if expiry_seconds > 0 {
            current_time + expiry_seconds
        } else {
            0
        };

        // `token` and `amount` mirror the first pair; the full list is stored separately.
        let (token, amount) = tokens.get(0).unwrap();
        let link = PaymentLink {
            id: link_id,
            merchant: merchant.clone(),
            amount,
            token,
            currency,
            usage_cap,
            usage_count: 0,
            expires_at,
            metadata,
            description,
            status: PaymentLinkStatus::Active,
            created_at: current_time,
            last_used_at: None,
        };

        env.store()
            .set(&DataKey::Payment(PaymentKey::PaymentLink(link_id)), &link);
        env.store().set(
            &DataKey::Payment(PaymentKey::PaymentLinkTokens(link_id)),
            &tokens,
        );

        MultiTokenPaymentLinkCreated {
            link_id,
            merchant,
            token_count: count,
            usage_cap,
        }
        .publish(&env);

        Ok(link_id)
    }

    /// Uses a payment link to create a payment.
    ///
    /// # Arguments
    /// * `customer` - The customer making the payment (must authorize)
    /// * `link_id` - The payment link to use
    /// * `token` - The token to pay in; must be one of the link's accepted tokens
    ///   (the link's own token for a single-token link)
    ///
    /// # Returns
    /// The created payment's ID, or an error if the link is inactive, expired,
    /// has reached its usage cap, or does not accept `token`.
    pub fn use_payment_link(
        env: Env,
        customer: Address,
        link_id: u64,
        token: Address,
    ) -> Result<u64, Error> {
        // `customer` authorization is required by `create_payment` below;
        // requiring it here too fails with "frame is already authorized".
        Self::require_not_paused(&env, "use_payment_link")?;
        Self::require_not_paused(&env, "create_payment")?;

        let link_key = DataKey::Payment(PaymentKey::PaymentLink(link_id));
        let mut link: PaymentLink = env
            .store()
            .get(&link_key)
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))?;

        // Check link status
        if link.status != PaymentLinkStatus::Active {
            return Err(Error::Payment(PaymentError::PaymentLinkInactive));
        }

        // Check expiration
        let current_time = env.ledger().timestamp();
        if link.expires_at > 0 && current_time >= link.expires_at {
            link.status = PaymentLinkStatus::Expired;
            env.store().set(&link_key, &link);
            return Err(Error::Payment(PaymentError::PaymentLinkExpired));
        }

        // Check usage cap
        if link.usage_cap > 0 && link.usage_count >= link.usage_cap {
            return Err(Error::Payment(PaymentError::PaymentLinkUsageCapReached));
        }

        let amount = Self::link_amount_for_token(&env, &link, &token)?;

        // Create payment using the link details
        let payment_id = Self::create_payment(
            env.clone(),
            customer.clone(),
            link.merchant.clone(),
            amount,
            token.clone(),
            link.currency.clone(),
            0, // no expiry on the payment itself
            link.metadata.clone(),
        )?;

        // Multi-token links (#966): stats are kept per token, since amounts and
        // units differ between tokens.
        if env
            .store()
            .has(&DataKey::Payment(PaymentKey::PaymentLinkTokens(link_id)))
        {
            link.usage_count += 1;
            link.last_used_at = Some(current_time);
            env.store().set(&link_key, &link);

            let stats_key =
                DataKey::Payment(PaymentKey::PaymentLinkTokenStats(link_id, token.clone()));
            let mut token_stats: PaymentLinkStats =
                env.store().get(&stats_key).unwrap_or(PaymentLinkStats {
                    link_id,
                    usage_count: 0,
                    total_collected: 0,
                    unique_payers: 0,
                    last_used_at: None,
                });
            token_stats.usage_count = token_stats.usage_count.saturating_add(1);
            token_stats.total_collected = token_stats.total_collected.saturating_add(amount);
            token_stats.last_used_at = Some(current_time);
            let payer_key = DataKey::Payment(PaymentKey::PaymentLinkTokenPayer(
                link_id,
                token.clone(),
                customer.clone(),
            ));
            if !env.store().has(&payer_key) {
                env.store().set(&payer_key, &true);
                token_stats.unique_payers = token_stats.unique_payers.saturating_add(1);
            }
            env.store().set(&stats_key, &token_stats);

            PaymentLinkTokenUsed {
                link_id,
                token,
                payment_id,
                customer,
                usage_count: link.usage_count,
                total_collected: token_stats.total_collected,
                unique_payers: token_stats.unique_payers,
            }
            .publish(&env);

            return Ok(payment_id);
        }

        // Issue #904: revenue stats, written in the same invocation as the payment.
        // Loaded before the usage increment so legacy links backfill correctly.
        let mut stats = Self::load_payment_link_stats(&env, &link);

        // Update link usage
        link.usage_count += 1;
        link.last_used_at = Some(current_time);
        env.store().set(&link_key, &link);

        stats.usage_count = link.usage_count;
        stats.total_collected = stats.total_collected.saturating_add(link.amount);
        stats.last_used_at = Some(current_time);
        let payer_key = DataKey::Payment(PaymentKey::PaymentLinkPayer(link_id, customer.clone()));
        if !env.store().has(&payer_key) {
            env.store().set(&payer_key, &true);
            stats.unique_payers = stats.unique_payers.saturating_add(1);
        }
        env.store().set(
            &DataKey::Payment(PaymentKey::PaymentLinkStats(link_id)),
            &stats,
        );

        PaymentLinkUsed {
            link_id,
            payment_id,
            customer,
            usage_count: link.usage_count,
            total_collected: stats.total_collected,
            unique_payers: stats.unique_payers,
        }
        .publish(&env);

        Ok(payment_id)
    }

    /// Deactivates a payment link so it can no longer be used.
    ///
    /// # Arguments
    /// * `merchant` - The merchant that created the link (must authorize)
    /// * `link_id` - The link to deactivate
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the link doesn't exist or the
    /// caller is not its merchant.
    pub fn deactivate_payment_link(env: Env, merchant: Address, link_id: u64) -> Result<(), Error> {
        merchant.require_auth();

        let link_key = DataKey::Payment(PaymentKey::PaymentLink(link_id));
        let mut link: PaymentLink = env
            .store()
            .get(&link_key)
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))?;

        if link.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        link.status = PaymentLinkStatus::Inactive;
        env.store().set(&link_key, &link);

        PaymentLinkDeactivated { link_id, merchant }.publish(&env);

        Ok(())
    }

    /// Reactivates a payment link so it can be used again.
    ///
    /// # Arguments
    /// * `merchant` - The merchant that created the link (must authorize)
    /// * `link_id` - The link to reactivate
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the link doesn't exist, the
    /// caller is not its merchant, or the link is expired.
    pub fn reactivate_payment_link(env: Env, merchant: Address, link_id: u64) -> Result<(), Error> {
        merchant.require_auth();

        let link_key = DataKey::Payment(PaymentKey::PaymentLink(link_id));
        let mut link: PaymentLink = env
            .store()
            .get(&link_key)
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))?;

        if link.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Can't reactivate expired links
        let current_time = env.ledger().timestamp();
        if link.expires_at > 0 && current_time >= link.expires_at {
            return Err(Error::Payment(PaymentError::PaymentLinkExpired));
        }

        link.status = PaymentLinkStatus::Active;
        env.store().set(&link_key, &link);

        PaymentLinkReactivated { link_id, merchant }.publish(&env);

        Ok(())
    }

    /// Returns a payment link by id.
    ///
    /// # Returns
    /// The `PaymentLink`, or `PaymentLinkNotFound` if it does not exist.
    pub fn get_payment_link(env: Env, link_id: u64) -> Result<PaymentLink, Error> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::PaymentLink(link_id)))
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))
    }

    /// Returns revenue stats for a payment link (#904).
    ///
    /// # Returns
    /// The link's `PaymentLinkStats`, or `PaymentLinkNotFound` if the link
    /// does not exist. A link that has never been used reports zero totals.
    ///
    /// Fails with `MultiTokenStatsRequired` for a multi-token link; use
    /// `get_payment_link_token_stats` instead (#966).
    pub fn get_payment_link_stats(env: Env, link_id: u64) -> Result<PaymentLinkStats, Error> {
        let link: PaymentLink = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PaymentLink(link_id)))
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))?;
        if Self::is_multi_token_link(&env, link_id) {
            return Err(Error::PaymentLink(
                PaymentLinkError::MultiTokenStatsRequired,
            ));
        }
        Ok(Self::load_payment_link_stats(&env, &link))
    }

    /// Returns the `(token, amount)` pairs a payment link accepts (#966).
    /// A single-token link returns its one pair.
    ///
    /// # Returns
    /// The accepted pairs, or `PaymentLinkNotFound` if the link does not exist.
    pub fn get_payment_link_tokens(env: Env, link_id: u64) -> Result<Vec<(Address, i128)>, Error> {
        let link: PaymentLink = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PaymentLink(link_id)))
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))?;
        Ok(Self::link_tokens(&env, &link))
    }

    /// Returns revenue stats for one token of a payment link (#966).
    ///
    /// # Returns
    /// The link's `PaymentLinkStats` for `token`, with a zeroed record if the
    /// token has not been used yet. Fails with `PaymentLinkNotFound` if the link
    /// does not exist, or `TokenNotAccepted` if the link does not accept `token`.
    pub fn get_payment_link_token_stats(
        env: Env,
        link_id: u64,
        token: Address,
    ) -> Result<PaymentLinkStats, Error> {
        let link: PaymentLink = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PaymentLink(link_id)))
            .ok_or(Error::Payment(PaymentError::PaymentLinkNotFound))?;
        Self::link_amount_for_token(&env, &link, &token)?;
        if !Self::is_multi_token_link(&env, link_id) {
            return Ok(Self::load_payment_link_stats(&env, &link));
        }
        Ok(env
            .store()
            .get(&DataKey::Payment(PaymentKey::PaymentLinkTokenStats(
                link_id, token,
            )))
            .unwrap_or(PaymentLinkStats {
                link_id,
                usage_count: 0,
                total_collected: 0,
                unique_payers: 0,
                last_used_at: None,
            }))
    }

    fn is_multi_token_link(env: &Env, link_id: u64) -> bool {
        env.store()
            .has(&DataKey::Payment(PaymentKey::PaymentLinkTokens(link_id)))
    }

    /// The `(token, amount)` pairs `link` accepts: the stored list for a
    /// multi-token link, otherwise the link's own token and amount (#966).
    fn link_tokens(env: &Env, link: &PaymentLink) -> Vec<(Address, i128)> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::PaymentLinkTokens(link.id)))
            .unwrap_or_else(|| {
                let mut tokens = Vec::new(env);
                tokens.push_back((link.token.clone(), link.amount));
                tokens
            })
    }

    /// Amount `link` charges in `token`, or `TokenNotAccepted` (#966).
    fn link_amount_for_token(
        env: &Env,
        link: &PaymentLink,
        token: &Address,
    ) -> Result<i128, Error> {
        for (accepted, amount) in Self::link_tokens(env, link).iter() {
            if accepted == *token {
                return Ok(amount);
            }
        }
        Err(Error::PaymentLink(PaymentLinkError::TokenNotAccepted))
    }

    /// Stored stats for `link`, or a zeroed record. Links used before #904
    /// carry their prior usage forward with `amount * usage_count` as the total.
    fn load_payment_link_stats(env: &Env, link: &PaymentLink) -> PaymentLinkStats {
        env.store()
            .get(&DataKey::Payment(PaymentKey::PaymentLinkStats(link.id)))
            .unwrap_or(PaymentLinkStats {
                link_id: link.id,
                usage_count: link.usage_count,
                total_collected: link.amount.saturating_mul(link.usage_count as i128),
                unique_payers: 0,
                last_used_at: link.last_used_at,
            })
    }

    /// Adds a fee-exempt tip for the merchant to a pending payment (#675).
    ///
    /// The tip is transferred from the customer into the contract immediately
    /// and held alongside the payment; calling again adds to the existing tip.
    /// On completion it is paid to the merchant in full (platform fees are
    /// computed on `amount` only); on refund, cancellation or expiry it is
    /// returned to the customer.
    ///
    /// # Arguments
    /// * `customer` - The payment's customer (must authorize and fund the tip)
    /// * `payment_id` - The pending payment to tip on
    /// * `tip_amount` - The tip in base token units of the payment's token (`> 0`)
    ///
    /// # Returns
    /// `Ok(total_tip)` on success, or `BasicError::InvalidAmount` if `tip_amount`
    /// is not positive, `PaymentError::NotFound`, `BasicError::Unauthorized` if
    /// `customer` is not the payment's customer, `PaymentError::Expired`, or
    /// `PaymentError::InvalidStatus` if the payment is not `Pending` or is an
    /// escrowed or split payment.
    pub fn add_tip(
        env: Env,
        customer: Address,
        payment_id: u64,
        tip_amount: i128,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "create_payment")?;
        customer.require_auth();
        if tip_amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        let payment: Payment = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;
        if payment.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        if PaymentContract::is_payment_expired(&env, payment_id) {
            return Err(Error::Payment(PaymentError::Expired));
        }
        // Escrowed and split payments settle outside `do_complete_payment`, so
        // a tip on them could never reach the merchant.
        if env
            .store()
            .has(&DataKey::State(StateDataKey::EscrowedPayment(payment_id)))
            || env
                .store()
                .has(&DataKey::Feature(FeatureKey::SplitConfig(payment_id)))
        {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        token::Client::new(&env, &payment.token).transfer(
            &customer,
            env.current_contract_address(),
            &tip_amount,
        );
        let total_tip = PaymentContract::get_tip(&env, payment_id) + tip_amount;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Tip(payment_id)), &total_tip);
        (PaymentTipAdded {
            payment_id,
            tip_amount,
        })
        .publish(&env);
        Ok(total_tip)
    }

    /// Returns the tip attached to a payment, or 0 if it has none (#675).
    pub fn get_payment_tip(env: Env, payment_id: u64) -> i128 {
        PaymentContract::get_tip(&env, payment_id)
    }

    /// Returns a payment's status history in chronological order (#682).
    ///
    /// Each entry records the status entered, the ledger timestamp and the
    /// address that caused the transition. Permissionless transitions
    /// (`expire_payment`, `finalize_installment_payment`, `execute_large_payment`,
    /// `execute_if_condition_met`) record the contract's own address as actor.
    /// At most `MAX_STATUS_HISTORY` entries are kept; older ones are dropped.
    pub fn get_payment_status_history(env: Env, payment_id: u64) -> Vec<PaymentStatusEntry> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::StatusHistory(payment_id)))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Schedules a future payment by escrowing tokens until the scheduled time.
    ///
    /// # Arguments
    /// * `customer` - The customer scheduling the payment (must authorize)
    /// * `merchant` - The merchant who will receive the payment
    /// * `token` - The SPL token address for the payment
    /// * `amount` - The payment amount in base token units
    /// * `scheduled_at` - The ledger timestamp at which the payment should be executed
    ///
    /// # Returns
    /// `Ok(payment_id)` on success, or an error if the amount is non-positive, the scheduled
    /// time is in the past, or the contract is paused.
    pub fn schedule_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        token: Address,
        amount: i128,
        scheduled_at: u64,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "schedule_payment")?;
        Self::require_registered_merchant(&env, &merchant)?;
        customer.require_auth();
        if amount <= 0 {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        let now = env.ledger().timestamp();
        if scheduled_at <= now {
            return Err(Error::Payment(PaymentError::InvalidScheduleTime));
        }

        let token_client = token::Client::new(&env, &token);
        let contract_address = env.current_contract_address();
        token_client.transfer_from(&contract_address, &customer, &contract_address, &amount);

        let counter: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::ScheduledPaymentCounter))
            .unwrap_or(0);
        let payment_id = counter + 1;
        let scheduled = ScheduledPayment {
            payment_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            token,
            amount,
            scheduled_at,
            executed: false,
            cancelled: false,
            series_id: None,
        };
        env.store().set(
            &DataKey::State(StateDataKey::ScheduledPayment(payment_id)),
            &scheduled,
        );
        env.store().set(
            &DataKey::State(StateDataKey::ScheduledPaymentCounter),
            &payment_id,
        );

        (PaymentCreated {
            payment_id,
            payer: customer.clone(),
            customer,
            merchant,
            amount,
        })
        .publish(&env);

        Ok(payment_id)
    }

    /// Schedules a fixed series of `count` payments, one every `interval` seconds, starting
    /// at `first_at` (#969). All `count * amount` tokens are escrowed now.
    ///
    /// # Arguments
    /// * `customer` - The customer scheduling the series (must authorize)
    /// * `merchant` - The merchant who will receive each payment
    /// * `token` - The token address for the payments
    /// * `amount` - The amount of each payment in base token units
    /// * `first_at` - The ledger timestamp of the first payment
    /// * `interval` - Seconds between consecutive payments
    /// * `count` - Number of payments, `1..=MAX_SERIES_COUNT`
    ///
    /// # Returns
    /// `Ok(series_id)` on success. Each payment records it in `ScheduledPayment::series_id`.
    pub fn schedule_payment_series(
        env: Env,
        customer: Address,
        merchant: Address,
        token: Address,
        amount: i128,
        first_at: u64,
        interval: u64,
        count: u32,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "schedule_payment_series")?;
        Self::require_registered_merchant(&env, &merchant)?;
        customer.require_auth();
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        if count == 0 || count > MAX_SERIES_COUNT {
            return Err(Error::FeatureExt(FeatureExtError::InvalidSeriesCount));
        }
        if interval == 0 {
            return Err(Error::Basic(BasicError::InvalidInterval));
        }
        if first_at <= env.ledger().timestamp() {
            return Err(Error::Payment(PaymentError::InvalidScheduleTime));
        }
        // Every scheduled time lies between `first_at` and `last_at`, so checking the last
        // one once makes the per-payment arithmetic below safe.
        (count as u64 - 1)
            .checked_mul(interval)
            .and_then(|span| first_at.checked_add(span))
            .ok_or(Error::Payment(PaymentError::BillingOverflow))?;
        let total = amount
            .checked_mul(count as i128)
            .ok_or(Error::Payment(PaymentError::BillingOverflow))?;

        let token_client = token::Client::new(&env, &token);
        let contract_address = env.current_contract_address();
        token_client.transfer_from(&contract_address, &customer, &contract_address, &total);

        let last_series_id: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::PaymentSeriesCounter))
            .unwrap_or(0);
        let series_id = last_series_id + 1;
        let counter: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::ScheduledPaymentCounter))
            .unwrap_or(0);
        let first_payment_id = counter + 1;
        for offset in 0..count {
            let payment_id = first_payment_id + offset as u64;
            let scheduled = ScheduledPayment {
                payment_id,
                customer: customer.clone(),
                merchant: merchant.clone(),
                token: token.clone(),
                amount,
                scheduled_at: first_at + offset as u64 * interval,
                executed: false,
                cancelled: false,
                series_id: Some(series_id),
            };
            env.store().set(
                &DataKey::State(StateDataKey::ScheduledPayment(payment_id)),
                &scheduled,
            );
            (PaymentCreated {
                payment_id,
                payer: customer.clone(),
                customer: customer.clone(),
                merchant: merchant.clone(),
                amount,
            })
            .publish(&env);
        }
        let last_payment_id = first_payment_id + count as u64 - 1;
        env.store().set(
            &DataKey::State(StateDataKey::ScheduledPaymentCounter),
            &last_payment_id,
        );

        let series = PaymentSeries {
            series_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            token,
            amount,
            first_at,
            interval,
            count,
            first_payment_id,
            cancelled: false,
        };
        env.store().set(
            &DataKey::State(StateDataKey::PaymentSeries(series_id)),
            &series,
        );
        env.store().set(
            &DataKey::State(StateDataKey::PaymentSeriesCounter),
            &series_id,
        );

        (PaymentSeriesScheduled {
            series_id,
            customer,
            merchant,
            amount,
            count,
            first_payment_id,
        })
        .publish(&env);

        Ok(series_id)
    }

    /// Cancels every not-yet-executed payment in a series and refunds the escrowed tokens (#969).
    /// Payments that were already executed or cancelled individually are left as they are.
    ///
    /// # Arguments
    /// * `caller` - The customer who scheduled the series, or an admin (must authorize)
    /// * `series_id` - The series to cancel
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the series is not found, has already been
    /// cancelled, the caller is unauthorized, or the contract is paused.
    pub fn cancel_payment_series(env: Env, caller: Address, series_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "cancel_payment_series")?;
        caller.require_auth();
        let mut series: PaymentSeries = env
            .store()
            .get(&DataKey::State(StateDataKey::PaymentSeries(series_id)))
            .ok_or(Error::FeatureExt(FeatureExtError::SeriesNotFound))?;
        if series.cancelled {
            return Err(Error::FeatureExt(FeatureExtError::SeriesAlreadyCancelled));
        }
        if caller != series.customer {
            let stored_admin: Address = env
                .store()
                .get(&DataKey::Config(ConfigKey::Admin))
                .ok_or(Error::Basic(BasicError::Unauthorized))?;
            if caller != stored_admin {
                return Err(Error::Basic(BasicError::Unauthorized));
            }
        }

        let mut refunded_amount: i128 = 0;
        let mut cancelled_count: u32 = 0;
        for offset in 0..series.count {
            let payment_id = series.first_payment_id + offset as u64;
            let key = DataKey::State(StateDataKey::ScheduledPayment(payment_id));
            let mut scheduled: ScheduledPayment = env
                .store()
                .get(&key)
                .ok_or(Error::Payment(PaymentError::NotFound))?;
            if scheduled.executed || scheduled.cancelled {
                continue;
            }
            scheduled.cancelled = true;
            env.store().set(&key, &scheduled);
            refunded_amount += scheduled.amount;
            cancelled_count += 1;
        }
        series.cancelled = true;
        env.store().set(
            &DataKey::State(StateDataKey::PaymentSeries(series_id)),
            &series,
        );

        if refunded_amount > 0 {
            let token_client = token::Client::new(&env, &series.token);
            let contract_address = env.current_contract_address();
            token_client.transfer(&contract_address, &series.customer, &refunded_amount);
        }

        (PaymentSeriesCancelled {
            series_id,
            cancelled_count,
            refunded_amount,
        })
        .publish(&env);
        Ok(())
    }

    /// Retrieves the record of a scheduled payment series (#969).
    ///
    /// The payments in the series are `ScheduledPayment`s with IDs
    /// `first_payment_id .. first_payment_id + count`, retrievable with `get_scheduled_payment`.
    ///
    /// # Returns
    /// `Ok(PaymentSeries)` on success, or `FeatureExtError::SeriesNotFound` if not found.
    pub fn get_payment_series(env: Env, series_id: u64) -> Result<PaymentSeries, Error> {
        env.store()
            .get(&DataKey::State(StateDataKey::PaymentSeries(series_id)))
            .ok_or(Error::FeatureExt(FeatureExtError::SeriesNotFound))
    }

    /// Executes a previously scheduled payment once its scheduled time has passed.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the scheduled payment to execute
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, has been cancelled,
    /// was already executed, is not yet due, the customer is flagged, spend limits are
    /// exceeded, or the contract is paused.
    pub fn execute_scheduled_payment(env: Env, payment_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "execute_scheduled_payment")?;
        let mut scheduled: ScheduledPayment = env
            .store()
            .get(&DataKey::State(StateDataKey::ScheduledPayment(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;
        if scheduled.cancelled {
            return Err(Error::Payment(PaymentError::ScheduledPaymentCancelled));
        }
        if scheduled.executed {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }
        if env.ledger().timestamp() < scheduled.scheduled_at {
            return Err(Error::Payment(PaymentError::NotYetDue));
        }

        // Check customer spend limit (#282)
        PaymentContract::check_and_update_spend_limit(&env, &scheduled.customer, scheduled.amount)?;

        Self::settle_or_accumulate(
            &env,
            scheduled.merchant.clone(),
            scheduled.token.clone(),
            scheduled.amount,
        )?;
        scheduled.executed = true;
        env.store().set(
            &DataKey::State(StateDataKey::ScheduledPayment(payment_id)),
            &scheduled,
        );
        Ok(())
    }

    /// Cancels a scheduled payment and refunds the escrowed tokens to the customer.
    ///
    /// # Arguments
    /// * `caller` - The customer who scheduled the payment, or an admin (must authorize)
    /// * `payment_id` - The ID of the scheduled payment to cancel
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, has already been
    /// executed or cancelled, the caller is unauthorized, or the contract is paused.
    pub fn cancel_scheduled_payment(
        env: Env,
        caller: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "cancel_scheduled_payment")?;
        caller.require_auth();
        let mut scheduled: ScheduledPayment = env
            .store()
            .get(&DataKey::State(StateDataKey::ScheduledPayment(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;
        if scheduled.executed {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }
        if scheduled.cancelled {
            return Err(Error::Payment(PaymentError::ScheduledPaymentCancelled));
        }
        if caller != scheduled.customer {
            let stored_admin: Address = env
                .store()
                .get(&DataKey::Config(ConfigKey::Admin))
                .ok_or(Error::Basic(BasicError::Unauthorized))?;
            if caller != stored_admin {
                return Err(Error::Basic(BasicError::Unauthorized));
            }
        }

        let token_client = token::Client::new(&env, &scheduled.token);
        let contract_address = env.current_contract_address();
        token_client.transfer(&contract_address, &scheduled.customer, &scheduled.amount);
        scheduled.cancelled = true;
        env.store().set(
            &DataKey::State(StateDataKey::ScheduledPayment(payment_id)),
            &scheduled,
        );
        Ok(())
    }

    /// Retrieves the details of a scheduled payment.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the scheduled payment to retrieve
    ///
    /// # Returns
    /// `Ok(ScheduledPayment)` on success, or `Error::Payment(NotFound)` if not found.
    pub fn get_scheduled_payment(env: Env, payment_id: u64) -> Result<ScheduledPayment, Error> {
        env.store()
            .get(&DataKey::State(StateDataKey::ScheduledPayment(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))
    }

    /// Pays `amount` to the merchant, or accumulates it under their payout
    /// schedule, after withholding any rolling reserve (#901).
    ///
    /// Returns the amount withheld into the rolling reserve.
    fn settle_or_accumulate(
        env: &Env,
        merchant: Address,
        token: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        // Issue #901: hold back the merchant's rolling reserve share first.
        let held = Self::withhold_rolling_reserve(env, &merchant, &token, amount);
        let amount = amount - held;

        // If merchant has a payout schedule for this token and it's not Immediate (or payouts
        // are held, #963), accumulate
        let payouts_held = Self::payouts_held(env, &merchant);
        if let Some(mut schedule) =
            env.store()
                .get::<PayoutSchedule>(&DataKey::Merchant(MerchantDataKey::PayoutSchedule(
                    merchant.clone(),
                )))
        {
            if schedule.token == token
                && (payouts_held || schedule.frequency != PayoutFrequency::Immediate)
            {
                schedule.accumulated += amount;
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::PayoutSchedule(merchant.clone())),
                    &schedule,
                );
                return Ok(held);
            }
        }

        // Otherwise perform immediate transfer
        Self::transfer_merchant_payout(env, &merchant, &token, amount);
        Ok(held)
    }

    /// Withholds the merchant's rolling reserve share of a settlement and
    /// records it as a slice released after the configured hold (#901).
    ///
    /// Returns the amount withheld (`0` when no reserve is configured).
    fn withhold_rolling_reserve(
        env: &Env,
        merchant: &Address,
        token: &Address,
        amount: i128,
    ) -> i128 {
        if amount <= 0 {
            return 0;
        }
        let config: Option<RollingReserveConfig> =
            env.store()
                .get(&DataKey::Merchant(MerchantDataKey::RollingReserveConfig(
                    merchant.clone(),
                )));
        let Some(config) = config else {
            return 0;
        };
        let held = amount.saturating_mul(config.bps as i128) / 10_000;
        if held <= 0 {
            return 0;
        }

        let now = env.ledger().timestamp();
        let release_at = now.saturating_add(config.hold_seconds);
        let count_key = DataKey::Merchant(MerchantDataKey::RollingReserveCount(merchant.clone()));
        let index: u64 = env.store().get(&count_key).unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::RollingReserveSlice(
                merchant.clone(),
                index,
            )),
            &RollingReserveSlice {
                token: token.clone(),
                amount: held,
                held_at: now,
                release_at,
            },
        );
        env.store().set(&count_key, &(index + 1));

        let held_key = DataKey::Merchant(MerchantDataKey::RollingReserveHeld(
            merchant.clone(),
            token.clone(),
        ));
        let total: i128 = env.store().get(&held_key).unwrap_or(0);
        env.store().set(&held_key, &(total + held));
        PaymentContract::adjust_rolling_reserve_total(env, token, held);

        (RollingReserveWithheld {
            merchant: merchant.clone(),
            token: token.clone(),
            amount: held,
            release_at,
        })
        .publish(env);
        held
    }

    /// Configures a merchant's payout schedule for accumulating payments before settlement.
    ///
    /// # Arguments
    /// * `merchant` - The merchant configuring the payout schedule (must authorize)
    /// * `frequency` - How often payouts should occur (Immediate, Daily, Weekly, Monthly)
    /// * `token` - The SPL token address to accumulate for payouts
    /// * `min_payout_amount` - Minimum accumulated amount a scheduled payout must reach
    ///   to transfer; `0` disables the threshold (Issue #954)
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// * `InvalidMinPayoutAmount` - `min_payout_amount` is negative.
    pub fn set_payout_schedule(
        env: Env,
        merchant: Address,
        frequency: PayoutFrequency,
        token: Address,
        min_payout_amount: i128,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if min_payout_amount < 0 {
            return Err(Error::FeatureExt(FeatureExtError::InvalidMinPayoutAmount));
        }
        let now = env.ledger().timestamp();
        let next = match frequency {
            PayoutFrequency::Immediate => now,
            PayoutFrequency::Daily => now + SECONDS_PER_DAY,
            PayoutFrequency::Weekly => now + SECONDS_PER_DAY * 7,
            PayoutFrequency::Monthly => now + SECONDS_PER_DAY * 30,
        };
        let schedule = PayoutSchedule {
            merchant: merchant.clone(),
            token: token.clone(),
            frequency,
            next_payout_at: next,
            accumulated: 0,
        };
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::PayoutMinAmount(merchant.clone())),
            &min_payout_amount,
        );
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::PayoutSchedule(merchant)),
            &schedule,
        );
        Ok(())
    }

    /// Returns the minimum accumulated amount a scheduled payout must reach (Issue #954).
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    ///
    /// # Returns
    /// The threshold in base token units, or 0 if none was set (including schedules
    /// created before the threshold existed).
    pub fn get_min_payout_amount(env: Env, merchant: Address) -> i128 {
        env.store()
            .get::<i128>(&DataKey::Merchant(MerchantDataKey::PayoutMinAmount(
                merchant,
            )))
            .unwrap_or(0)
    }

    /// Retrieves the payout schedule configuration for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    ///
    /// # Returns
    /// `Some(PayoutSchedule)` if configured, or `None` otherwise.
    pub fn get_payout_schedule(env: Env, merchant: Address) -> Option<PayoutSchedule> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::PayoutSchedule(
                merchant,
            )))
    }

    /// Triggers an accumulated payout for a merchant, transferring held funds.
    ///
    /// # Arguments
    /// * `merchant` - The merchant requesting the payout (must authorize)
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payout schedule is not found, the payout
    /// period has not elapsed, or there is nothing to settle. If the accumulated balance
    /// is below the merchant's minimum payout amount (Issue #954), nothing is transferred,
    /// `PayoutDeferred` is emitted, the balance carries over and the schedule still rolls
    /// forward; this returns `Ok(())`.
    pub fn trigger_scheduled_payout(env: Env, merchant: Address) -> Result<(), Error> {
        merchant.require_auth();
        if Self::payouts_held(&env, &merchant) {
            return Err(Error::FeatureExt(FeatureExtError::PayoutsHeld));
        }
        let mut schedule: PayoutSchedule = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::PayoutSchedule(
                merchant.clone(),
            )))
            .ok_or(Error::Payment(PaymentError::PayoutScheduleNotFound))?;
        let now = env.ledger().timestamp();
        if now < schedule.next_payout_at {
            return Err(Error::Payment(PaymentError::PayoutNotYetDue));
        }
        if schedule.accumulated == 0 {
            return Err(Error::Payment(PaymentError::NothingToSettle));
        }
        let min_payout_amount = Self::get_min_payout_amount(env.clone(), merchant.clone());
        if schedule.accumulated < min_payout_amount {
            (PayoutDeferred {
                merchant: merchant.clone(),
                token: schedule.token.clone(),
                amount: schedule.accumulated,
                min_payout_amount,
            })
            .publish(&env);
        } else {
            Self::transfer_merchant_payout(&env, &merchant, &schedule.token, schedule.accumulated);
            schedule.accumulated = 0;
        }
        let period = match schedule.frequency {
            PayoutFrequency::Immediate => SECONDS_PER_DAY,
            PayoutFrequency::Daily => SECONDS_PER_DAY,
            PayoutFrequency::Weekly => SECONDS_PER_DAY * 7,
            PayoutFrequency::Monthly => SECONDS_PER_DAY * 30,
        };
        schedule.next_payout_at += period;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::PayoutSchedule(merchant)),
            &schedule,
        );
        Ok(())
    }

    /// Returns the accumulated token balance for a merchant's payout schedule.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    ///
    /// # Returns
    /// The accumulated balance in base token units, or 0 if no payout schedule exists.
    pub fn get_accumulated_balance(env: Env, merchant: Address) -> i128 {
        env.store()
            .get::<PayoutSchedule>(&DataKey::Merchant(MerchantDataKey::PayoutSchedule(
                merchant,
            )))
            .map(|s: PayoutSchedule| s.accumulated)
            .unwrap_or(0)
    }

    /// Splits a merchant's payouts in `token` across several addresses (#956).
    ///
    /// Once set, every payout of `token` to the merchant (scheduled payouts,
    /// immediate settlements and rolling reserve releases) is transferred to the
    /// recipients in proportion to their shares instead. The last recipient receives
    /// any rounding remainder so the full amount is paid out.
    ///
    /// # Arguments
    /// * `merchant` - The merchant configuring the split (must authorize)
    /// * `token` - The payout token the split applies to
    /// * `recipients` - `(address, share_bps)` pairs; at most 10, each share above zero
    ///
    /// # Errors
    /// * `TooManyRecipients` - more than 10 recipients.
    /// * `InvalidSplitShares` - no recipients, a zero share, or shares that do not sum to 10000.
    ///
    /// # Events
    /// Emits `PayoutSplitSet`.
    pub fn set_payout_split(
        env: Env,
        merchant: Address,
        token: Address,
        recipients: Vec<(Address, u32)>,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if recipients.len() > 10 {
            return Err(Error::Feature(FeatureError::TooManyRecipients));
        }
        let mut total: u64 = 0;
        for (_, share_bps) in recipients.iter() {
            if share_bps == 0 {
                return Err(Error::Feature(FeatureError::InvalidSplitShares));
            }
            total += share_bps as u64;
        }
        if recipients.is_empty() || total != 10_000 {
            return Err(Error::Feature(FeatureError::InvalidSplitShares));
        }
        let key = DataKey::Merchant(MerchantDataKey::PayoutSplit(
            merchant.clone(),
            token.clone(),
        ));
        let recipient_count = recipients.len();
        env.store().set(&key, &recipients);
        (PayoutSplitSet {
            merchant,
            token,
            recipient_count,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns the payout split configured for a merchant's `token` (#956).
    ///
    /// # Returns
    /// `Some(recipients)` as `(address, share_bps)` pairs if a split is set, `None` otherwise.
    pub fn get_payout_split(
        env: Env,
        merchant: Address,
        token: Address,
    ) -> Option<Vec<(Address, u32)>> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::PayoutSplit(
                merchant, token,
            )))
    }

    /// Transfers a merchant payout of `amount` in `token`, applying the merchant's
    /// payout split if one is set (#956).
    fn transfer_merchant_payout(env: &Env, merchant: &Address, token: &Address, amount: i128) {
        let token_client = token::Client::new(env, token);
        let contract_address = env.current_contract_address();
        let split: Option<Vec<(Address, u32)>> =
            env.store()
                .get(&DataKey::Merchant(MerchantDataKey::PayoutSplit(
                    merchant.clone(),
                    token.clone(),
                )));
        let Some(recipients) = split else {
            token_client.transfer(&contract_address, merchant, &amount);
            return;
        };
        let last = recipients.len().saturating_sub(1);
        let mut remaining = amount;
        for (index, (recipient, share_bps)) in recipients.iter().enumerate() {
            let share = if index as u32 == last {
                remaining
            } else {
                amount * share_bps as i128 / 10_000
            };
            remaining -= share;
            token_client.transfer(&contract_address, &recipient, &share);
        }
    }

    /// Holds all payouts for a merchant under review (#963).
    ///
    /// Payments are still accepted. While held, settlements accumulate in the
    /// merchant's payout schedule instead of being transferred (even for an
    /// `Immediate` schedule), `trigger_scheduled_payout` returns `PayoutsHeld`,
    /// forwarding is deferred, and `release_rolling_reserve` returns `PayoutsHeld`
    /// leaving reserve slices in place. Held funds are visible through
    /// `get_accumulated_balance`.
    ///
    /// # Arguments
    /// * `admin` - A multi-sig admin (must authorize)
    /// * `merchant` - The merchant whose payouts are held
    /// * `reason_code` - Caller-defined code recording why the hold was placed
    ///
    /// # Errors
    /// * `Unauthorized` - `admin` is not a multi-sig admin.
    /// * `PayoutScheduleNotFound` - the merchant has no payout schedule to accumulate into.
    /// * `PayoutsAlreadyHeld` - the merchant's payouts are already held.
    ///
    /// # Events
    /// Emits `MerchantPayoutsHeld`.
    pub fn hold_merchant_payouts(
        env: Env,
        admin: Address,
        merchant: Address,
        reason_code: u32,
    ) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        if !env
            .store()
            .has(&DataKey::Merchant(MerchantDataKey::PayoutSchedule(
                merchant.clone(),
            )))
        {
            return Err(Error::Payment(PaymentError::PayoutScheduleNotFound));
        }
        let key = DataKey::Merchant(MerchantDataKey::PayoutHold(merchant.clone()));
        if env.store().has(&key) {
            return Err(Error::FeatureExt(FeatureExtError::PayoutsAlreadyHeld));
        }
        env.store().set(&key, &reason_code);
        (MerchantPayoutsHeld {
            merchant,
            admin,
            reason_code,
        })
        .publish(&env);
        Ok(())
    }

    /// Releases a payout hold placed by `hold_merchant_payouts` (#963).
    ///
    /// Accumulated funds stay in the payout schedule and are paid out by the
    /// normal payout paths afterwards.
    ///
    /// # Arguments
    /// * `admin` - A multi-sig admin (must authorize)
    /// * `merchant` - The merchant whose payouts are released
    ///
    /// # Errors
    /// * `Unauthorized` - `admin` is not a multi-sig admin.
    /// * `PayoutsNotHeld` - the merchant's payouts are not held.
    ///
    /// # Events
    /// Emits `MerchantPayoutsReleased`.
    pub fn release_merchant_payouts(
        env: Env,
        admin: Address,
        merchant: Address,
    ) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        let key = DataKey::Merchant(MerchantDataKey::PayoutHold(merchant.clone()));
        if !env.store().has(&key) {
            return Err(Error::FeatureExt(FeatureExtError::PayoutsNotHeld));
        }
        env.store().remove(&key);
        (MerchantPayoutsReleased { merchant, admin }).publish(&env);
        Ok(())
    }

    /// Returns `true` while a merchant's payouts are held (#963).
    fn payouts_held(env: &Env, merchant: &Address) -> bool {
        env.store()
            .has(&DataKey::Merchant(MerchantDataKey::PayoutHold(
                merchant.clone(),
            )))
    }

    /// Creates the payment record.
    ///
    /// `payer` is the address that funds the payment and `customer` is the
    /// beneficiary the payment is attributed to. They are the same address for
    /// ordinary payments; `create_payment_for` (#771) allows them to differ.
    fn do_create_payment(
        env: &Env,
        payer: Address,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        expiration_duration: u64,
        metadata: String,
    ) -> Result<u64, Error> {
        Self::require_merchant_not_paused(env, &merchant)?;
        Self::require_registered_merchant(env, &merchant)?;
        if !PaymentContract::is_token_allowed(env, &token) {
            return Err(Error::Payment(PaymentError::TokenNotAllowed));
        }

        // Validate currency
        if !PaymentContract::is_valid_currency(&currency) {
            return Err(Error::Basic(BasicError::InvalidCurrency));
        }

        // Validate metadata size
        if metadata.len() > MAX_METADATA_SIZE {
            return Err(Error::Basic(BasicError::MetadataTooLarge));
        }

        // Enforce sanctions/flag checks at creation entry point. The payer and
        // the beneficiary must both be clean (#771).
        if PaymentContract::is_address_flagged(env.clone(), payer.clone())
            && !PaymentContract::is_allowlisted(env, &payer)
        {
            return Err(Error::Basic(BasicError::AddressFlagged));
        }
        if PaymentContract::is_address_flagged(env.clone(), customer.clone())
            && !PaymentContract::is_allowlisted(env, &customer)
        {
            return Err(Error::Basic(BasicError::AddressFlagged));
        }

        // Check rate limits and anti-fraud before processing. Rate and spend
        // limits apply to the address that actually spends the funds (#771).
        PaymentContract::check_rate_limit_internal(env, &payer, amount)?;

        // Check merchant rate limits
        PaymentContract::check_merchant_rate_limit(env, &merchant, amount)?;

        // Check customer spend limit (#217)
        PaymentContract::check_and_update_spend_limit(env, &payer, amount)?;

        let counter: u64 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Counter))
            .unwrap_or(0);
        let payment_id = counter + 1;

        let current_timestamp = env.ledger().timestamp();
        // Issue #672: fall back to per-merchant default when caller passes 0
        let effective_duration = if expiration_duration > 0 {
            expiration_duration
        } else {
            env.store()
                .get(&DataKey::Merchant(MerchantDataKey::DefaultPaymentExpiry(
                    merchant.clone(),
                )))
                .unwrap_or(0)
        };
        let expires_at = if effective_duration > 0 {
            current_timestamp + effective_duration
        } else {
            0
        };

        let payment = Payment {
            id: payment_id,
            customer: customer.clone(),
            payer: payer.clone(),
            merchant: merchant.clone(),
            amount,
            token,
            currency,
            status: PaymentStatus::Pending,
            created_at: current_timestamp,
            expires_at,
            metadata,
            notes: String::from_str(env, ""),
            refunded_amount: 0,
        };

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        env.store()
            .set(&DataKey::Payment(PaymentKey::Counter), &payment_id);
        PaymentContract::record_status_change(
            env,
            payment_id,
            PaymentStatus::Pending,
            customer.clone(),
        );

        // Index by customer
        let customer_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(
                customer.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Payments(customer.clone(), customer_count)),
            &payment_id,
        );
        env.store().set(
            &DataKey::Customer(CustomerDataKey::PaymentCount(customer)),
            &(customer_count + 1),
        );

        // Index by merchant
        let merchant_count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::PaymentCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Payments(merchant.clone(), merchant_count)),
            &payment_id,
        );
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::PaymentCount(merchant.clone())),
            &(merchant_count + 1),
        );

        // Paged merchant payment index (100 entries per page)
        {
            const PAGE_SIZE: u64 = 100;
            let page_num = merchant_count / PAGE_SIZE;
            let mut page: Vec<u64> = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(
                    merchant.clone(),
                    page_num,
                )))
                .unwrap_or_else(|| Vec::new(env));
            page.push_back(payment_id);
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(merchant, page_num)),
                &page,
            );
        }

        // Update global analytics
        let mut analytics: PaymentAnalytics = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
            .unwrap_or(PaymentAnalytics {
                total_payments_created: 0,
                total_payments_completed: 0,
                total_payments_cancelled: 0,
                total_payments_refunded: 0,
                total_volume: 0,
                total_refunded_volume: 0,
                unique_customers: 0,
                unique_merchants: 0,
            });
        analytics.total_payments_created += 1;
        analytics.total_volume += amount;
        if customer_count == 0 {
            analytics.unique_customers += 1;
        }
        if merchant_count == 0 {
            analytics.unique_merchants += 1;
            let global_count: u64 = env
                .store()
                .get(&DataKey::Config(ConfigKey::GlobalMerchantCount))
                .unwrap_or(0);
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::GlobalList(global_count)),
                &payment.merchant.clone(),
            );
            env.store().set(
                &DataKey::Config(ConfigKey::GlobalMerchantCount),
                &(global_count + 1),
            );
        }
        env.store()
            .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);

        // Update merchant analytics
        let mut m_analytics: MerchantAnalytics = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::Analytics(
                payment.merchant.clone(),
            )))
            .unwrap_or(MerchantAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_completed: 0,
                total_cancelled: 0,
                total_refunded: 0,
                total_refunded_volume: 0,
            });
        m_analytics.total_payments += 1;
        m_analytics.total_volume += amount;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Analytics(payment.merchant.clone())),
            &m_analytics,
        );

        // Update customer analytics
        let mut c_analytics: CustomerAnalytics = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::Analytics(
                payment.customer.clone(),
            )))
            .unwrap_or(CustomerAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_refunds: 0,
                avg_transaction_size: 0,
                peak_hour: 0,
                top_merchant: None,
                top_merchant_volume: 0,
                first_payment_at: 0,
                last_payment_at: 0,
            });
        c_analytics.total_payments += 1;
        c_analytics.total_volume += amount;
        c_analytics.avg_transaction_size =
            c_analytics.total_volume / (c_analytics.total_payments as i128);
        if c_analytics.first_payment_at == 0 {
            c_analytics.first_payment_at = current_timestamp;
        }
        c_analytics.last_payment_at = current_timestamp;

        // Track peak hour (UTC hour 0-23)
        let hour = ((current_timestamp / 3600) % 24) as u32;
        let hour_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::HourCount(
                payment.customer.clone(),
                hour,
            )))
            .unwrap_or(0)
            + 1;
        env.store().set(
            &DataKey::Customer(CustomerDataKey::HourCount(payment.customer.clone(), hour)),
            &hour_count,
        );
        let peak_hour_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::HourCount(
                payment.customer.clone(),
                c_analytics.peak_hour,
            )))
            .unwrap_or(0);
        if hour_count > peak_hour_count
            || (hour_count == peak_hour_count && hour == c_analytics.peak_hour)
        {
            c_analytics.peak_hour = hour;
        }

        // Track per-merchant volume and update top merchant
        let prev_merchant_vol: i128 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::MerchantVolume(
                payment.customer.clone(),
                payment.merchant.clone(),
            )))
            .unwrap_or(0);
        if prev_merchant_vol == 0 {
            // New merchant for this customer — add to list
            let m_count: u64 = env
                .store()
                .get(&DataKey::Customer(CustomerDataKey::MerchantCount(
                    payment.customer.clone(),
                )))
                .unwrap_or(0);
            env.store().set(
                &DataKey::Customer(CustomerDataKey::MerchantList(
                    payment.customer.clone(),
                    m_count,
                )),
                &payment.merchant,
            );
            env.store().set(
                &DataKey::Customer(CustomerDataKey::MerchantCount(payment.customer.clone())),
                &(m_count + 1),
            );
        }
        let new_merchant_vol = prev_merchant_vol + amount;
        env.store().set(
            &DataKey::Customer(CustomerDataKey::MerchantVolume(
                payment.customer.clone(),
                payment.merchant.clone(),
            )),
            &new_merchant_vol,
        );
        if new_merchant_vol > c_analytics.top_merchant_volume {
            c_analytics.top_merchant = Some(payment.merchant.clone());
            c_analytics.top_merchant_volume = new_merchant_vol;
        }

        // Track monthly volume (30-day bucket)
        let month_bucket = (current_timestamp / 2_592_000) * 2_592_000;
        let prev_monthly: i128 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::MonthlyVolume(
                payment.customer.clone(),
                month_bucket,
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Customer(CustomerDataKey::MonthlyVolume(
                payment.customer.clone(),
                month_bucket,
            )),
            &(prev_monthly + amount),
        );

        env.store().set(
            &DataKey::Customer(CustomerDataKey::Analytics(payment.customer.clone())),
            &c_analytics,
        );
        PaymentContract::sync_loyalty_tier(env, payment.customer.clone(), c_analytics.total_volume);

        PaymentContract::update_merchant_bucket(
            env,
            payment.merchant.clone(),
            current_timestamp,
            1,
            amount,
            0,
            0,
        );
        PaymentContract::update_platform_daily_bucket(env, current_timestamp, amount, 0, 0);
        // Issue #765: per-merchant daily settlement bucket.
        PaymentContract::update_merchant_daily_settlement(
            env,
            payment.merchant.clone(),
            current_timestamp,
            1,
            amount,
            0,
            0,
        );

        (PaymentCreated {
            payment_id,
            payer: payment.payer.clone(),
            customer: payment.customer,
            merchant: payment.merchant.clone(),
            amount: payment.amount,
        })
        .publish(env);

        // Issue #674: notify registered hooks
        PaymentContract::invoke_payment_hooks(env, PaymentEventType::Created, payment_id);

        Ok(payment_id)
    }

    /// Retrieves a payment by its ID.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to retrieve
    ///
    /// # Returns
    /// The `Payment` record.
    ///
    /// # Panics
    /// Panics if the payment is not found.
    pub fn get_payment(env: &Env, payment_id: u64) -> Payment {
        env.store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .expect("Payment not found")
    }

    /// Used by the refund contract for cross-contract ownership verification (#143).
    /// Returns true if the payment exists, belongs to `customer`, and is Completed.
    pub fn check_payment_customer(env: Env, payment_id: u64, customer: Address) -> bool {
        let payment: Option<Payment> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)));
        match payment {
            Some(p) => p.customer == customer && p.status == PaymentStatus::Completed,
            None => false,
        }
    }

    /// Creates a payment backed by an escrow contract for dispute protection.
    ///
    /// # Arguments
    /// * `customer` - The customer making the payment
    /// * `merchant` - The merchant receiving the payment
    /// * `amount` - The payment amount in base token units
    /// * `token` - The SPL token address for the payment
    /// * `currency` - The fiat currency associated with the payment
    /// * `escrow_contract` - The address of the escrow contract to hold funds
    /// * `release_timestamp` - The timestamp when funds can be released from escrow
    /// * `min_hold_period` - Minimum time funds must remain in escrow
    /// * `metadata` - Arbitrary metadata string for the payment
    /// * `auto_release_on_complete` - Whether to auto-release escrow when payment completes
    ///
    /// # Returns
    /// `Ok((payment_id, escrow_id))` on success, or an error if the underlying payment
    /// creation fails, the escrow contract invocation fails, or the token transfer fails.
    pub fn create_escrowed_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        escrow_contract: Address,
        release_timestamp: u64,
        min_hold_period: u64,
        metadata: String,
        auto_release_on_complete: bool,
    ) -> Result<(u64, u64), Error> {
        Self::create_escrowed_payment_v2(
            env,
            customer,
            merchant,
            amount,
            token,
            currency,
            escrow_contract,
            EscrowedPaymentOptions {
                release_timestamp,
                min_hold_period,
                metadata,
                auto_release_on_complete,
                confirmation_timeout_seconds: None,
            },
        )
    }

    /// Creates an escrow-backed payment with all options in one struct (#905),
    /// so the confirmation timeout is set atomically with creation.
    ///
    /// # Arguments
    /// * `customer`, `merchant`, `amount`, `token`, `currency`, `escrow_contract` -
    ///   as for `create_escrowed_payment`
    /// * `opts` - release timestamp, hold period, metadata, auto-release flag and
    ///   optional confirmation timeout
    ///
    /// # Returns
    /// `Ok((payment_id, escrow_id))`, or the same errors as `create_escrowed_payment`.
    pub fn create_escrowed_payment_v2(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        escrow_contract: Address,
        opts: EscrowedPaymentOptions,
    ) -> Result<(u64, u64), Error> {
        let EscrowedPaymentOptions {
            release_timestamp,
            min_hold_period,
            metadata,
            auto_release_on_complete,
            confirmation_timeout_seconds,
        } = opts;
        Self::require_not_paused(&env, "create_escrowed_payment")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        let payment_id = PaymentContract::create_payment(
            env.clone(),
            customer.clone(),
            merchant.clone(),
            amount,
            token.clone(),
            currency,
            0,
            metadata,
        )?;

        let escrow_id = PaymentContract::invoke_escrow_create(
            &env,
            &escrow_contract,
            &customer,
            &merchant,
            amount,
            &token,
            release_timestamp,
            min_hold_period,
        )?;

        let bridge = EscrowedPayment {
            payment_id,
            escrow_id,
            escrow_contract: escrow_contract.clone(),
            auto_release_on_complete,
            confirmation_timeout_seconds,
            created_at: env.ledger().timestamp(),
        };
        env.store().set(
            &DataKey::State(StateDataKey::EscrowedPayment(payment_id)),
            &bridge,
        );

        // Custody is already shifted to the escrow contract by `invoke_escrow_create`
        // above, which transfers `amount` from `customer` as part of creating the escrow.

        (EscrowedPaymentCreated {
            payment_id,
            escrow_id,
            escrow_contract,
        })
        .publish(&env);

        Ok((payment_id, escrow_id))
    }

    /// Completes an escrowed payment by releasing funds from the escrow contract.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing the completion (must be in the multisig admin list)
    /// * `payment_id` - The ID of the escrowed payment to complete
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the payment is not
    /// found, is not in Pending status, has an unresolved dispute, or the escrow release fails.
    pub fn complete_escrowed_payment(
        env: Env,
        admin: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "complete_escrowed_payment")?;
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let bridge = PaymentContract::get_escrowed_payment(env.clone(), payment_id)?;
        let mut payment = PaymentContract::get_payment(&env, payment_id);
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        Self::require_merchant_not_paused(&env, &payment.merchant)?;
        PaymentContract::require_no_unresolved_escrowed_payment_dispute(&env, payment_id)?;

        // Released as this contract's own identity (not the human `admin`),
        // so the escrow contract can recognize it as a registered trusted
        // bridge and allow an immediate release. See
        // EscrowContract::add_trusted_bridge / is_trusted_bridge.
        let escrow_client = EscrowContractClient::new(&env, &bridge.escrow_contract);
        if escrow_client
            .try_release_escrow(
                &env.current_contract_address(),
                &bridge.escrow_id,
                &bridge.auto_release_on_complete,
            )
            .is_err()
        {
            return Err(Error::Feature(FeatureError::EscrowBridgeFailed));
        }

        payment.status = PaymentStatus::Completed;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(&env, payment_id, PaymentStatus::Completed, admin);

        (EscrowedPaymentCompleted {
            payment_id,
            escrow_id: bridge.escrow_id,
        })
        .publish(&env);
        Ok(())
    }

    /// Sets the confirmation timeout for an escrowed payment, after which
    /// `auto_complete_escrowed_payment` may release the escrow.
    ///
    /// # Arguments
    /// * `customer` - The payment's customer (must authorize)
    /// * `payment_id` - The ID of the escrowed payment
    /// * `timeout_seconds` - Seconds after escrow creation before auto-completion is allowed
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, the caller is
    /// not the customer, or the payment is no longer Pending.
    pub fn set_escrow_confirm_timeout(
        env: Env,
        customer: Address,
        payment_id: u64,
        timeout_seconds: u64,
    ) -> Result<(), Error> {
        customer.require_auth();
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }
        let mut bridge = PaymentContract::get_escrowed_payment(env.clone(), payment_id)?;
        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        bridge.confirmation_timeout_seconds = Some(timeout_seconds);
        env.store().set(
            &DataKey::State(StateDataKey::EscrowedPayment(payment_id)),
            &bridge,
        );
        Ok(())
    }

    /// Auto-completes an escrowed payment after the confirmation timeout has passed.
    /// Anyone can call this function if the timeout has expired and no dispute is open.
    ///
    /// # Arguments
    /// * `caller` - Any address that wants to trigger the auto-completion (must authorize)
    /// * `payment_id` - The ID of the escrowed payment to auto-complete
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if:
    /// - The payment is not found or not in Pending status
    /// - No confirmation timeout was set for this payment
    /// - The timeout has not yet expired
    /// - There is an unresolved dispute
    /// - The escrow release fails
    pub fn auto_complete_escrowed_payment(
        env: Env,
        caller: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "auto_complete_escrowed_payment")?;
        caller.require_auth();

        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let bridge = PaymentContract::get_escrowed_payment(env.clone(), payment_id)?;
        let mut payment = PaymentContract::get_payment(&env, payment_id);

        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        Self::require_merchant_not_paused(&env, &payment.merchant)?;
        PaymentContract::require_no_unresolved_escrowed_payment_dispute(&env, payment_id)?;

        // Check if confirmation timeout was set
        let timeout_seconds = bridge
            .confirmation_timeout_seconds
            .ok_or(Error::Feature(FeatureError::NoConfirmationTimeout))?;

        // Check if timeout has passed
        let current_time = env.ledger().timestamp();
        let timeout_deadline = bridge.created_at + timeout_seconds;

        if current_time < timeout_deadline {
            return Err(Error::Feature(FeatureError::ConfirmationTimeoutNotExpired));
        }

        // Release the escrow using the contract's identity (as a trusted bridge)
        let escrow_client = EscrowContractClient::new(&env, &bridge.escrow_contract);
        if escrow_client
            .try_release_escrow(
                &env.current_contract_address(),
                &bridge.escrow_id,
                &bridge.auto_release_on_complete,
            )
            .is_err()
        {
            return Err(Error::Feature(FeatureError::EscrowBridgeFailed));
        }

        payment.status = PaymentStatus::Completed;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(
            &env,
            payment_id,
            PaymentStatus::Completed,
            caller.clone(),
        );

        (EscrowedPaymentCompleted {
            payment_id,
            escrow_id: bridge.escrow_id,
        })
        .publish(&env);
        Ok(())
    }

    /// Cancels an escrowed payment and refunds the escrowed funds to the customer.
    ///
    /// # Arguments
    /// * `caller` - The customer or merchant who authorized this payment (must authorize)
    /// * `payment_id` - The ID of the escrowed payment to cancel
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, is not in Pending
    /// status, the caller is not the customer or merchant, has an unresolved dispute,
    /// or the escrow refund fails.
    pub fn cancel_escrowed_payment(
        env: Env,
        caller: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "cancel_escrowed_payment")?;
        caller.require_auth();
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let bridge = PaymentContract::get_escrowed_payment(env.clone(), payment_id)?;
        let mut payment = PaymentContract::get_payment(&env, payment_id);
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        if payment.customer != caller && payment.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        PaymentContract::require_no_unresolved_escrowed_payment_dispute(&env, payment_id)?;

        let escrow_client = EscrowContractClient::new(&env, &bridge.escrow_contract);
        if escrow_client
            .try_refund_escrow(&caller, &bridge.escrow_id)
            .is_err()
        {
            return Err(Error::Feature(FeatureError::EscrowBridgeFailed));
        }

        payment.status = PaymentStatus::Cancelled;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(&env, payment_id, PaymentStatus::Cancelled, caller);

        (EscrowedPaymentCancelled {
            payment_id,
            escrow_id: bridge.escrow_id,
        })
        .publish(&env);
        Ok(())
    }

    /// Raises a dispute on an escrowed payment, freezing the escrow funds.
    ///
    /// # Arguments
    /// * `caller` - The customer or merchant raising the dispute (must authorize)
    /// * `payment_id` - The ID of the escrowed payment to dispute
    /// * `reason` - A text description of the dispute reason
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, is not in Pending
    /// status, the caller is not the customer or merchant, there is already an unresolved
    /// dispute, or the escrow dispute invocation fails.
    pub fn dispute_escrowed_payment(
        env: Env,
        caller: Address,
        payment_id: u64,
        reason: String,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "dispute_escrowed_payment")?;
        caller.require_auth();
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let bridge = PaymentContract::get_escrowed_payment(env.clone(), payment_id)?;
        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        if payment.customer != caller && payment.merchant != caller {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if let Some(dispute) =
            PaymentContract::get_escrowed_payment_dispute(env.clone(), payment_id)
        {
            if !dispute.resolved {
                return Err(Error::Payment(PaymentError::AlreadyProcessed));
            }
        }

        let escrow_client = EscrowContractClient::new(&env, &bridge.escrow_contract);
        if escrow_client
            .try_dispute_escrow(&caller, &bridge.escrow_id)
            .is_err()
        {
            return Err(Error::Feature(FeatureError::EscrowBridgeFailed));
        }

        let dispute = EscrowedPaymentDispute {
            payment_id,
            raised_by: caller.clone(),
            reason,
            raised_at: env.ledger().timestamp(),
            resolved: false,
            resolved_at: None,
            favor_customer: None,
        };
        env.store().set(
            &DataKey::State(StateDataKey::EscrowedPaymentDispute(payment_id)),
            &dispute,
        );

        (EscrowedPaymentDisputed {
            payment_id,
            raised_by: caller,
        })
        .publish(&env);
        Ok(())
    }

    /// Resolves an escrowed payment dispute by ruling in favor of the customer or merchant.
    ///
    /// # Arguments
    /// * `admin` - The admin resolving the dispute (must be in the multisig admin list)
    /// * `payment_id` - The ID of the escrowed payment with the dispute
    /// * `favor_customer` - If true, funds are returned to the customer; otherwise, released to merchant
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the payment is not
    /// found, the dispute is already resolved, the payment is not in Pending status,
    /// or the escrow resolution fails.
    pub fn resolve_escrowed_payment_dispute(
        env: Env,
        admin: Address,
        payment_id: u64,
        favor_customer: bool,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let bridge = PaymentContract::get_escrowed_payment(env.clone(), payment_id)?;
        let mut dispute = PaymentContract::get_escrowed_payment_dispute(env.clone(), payment_id)
            .ok_or(Error::Payment(PaymentError::InvalidStatus))?;
        if dispute.resolved {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        let mut payment = PaymentContract::get_payment(&env, payment_id);
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        Self::require_merchant_not_paused(&env, &payment.merchant)?;

        let release_to_merchant = !favor_customer;
        let escrow_client = EscrowContractClient::new(&env, &bridge.escrow_contract);
        if escrow_client
            .try_resolve_dispute(&admin, &bridge.escrow_id, &release_to_merchant)
            .is_err()
        {
            return Err(Error::Feature(FeatureError::EscrowBridgeFailed));
        }

        if favor_customer {
            payment.status = PaymentStatus::Refunded;
            payment.refunded_amount = payment.amount;
        } else {
            payment.status = PaymentStatus::Completed;
        }
        dispute.resolved = true;
        dispute.resolved_at = Some(env.ledger().timestamp());
        dispute.favor_customer = Some(favor_customer);

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(
            &env,
            payment_id,
            payment.status.clone(),
            admin.clone(),
        );
        env.store().set(
            &DataKey::State(StateDataKey::EscrowedPaymentDispute(payment_id)),
            &dispute,
        );

        if favor_customer {
            let mut analytics: PaymentAnalytics = env
                .store()
                .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
                .unwrap_or(PaymentAnalytics {
                    total_payments_created: 0,
                    total_payments_completed: 0,
                    total_payments_cancelled: 0,
                    total_payments_refunded: 0,
                    total_volume: 0,
                    total_refunded_volume: 0,
                    unique_customers: 0,
                    unique_merchants: 0,
                });
            analytics.total_payments_refunded += 1;
            analytics.total_refunded_volume += payment.amount;
            env.store()
                .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);

            let mut m_analytics: MerchantAnalytics = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::Analytics(
                    payment.merchant.clone(),
                )))
                .unwrap_or(MerchantAnalytics {
                    total_payments: 0,
                    total_volume: 0,
                    total_completed: 0,
                    total_cancelled: 0,
                    total_refunded: 0,
                    total_refunded_volume: 0,
                });
            m_analytics.total_refunded += 1;
            m_analytics.total_refunded_volume += payment.amount;
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::Analytics(payment.merchant.clone())),
                &m_analytics,
            );

            let mut c_analytics: CustomerAnalytics = env
                .store()
                .get(&DataKey::Customer(CustomerDataKey::Analytics(
                    payment.customer.clone(),
                )))
                .unwrap_or(PaymentContract::default_customer_analytics());
            c_analytics.total_refunds += payment.amount;
            env.store().set(
                &DataKey::Customer(CustomerDataKey::Analytics(payment.customer.clone())),
                &c_analytics,
            );

            let now = env.ledger().timestamp();
            PaymentContract::update_merchant_bucket(
                &env,
                payment.merchant.clone(),
                now,
                0,
                0,
                payment.amount,
                0,
            );
            PaymentContract::update_platform_daily_bucket(&env, now, 0, payment.amount, 0);
        }

        (PaymentDisputeResolved {
            payment_id,
            favor_customer,
        })
        .publish(&env);
        Ok(())
    }

    /// Retrieves the escrowed payment bridge record for a given payment.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to look up
    ///
    /// # Returns
    /// `Ok(EscrowedPayment)` on success, or an error if the escrow mapping is not found.
    pub fn get_escrowed_payment(env: Env, payment_id: u64) -> Result<EscrowedPayment, Error> {
        env.store()
            .get(&DataKey::State(StateDataKey::EscrowedPayment(payment_id)))
            .ok_or(Error::Feature(FeatureError::EscrowMappingNotFound))
    }

    /// Retrieves the dispute record for an escrowed payment, if one exists.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to check for disputes
    ///
    /// # Returns
    /// `Some(EscrowedPaymentDispute)` if a dispute record exists, or `None` otherwise.
    pub fn get_escrowed_payment_dispute(
        env: Env,
        payment_id: u64,
    ) -> Option<EscrowedPaymentDispute> {
        env.store()
            .get(&DataKey::State(StateDataKey::EscrowedPaymentDispute(
                payment_id,
            )))
    }

    fn require_no_unresolved_escrowed_payment_dispute(
        env: &Env,
        payment_id: u64,
    ) -> Result<(), Error> {
        if let Some(dispute) = env.store().get::<EscrowedPaymentDispute>(&DataKey::State(
            StateDataKey::EscrowedPaymentDispute(payment_id),
        )) {
            if !dispute.resolved {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
        }
        Ok(())
    }

    /// Updates the notes field on a payment.
    ///
    /// # Arguments
    /// * `merchant` - The merchant who owns the payment (must authorize)
    /// * `payment_id` - The ID of the payment to update
    /// * `notes` - The new notes text to set on the payment
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the notes are too large, the payment is not
    /// found, or the caller is not the payment's merchant.
    pub fn update_payment_notes(
        env: Env,
        merchant: Address,
        payment_id: u64,
        notes: String,
    ) -> Result<(), Error> {
        merchant.require_auth();

        // Validate notes size
        if notes.len() > MAX_NOTES_SIZE {
            return Err(Error::Basic(BasicError::NotesTooLarge));
        }

        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let mut payment = PaymentContract::get_payment(&env, payment_id);

        // Verify caller is the merchant
        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Update notes
        payment.notes = notes;

        // Save updated payment
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);

        Ok(())
    }

    /// Checks whether a payment has expired based on its expiration timestamp.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to check
    ///
    /// # Returns
    /// `true` if the payment exists, has a non-zero expiration, and the current time
    /// exceeds the expiration; `false` otherwise.
    pub fn is_payment_expired(env: &Env, payment_id: u64) -> bool {
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return false;
        }
        let payment = PaymentContract::get_payment(env, payment_id);
        payment.expires_at > 0 && env.ledger().timestamp() > payment.expires_at
    }

    /// Expires a payment that has passed its expiration time, refunding the customer.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to expire
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, is not in Pending
    /// status, has no expiration set, or has not yet expired.
    pub fn expire_payment(env: Env, payment_id: u64) -> Result<(), Error> {
        // Retrieve payment from storage
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }
        let mut payment = PaymentContract::get_payment(&env, payment_id);

        // Check payment status allows expiry (only allow Pending)
        match payment.status {
            PaymentStatus::Pending => {
                // Allow expiry
            }
            PaymentStatus::Refunded | PaymentStatus::PartialRefunded | PaymentStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
            PaymentStatus::Completed => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
        }

        // Check payment has expiration set
        if payment.expires_at == 0 {
            return Err(Error::Payment(PaymentError::NoExpiration));
        }

        // Check current time is past expires_at
        if env.ledger().timestamp() <= payment.expires_at {
            return Err(Error::Payment(PaymentError::NotExpired));
        }

        // Refund only what was actually deposited for this payment (installments),
        // not the contract's shared pooled balance.
        let deposited = PaymentContract::get_payment_deposited_amount(&env, payment_id);
        let token_client = token::Client::new(&env, &payment.token);
        let contract_address = env.current_contract_address();
        let contract_balance = token_client.balance(&contract_address);
        let refund_amount = if deposited <= contract_balance {
            deposited
        } else {
            contract_balance
        };

        if refund_amount > 0 {
            // #771: expiry returns go to the payer, which may be a third party
            // paying on behalf of the customer.
            token_client.transfer(&contract_address, &payment.payer, &refund_amount);
        }

        // Return any escrowed tip (#675)
        PaymentContract::return_tip(&env, &payment);

        // Update payment status to Cancelled
        payment.status = PaymentStatus::Cancelled;
        PaymentContract::restore_spend_limit(&env, &payment);

        // Store updated payment back to storage
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        // Expiry is permissionless, so the contract itself is the recorded actor.
        PaymentContract::record_status_change(
            &env,
            payment_id,
            PaymentStatus::Cancelled,
            env.current_contract_address(),
        );

        // Emit PaymentExpired event with refund info
        (PaymentExpired {
            payment_id,
            payer: payment.payer.clone(),
            customer: payment.customer,
            refunded_amount: refund_amount,
            expired_at: env.ledger().timestamp(),
        })
        .publish(&env);

        Ok(())
    }

    /// Completes a pending payment, transferring funds from the customer to the merchant.
    ///
    /// If the payment exceeds the large payment threshold, a multisig proposal is
    /// automatically created instead of completing immediately.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing the completion (must be in the multisig admin list)
    /// * `payment_id` - The ID of the payment to complete
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the payment is not
    /// found, is not in Pending status, is expired, or the multisig threshold is not met.
    /// Returns `ProposalError::RequiresMultiSig` if a multisig proposal was auto-created.
    pub fn complete_payment(env: Env, admin: Address, payment_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "complete_payment")?;
        admin.require_auth();

        // Verify caller is in the multisig admin list
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if payment requires multi-sig approval
        let payment = PaymentContract::get_payment(&env, payment_id);
        let threshold = PaymentContract::get_large_payment_threshold(env.clone());

        if threshold > 0 && payment.amount > threshold {
            // Check if there's already a proposal for this payment
            if env
                .store()
                .get::<LargePaymentProposal>(&DataKey::State(StateDataKey::LargePaymentProposal(
                    payment_id,
                )))
                .is_some()
            {
                return Err(Error::Proposal(ProposalError::RequiresMultiSig));
            }

            // Auto-create proposal for large payment
            let now = env.ledger().timestamp();
            let expires_at = now + config.proposal_ttl;

            let mut approvals = Vec::new(&env);
            approvals.push_back(admin.clone());

            let proposal = LargePaymentProposal {
                payment_id,
                approvals,
                required: config.required_signatures,
                proposed_at: now,
                expires_at,
                executed: false,
            };

            env.store().set(
                &DataKey::State(StateDataKey::LargePaymentProposal(payment_id)),
                &proposal,
            );

            (LargePaymentProposed {
                payment_id,
                proposer: admin,
                required_approvals: config.required_signatures,
                expires_at,
            })
            .publish(&env);

            return Err(Error::Proposal(ProposalError::RequiresMultiSig));
        }

        PaymentContract::do_complete_payment(&env, payment_id, admin)
    }

    fn do_complete_payment(env: &Env, payment_id: u64, actor: Address) -> Result<(), Error> {
        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let mut payment = PaymentContract::get_payment(env, payment_id);

        // Before updating status, check if payment is expired
        if PaymentContract::is_payment_expired(env, payment_id) {
            return Err(Error::Payment(PaymentError::Expired));
        }

        match payment.status {
            PaymentStatus::Pending => {
                payment.status = PaymentStatus::Completed;
            }
            PaymentStatus::Completed => {
                return Err(Error::Payment(PaymentError::AlreadyProcessed));
            }
            PaymentStatus::Refunded | PaymentStatus::PartialRefunded => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
            PaymentStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
        }

        // Subtract any loyalty-point discount redeemed against this payment (#490)
        let discount: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Discount(payment_id)))
            .unwrap_or(0);
        let charge_amount = if discount > 0 {
            env.store()
                .remove(&DataKey::Payment(PaymentKey::Discount(payment_id)));
            let capped_discount = if discount > payment.amount {
                payment.amount
            } else {
                discount
            };
            payment.amount - capped_discount
        } else {
            payment.amount
        };

        // Deduct platform fee (if configured) and get net amount for merchant.
        // #771: the fee is drawn from the payer, which may be a third party.
        let (net_amount, fee_amount) = PaymentContract::deduct_fee(
            env,
            payment_id,
            charge_amount,
            payment.merchant.clone(),
            &payment.token,
            &payment.payer,
            payment.currency.clone(),
        );

        // Issue #765: record the platform fee against the merchant's daily
        // settlement bucket for the day the payment settles on.
        PaymentContract::update_merchant_daily_settlement(
            env,
            payment.merchant.clone(),
            env.ledger().timestamp(),
            0,
            0,
            fee_amount,
            0,
        );

        // The tip (#675) is already escrowed in the contract and is fee-exempt:
        // it is added to the merchant's settlement after fees are computed.
        let tip = PaymentContract::get_tip(env, payment_id);

        // Check finality delay config (#219)
        let finality: Option<FinalityConfig> =
            env.store().get(&DataKey::Config(ConfigKey::FinalityConfig));
        if let Some(ref fc) = finality {
            if fc.active && payment.amount >= fc.min_amount_threshold {
                // Referral commission (#961) comes out of the merchant's share.
                let referral_commission = PaymentContract::pay_referral_commission(
                    env,
                    payment_id,
                    &payment.merchant,
                    &payment.token,
                    net_amount,
                );
                // Hold funds — create PendingSettlement instead of transferring
                let release_at = env.ledger().timestamp() + fc.delay_seconds;
                let settlement = PendingSettlement {
                    payment_id,
                    merchant: payment.merchant.clone(),
                    amount: net_amount - referral_commission + tip,
                    token: payment.token.clone(),
                    release_at,
                };
                env.store().set(
                    &DataKey::Payment(PaymentKey::PendingSettlement(payment_id)),
                    &settlement,
                );
                let idx: u64 = env
                    .store()
                    .get(&DataKey::Merchant(MerchantDataKey::PendingSettlementCount(
                        payment.merchant.clone(),
                    )))
                    .unwrap_or(0);
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::PendingSettlementIndex(
                        payment.merchant.clone(),
                        idx,
                    )),
                    &payment_id,
                );
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::PendingSettlementCount(
                        payment.merchant.clone(),
                    )),
                    &(idx + 1),
                );
                env.store()
                    .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
                PaymentContract::record_status_change(
                    env,
                    payment_id,
                    PaymentStatus::Completed,
                    actor,
                );
                if tip > 0 {
                    (PaymentTipSettled {
                        payment_id,
                        merchant: payment.merchant.clone(),
                        tip_amount: tip,
                    })
                    .publish(env);
                }
                PaymentContract::update_merchant_fee_record_post_completion(
                    env,
                    payment.merchant.clone(),
                    payment.amount,
                    fee_amount,
                );
                let mut analytics: PaymentAnalytics = env
                    .store()
                    .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
                    .unwrap_or(PaymentAnalytics {
                        total_payments_created: 0,
                        total_payments_completed: 0,
                        total_payments_cancelled: 0,
                        total_payments_refunded: 0,
                        total_volume: 0,
                        total_refunded_volume: 0,
                        unique_customers: 0,
                        unique_merchants: 0,
                    });
                analytics.total_payments_completed += 1;
                env.store()
                    .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);
                (PaymentCompleted {
                    payment_id,
                    merchant: payment.merchant.clone(),
                    amount: payment.amount,
                })
                .publish(env);
                // Issue #674
                PaymentContract::invoke_payment_hooks(env, PaymentEventType::Completed, payment_id);
                return Ok(());
            }
        }

        // Carve out the portion (if any) that an active auto-escrow rule will route
        // to the escrow contract, so the merchant is only paid what remains. The
        // carved-out amount is transferred to escrow later by `trigger_auto_escrow`.
        let escrow_carveout = PaymentContract::get_auto_escrow_carveout(env, &payment);
        let merchant_amount = net_amount - escrow_carveout;

        // Pull merchant proceeds into the contract, then honor payout schedule.
        let token_client = token::Client::new(env, &payment.token);
        let contract_address = env.current_contract_address();

        // Issue #900: payments created from partially paid requests are already
        // funded by the payers' transfers into the contract.
        let prefunded = env
            .store()
            .get::<bool>(&DataKey::Payment(PaymentKey::Prefunded(payment_id)))
            .unwrap_or(false);
        if !prefunded {
            token_client.transfer_from(
                &contract_address,
                &payment.payer,
                &contract_address,
                &merchant_amount,
            );
        }

        // Referral commission (#961) comes out of the merchant's share.
        let referral_commission = PaymentContract::pay_referral_commission(
            env,
            payment_id,
            &payment.merchant,
            &payment.token,
            merchant_amount,
        );
        let merchant_net = merchant_amount - referral_commission;

        let reserve_held = PaymentContract::settle_or_accumulate(
            env,
            payment.merchant.clone(),
            payment.token.clone(),
            merchant_net + tip,
        )?;
        if tip > 0 {
            (PaymentTipSettled {
                payment_id,
                merchant: payment.merchant.clone(),
                tip_amount: tip,
            })
            .publish(env);
        }

        // Forwarding only applies when funds were paid out immediately.
        let payout_deferred = Self::payouts_held(env, &payment.merchant)
            || env
                .store()
                .get::<PayoutSchedule>(&DataKey::Merchant(MerchantDataKey::PayoutSchedule(
                    payment.merchant.clone(),
                )))
                .map(|schedule: PayoutSchedule| {
                    schedule.token == payment.token
                        && schedule.frequency != PayoutFrequency::Immediate
                })
                .unwrap_or(false);

        // Check if merchant has an active payment forward config
        if !payout_deferred {
            if let Ok(forward_config) =
                PaymentContract::get_forward_config(env.clone(), payment.merchant.clone())
            {
                if forward_config.active {
                    // Calculate the forward amount based on forward_bps, on
                    // the proceeds actually paid out after the rolling reserve (#901).
                    let paid_out = (merchant_net - reserve_held).max(0);
                    let forward_amount = (paid_out * (forward_config.forward_bps as i128)) / 10000;

                    // Transfer the forward amount from merchant to forward_to address
                    if forward_amount > 0 {
                        token_client.transfer(
                            &payment.merchant,
                            &forward_config.forward_to,
                            &forward_amount,
                        );

                        (PaymentForwarded {
                            payment_id,
                            merchant: payment.merchant.clone(),
                            forward_to: forward_config.forward_to,
                            forward_amount,
                        })
                        .publish(env);
                    }
                }
            }
        }

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(env, payment_id, PaymentStatus::Completed, actor);
        PaymentContract::update_merchant_fee_record_post_completion(
            env,
            payment.merchant.clone(),
            payment.amount,
            fee_amount,
        );

        // Update analytics
        let mut analytics: PaymentAnalytics = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
            .unwrap_or(PaymentAnalytics {
                total_payments_created: 0,
                total_payments_completed: 0,
                total_payments_cancelled: 0,
                total_payments_refunded: 0,
                total_volume: 0,
                total_refunded_volume: 0,
                unique_customers: 0,
                unique_merchants: 0,
            });
        analytics.total_payments_completed += 1;
        env.store()
            .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);
        let mut m_analytics: MerchantAnalytics = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::Analytics(
                payment.merchant.clone(),
            )))
            .unwrap_or(MerchantAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_completed: 0,
                total_cancelled: 0,
                total_refunded: 0,
                total_refunded_volume: 0,
            });
        m_analytics.total_completed += 1;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Analytics(payment.merchant.clone())),
            &m_analytics,
        );
        (PaymentCompleted {
            payment_id,
            merchant: payment.merchant.clone(),
            amount: payment.amount,
        })
        .publish(env);

        // Issue #674
        PaymentContract::invoke_payment_hooks(env, PaymentEventType::Completed, payment_id);

        // Accrue loyalty points for completed payments if loyalty is configured.
        PaymentContract::maybe_accrue_loyalty_points(env, payment.customer.clone(), payment.amount);

        // Accrue fee rebate for merchant if rebate programme is active
        PaymentContract::maybe_accrue_fee_rebate(
            env,
            payment.merchant.clone(),
            payment.amount,
            fee_amount,
        );

        // Attempt to trigger auto-escrow if a rule exists
        // Ignore errors - if there's no rule, payment is below minimum, or already triggered,
        // we just skip the auto-escrow (the payment completion still succeeds)
        let _ = PaymentContract::trigger_auto_escrow(env, payment_id);
        let now = env.ledger().timestamp();
        PaymentContract::update_merchant_bucket(env, payment.merchant.clone(), now, 0, 0, 0, 0);
        PaymentContract::update_platform_daily_bucket(env, now, 0, 0, 0);

        Ok(())
    }

    /// Configures automatic payment forwarding for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant setting up forwarding (must authorize)
    /// * `forward_to` - The address to forward a portion of payments to
    /// * `forward_bps` - The percentage to forward in basis points (1-10000)
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the forward_bps is invalid, a forwarding loop
    /// is detected, or the contract is paused.
    pub fn set_payment_forward(
        env: Env,
        merchant: Address,
        forward_to: Address,
        forward_bps: u32,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_payment_forward")?;
        merchant.require_auth();

        // Validate forward_bps: must be between 1 and 10000
        if Self::validate_bps(forward_bps).is_err() {
            return Err(Error::Feature(FeatureError::InvalidForwardBps));
        }

        // Get configured max depth (default 5)
        let max_depth: u32 = env
            .store()
            .get(&DataKey::Config(ConfigKey::MaxForwardDepth))
            .unwrap_or(5);

        // Detect cycles and enforce depth limit by walking the forward chain
        {
            let mut current = forward_to.clone();
            for _depth in 0..max_depth {
                if current == merchant {
                    return Err(Error::Feature(FeatureError::ForwardLoop));
                }
                match env.store().get::<PaymentForwardConfig>(&DataKey::Feature(
                    FeatureKey::PaymentForwardConfig(current.clone()),
                )) {
                    Some(next) => current = next.forward_to,
                    None => break,
                }
            }
            // If we exhausted max_depth iterations, the chain is too long
            if env
                .store()
                .has(&DataKey::Feature(FeatureKey::PaymentForwardConfig(
                    current.clone(),
                )))
            {
                return Err(Error::Feature(FeatureError::ForwardLoop));
            }
        }

        // Create and store the forward config
        let config = PaymentForwardConfig {
            merchant: merchant.clone(),
            forward_to: forward_to.clone(),
            forward_bps,
            active: true,
        };

        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentForwardConfig(merchant.clone())),
            &config,
        );

        (PaymentForwardConfigSet {
            merchant: merchant.clone(),
            forward_to,
            forward_bps,
        })
        .publish(&env);

        Ok(())
    }

    /// Removes the payment forwarding configuration for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant removing forwarding (must authorize)
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if no forwarding config exists or the contract is paused.
    pub fn remove_payment_forward(env: Env, merchant: Address) -> Result<(), Error> {
        Self::require_not_paused(&env, "remove_payment_forward")?;
        merchant.require_auth();

        // Check if the forward config exists
        if !env
            .store()
            .has(&DataKey::Feature(FeatureKey::PaymentForwardConfig(
                merchant.clone(),
            )))
        {
            return Err(Error::Feature(FeatureError::ForwardConfigNotFound));
        }

        // Remove the forward config
        env.store()
            .remove(&DataKey::Feature(FeatureKey::PaymentForwardConfig(
                merchant.clone(),
            )));

        (PaymentForwardConfigRemoved {
            merchant: merchant.clone(),
        })
        .publish(&env);

        Ok(())
    }

    /// Retrieves the payment forwarding configuration for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    ///
    /// # Returns
    /// `Ok(PaymentForwardConfig)` if configured, or an error if no config is found.
    pub fn get_forward_config(env: Env, merchant: Address) -> Result<PaymentForwardConfig, Error> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::PaymentForwardConfig(
                merchant,
            )))
            .ok_or(Error::Feature(FeatureError::ForwardConfigNotFound))
    }

    /// Configures the merchant's referral programme (#961).
    ///
    /// Payments created with `create_payment_with_referrer` within `duration_seconds`
    /// of the customer's first referral pay `commission_bps` of the merchant's share
    /// to that referrer when they complete.
    ///
    /// # Arguments
    /// * `merchant` - The merchant configuring the programme (must authorize)
    /// * `commission_bps` - Commission in basis points (`1` to `10000`)
    /// * `duration_seconds` - Window after a customer's first referral (must be positive)
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if `commission_bps` is out of range
    /// (`InvalidBps`), `duration_seconds` is zero (`InvalidInterval`), or the contract is paused.
    ///
    /// # Events
    /// None.
    pub fn set_referral_program(
        env: Env,
        merchant: Address,
        commission_bps: u32,
        duration_seconds: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_referral_program")?;
        merchant.require_auth();
        Self::validate_bps(commission_bps)?;
        if duration_seconds == 0 {
            return Err(Error::Basic(BasicError::InvalidInterval));
        }
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::ReferralProgram(merchant)),
            &ReferralProgram {
                commission_bps,
                duration_seconds,
            },
        );
        Ok(())
    }

    /// Creates a payment attributed to a referrer (#961).
    ///
    /// The first referral a customer brings to a merchant is recorded and starts the
    /// merchant's programme window. Payments created within that window carry the
    /// referrer and the commission rate in effect at creation; later referrers passed
    /// for the same customer are ignored. Commission is paid when the payment completes.
    ///
    /// # Arguments
    /// * `customer` - The customer making the payment (must authorize)
    /// * `merchant` - The merchant receiving the payment
    /// * `amount` - The payment amount in base token units
    /// * `token` - The token for the payment
    /// * `currency` - The fiat currency associated with the payment
    /// * `expiration_duration` - Seconds until the payment expires (0 for no expiration)
    /// * `metadata` - Arbitrary metadata string for the payment
    /// * `referrer` - The address credited with the referral; must differ from `customer`
    ///   and `merchant`
    ///
    /// # Returns
    /// `Ok(payment_id)` on success, or an error if the merchant has no referral programme
    /// (`ReferralProgramNotFound`), the referrer is the customer or merchant
    /// (`InvalidReferrer`), or any error `create_payment` returns.
    pub fn create_payment_with_referrer(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        expiration_duration: u64,
        metadata: String,
        referrer: Address,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_payment")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        customer.require_auth();

        let program: ReferralProgram = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::ReferralProgram(
                merchant.clone(),
            )))
            .ok_or(Error::FeatureExt(FeatureExtError::ReferralProgramNotFound))?;
        if referrer == customer || referrer == merchant {
            return Err(Error::FeatureExt(FeatureExtError::InvalidReferrer));
        }

        let payment_id = PaymentContract::do_create_payment(
            &env,
            customer.clone(),
            customer.clone(),
            merchant.clone(),
            amount,
            token,
            currency,
            expiration_duration,
            metadata,
        )?;

        let now = env.ledger().timestamp();
        let key = DataKey::Merchant(MerchantDataKey::CustomerReferral(merchant, customer));
        let first_referral: CustomerReferral = match env.store().get(&key) {
            Some(existing) => existing,
            None => {
                let first = CustomerReferral {
                    referrer,
                    started_at: now,
                };
                env.store().set(&key, &first);
                first
            }
        };
        if now
            <= first_referral
                .started_at
                .saturating_add(program.duration_seconds)
        {
            env.store().set(
                &DataKey::Payment(PaymentKey::Referral(payment_id)),
                &PaymentReferral {
                    referrer: first_referral.referrer,
                    commission_bps: program.commission_bps,
                },
            );
        }

        Ok(payment_id)
    }

    /// Pays the referral commission owed on a completing payment (#961).
    ///
    /// The commission is `base * commission_bps / 10000`, taken from funds the contract
    /// already holds for the merchant. Returns the amount paid (`0` if the payment has
    /// no referrer or the commission rounds to zero).
    fn pay_referral_commission(
        env: &Env,
        payment_id: u64,
        merchant: &Address,
        token: &Address,
        base: i128,
    ) -> i128 {
        let referral: Option<PaymentReferral> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Referral(payment_id)));
        let Some(referral) = referral else {
            return 0;
        };
        let commission = base * (referral.commission_bps as i128) / 10000;
        if commission <= 0 {
            return 0;
        }
        token::Client::new(env, token).transfer(
            &env.current_contract_address(),
            &referral.referrer,
            &commission,
        );
        (ReferralCommissionPaid {
            payment_id,
            merchant: merchant.clone(),
            referrer: referral.referrer,
            commission_amount: commission,
        })
        .publish(env);
        commission
    }

    /// Configures the loyalty points program settings.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this change (must be in the multisig admin list)
    /// * `config` - The loyalty configuration including points per unit, redemption rate,
    ///   and expiry duration
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the config values
    /// are invalid (zero points_per_unit or zero expiry_seconds), or the contract is paused.
    pub fn configure_loyalty(env: Env, admin: Address, config: LoyaltyConfig) -> Result<(), Error> {
        Self::require_not_paused(&env, "configure_loyalty")?;
        admin.require_auth();

        let multisig_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !multisig_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if config.points_per_unit == 0 || config.expiry_seconds == 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        env.store()
            .set(&DataKey::Config(ConfigKey::LoyaltyConfig), &config);
        Ok(())
    }

    /// Sets the loyalty accrual tiers (Issue #971). A customer's tier is chosen by
    /// their lifetime payment volume; completed payments accrue points scaled by
    /// the tier's multiplier. Customers below the first threshold accrue at 1x.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this change (must be in the multisig admin list)
    /// * `tiers` - `(lifetime_volume_threshold, multiplier_bps)` pairs. Thresholds must be
    ///   non-negative and strictly ascending; multipliers are in basis points (`10_000` = 1x).
    ///   An empty list removes all tiers.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the tiers are invalid
    /// (`FeatureExtError::InvalidLoyaltyTiers`), or the contract is paused.
    pub fn set_loyalty_tiers(
        env: Env,
        admin: Address,
        tiers: Vec<(i128, u32)>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_loyalty_tiers")?;
        admin.require_auth();

        let multisig_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !multisig_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut previous: Option<i128> = None;
        for (threshold, multiplier_bps) in tiers.iter() {
            if threshold < 0 || multiplier_bps == 0 || previous.is_some_and(|p| threshold <= p) {
                return Err(Error::FeatureExt(FeatureExtError::InvalidLoyaltyTiers));
            }
            previous = Some(threshold);
        }

        env.store()
            .set(&DataKey::Config(ConfigKey::LoyaltyTiers), &tiers);
        Ok(())
    }

    /// Returns the loyalty tier a customer currently qualifies for (Issue #971).
    ///
    /// # Arguments
    /// * `customer` - The customer address to query
    ///
    /// # Returns
    /// `Some((tier_index, multiplier_bps))` where `tier_index` is the position in the list
    /// set by `set_loyalty_tiers`, or `None` if no tiers are configured or the customer's
    /// lifetime volume is below the first threshold.
    pub fn get_customer_loyalty_tier(env: Env, customer: Address) -> Option<(u32, u32)> {
        let tiers = PaymentContract::get_loyalty_tiers(&env);
        let volume = PaymentContract::customer_lifetime_volume(&env, &customer);
        PaymentContract::loyalty_tier_for_volume(&tiers, volume)
    }

    /// Returns the loyalty points balance for a customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query
    ///
    /// # Returns
    /// `Some(CustomerLoyaltyBalance)` if the customer has a loyalty balance, or `None` otherwise.
    pub fn get_loyalty_balance(env: Env, customer: Address) -> Option<CustomerLoyaltyBalance> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::CustomerLoyaltyBalance(
                customer,
            )))
    }

    /// Redeems loyalty points as a discount on a specific payment.
    ///
    /// # Arguments
    /// * `customer` - The customer redeeming points (must authorize)
    /// * `points` - The number of loyalty points to redeem
    /// * `payment_id` - The payment to apply the discount to
    ///
    /// # Returns
    /// `Ok(discount_amount)` on success, where `discount_amount` is the token amount
    /// to deduct from the payment (capped at 50% of the payment amount), or an error
    /// if loyalty is not configured, points are insufficient or expired, the payment is
    /// not found, or the caller is not the payment's customer.
    pub fn redeem_points(
        env: Env,
        customer: Address,
        points: u64,
        payment_id: u64,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "redeem_points")?;
        customer.require_auth();

        let config: LoyaltyConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::LoyaltyConfig))
            .ok_or(Error::Feature(FeatureError::LoyaltyNotConfigured))?;
        if !config.active {
            return Err(Error::Feature(FeatureError::LoyaltyNotConfigured));
        }

        let mut balance: CustomerLoyaltyBalance = env
            .store()
            .get(&DataKey::Feature(FeatureKey::CustomerLoyaltyBalance(
                customer.clone(),
            )))
            .ok_or(Error::Feature(FeatureError::InsufficientPoints))?;

        let now = env.ledger().timestamp();
        if balance.expires_at != 0 && now > balance.expires_at {
            return Err(Error::Feature(FeatureError::PointsExpired));
        }

        if balance.points < points {
            return Err(Error::Feature(FeatureError::InsufficientPoints));
        }

        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }
        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let existing_discount: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Discount(payment_id)))
            .unwrap_or(0);

        let max_discount = payment.amount / 2;
        if existing_discount >= max_discount {
            return Err(Error::Feature(FeatureError::InsufficientPoints));
        }

        let mut discount = (points as i128) * (config.redemption_rate as i128);
        let remaining_capacity = max_discount - existing_discount;
        if discount > remaining_capacity {
            discount = remaining_capacity;
        }
        if discount <= 0 {
            return Err(Error::Feature(FeatureError::InsufficientPoints));
        }

        balance.points -= points;
        balance.last_updated = now;
        env.store().set(
            &DataKey::Feature(FeatureKey::CustomerLoyaltyBalance(customer.clone())),
            &balance,
        );

        env.store().set(
            &DataKey::Payment(PaymentKey::Discount(payment_id)),
            &(existing_discount + discount),
        );

        Ok(discount)
    }

    fn get_loyalty_config(env: &Env) -> Option<LoyaltyConfig> {
        env.store().get(&DataKey::Config(ConfigKey::LoyaltyConfig))
    }

    fn get_loyalty_tiers(env: &Env) -> Vec<(i128, u32)> {
        env.store()
            .get(&DataKey::Config(ConfigKey::LoyaltyTiers))
            .unwrap_or(Vec::new(env))
    }

    fn customer_lifetime_volume(env: &Env, customer: &Address) -> i128 {
        env.store()
            .get::<CustomerAnalytics>(&DataKey::Customer(CustomerDataKey::Analytics(
                customer.clone(),
            )))
            .map(|analytics| analytics.total_volume)
            .unwrap_or(0)
    }

    /// Returns `(tier_index, multiplier_bps)` for the highest tier whose threshold is
    /// at or below `volume`, or `None` if no tier applies. Thresholds are ascending.
    fn loyalty_tier_for_volume(tiers: &Vec<(i128, u32)>, volume: i128) -> Option<(u32, u32)> {
        let mut tier = None;
        for (index, (threshold, multiplier_bps)) in tiers.iter().enumerate() {
            if volume < threshold {
                break;
            }
            tier = Some((index as u32, multiplier_bps));
        }
        tier
    }

    /// Re-evaluates a customer's loyalty tier after their lifetime volume changed and
    /// emits `LoyaltyTierChanged` if they crossed a threshold (Issue #971).
    fn sync_loyalty_tier(env: &Env, customer: Address, lifetime_volume: i128) {
        let tiers = PaymentContract::get_loyalty_tiers(env);
        let key = DataKey::Feature(FeatureKey::CustomerLoyaltyTier(customer.clone()));
        let old_tier: Option<u32> = env.store().get(&key);
        let new_tier = PaymentContract::loyalty_tier_for_volume(&tiers, lifetime_volume)
            .map(|(index, _)| index);
        if old_tier == new_tier {
            return;
        }

        match new_tier {
            Some(index) => env.store().set(&key, &index),
            None => env.store().remove(&key),
        }
        (LoyaltyTierChanged {
            customer,
            old_tier,
            new_tier,
            lifetime_volume,
        })
        .publish(env);
    }

    fn maybe_accrue_loyalty_points(env: &Env, customer: Address, amount: i128) {
        if amount <= 0 {
            return;
        }
        let config = match PaymentContract::get_loyalty_config(env) {
            Some(c) if c.active && c.points_per_unit > 0 => c,
            _ => return,
        };

        let tiers = PaymentContract::get_loyalty_tiers(env);
        let volume = PaymentContract::customer_lifetime_volume(env, &customer);
        let multiplier_bps = PaymentContract::loyalty_tier_for_volume(&tiers, volume)
            .map_or(10_000, |(_, multiplier_bps)| multiplier_bps);

        let base_points = amount / i128::from(config.points_per_unit);
        let points = (base_points.saturating_mul(i128::from(multiplier_bps)) / 10_000) as u64;
        if points == 0 {
            return;
        }

        let now = env.ledger().timestamp();
        let mut balance: CustomerLoyaltyBalance = env
            .store()
            .get(&DataKey::Feature(FeatureKey::CustomerLoyaltyBalance(
                customer.clone(),
            )))
            .unwrap_or(CustomerLoyaltyBalance {
                customer: customer.clone(),
                points: 0,
                last_updated: 0,
                expires_at: 0,
            });

        if balance.expires_at != 0 && now > balance.expires_at {
            balance.points = points;
        } else {
            balance.points = balance.points.saturating_add(points);
        }
        balance.last_updated = now;
        balance.expires_at = now + config.expiry_seconds;

        env.store().set(
            &DataKey::Feature(FeatureKey::CustomerLoyaltyBalance(customer)),
            &balance,
        );
    }

    /// Pays an installment toward a pending payment.
    ///
    /// # Arguments
    /// * `customer` - The customer making the installment payment (must authorize)
    /// * `payment_id` - The ID of the payment to pay toward
    /// * `amount` - The installment amount in base token units
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the amount is non-positive, the payment is expired
    /// or not in Pending status, the installment exceeds the outstanding balance, or the
    /// contract is paused. Automatically finalizes the payment if fully paid.
    pub fn pay_installment(
        env: Env,
        customer: Address,
        payment_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "pay_installment")?;
        customer.require_auth();

        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        let payment = PaymentContract::get_payment(&env, payment_id);

        // Check if payment is expired
        if PaymentContract::is_payment_expired(&env, payment_id) {
            return Err(Error::Payment(PaymentError::Expired));
        }

        // Only allow installments on Pending payments
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Get current outstanding balance
        let outstanding_balance = PaymentContract::get_outstanding_balance(env.clone(), payment_id);

        if outstanding_balance <= 0 {
            return Err(Error::Payment(PaymentError::AlreadyFullyPaid));
        }

        if amount > outstanding_balance {
            return Err(Error::Payment(PaymentError::InstallmentExceedsRemaining));
        }

        // Get current installment counter
        let installment_counter: u32 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PartialPaymentCounter(
                payment_id,
            )))
            .unwrap_or(0);
        let new_installment_number = installment_counter + 1;

        // Transfer tokens from customer to contract
        let token_client = token::Client::new(&env, &payment.token);
        token_client.transfer(&customer, env.current_contract_address(), &amount);

        // Create partial payment record
        let remaining = outstanding_balance - amount;
        let partial_payment = PartialPaymentRecord {
            payment_id,
            installment_number: new_installment_number,
            amount_paid: amount,
            total_amount: payment.amount,
            remaining,
            paid_at: env.ledger().timestamp(),
            payer: customer.clone(),
        };

        // Store partial payment record
        env.store().set(
            &DataKey::State(StateDataKey::PartialPaymentRecord(
                payment_id,
                new_installment_number,
            )),
            &partial_payment,
        );

        // Update installment counter
        env.store().set(
            &DataKey::Payment(PaymentKey::PartialPaymentCounter(payment_id)),
            &new_installment_number,
        );

        // Update outstanding balance
        env.store().set(
            &DataKey::Payment(PaymentKey::OutstandingBalance(payment_id)),
            &remaining,
        );

        // Emit installment paid event
        (InstallmentPaid {
            payment_id,
            installment_number: new_installment_number,
            amount,
            remaining,
            payer: customer.clone(),
            paid_at: partial_payment.paid_at,
        })
        .publish(&env);

        // Check if payment is now fully paid
        if remaining == 0 {
            PaymentContract::do_finalize_installment_payment(&env, payment_id, customer.clone())?;
        }

        Ok(())
    }

    /// Returns the full installment payment history for a given payment.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to retrieve installment history for
    ///
    /// # Returns
    /// A `Vec<PartialPaymentRecord>` of all installments made toward the payment.
    pub fn get_installment_history(env: Env, payment_id: u64) -> Vec<PartialPaymentRecord> {
        let installment_counter: u32 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PartialPaymentCounter(
                payment_id,
            )))
            .unwrap_or(0);

        let mut history = Vec::new(&env);
        for i in 1..=installment_counter {
            if let Some(record) =
                env.store()
                    .get(&DataKey::State(StateDataKey::PartialPaymentRecord(
                        payment_id, i,
                    )))
            {
                history.push_back(record);
            }
        }
        history
    }

    /// Returns the outstanding balance remaining on a payment.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to check
    ///
    /// # Returns
    /// The remaining amount in base token units. Returns the full payment amount if no
    /// partial payments have been made.
    pub fn get_outstanding_balance(env: Env, payment_id: u64) -> i128 {
        // First check if we have an outstanding balance stored
        if let Some(balance) = env
            .store()
            .get(&DataKey::Payment(PaymentKey::OutstandingBalance(
                payment_id,
            )))
        {
            return balance;
        }

        // If not, calculate from payment amount and partial payments
        let payment = PaymentContract::get_payment(&env, payment_id);
        let installment_counter: u32 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PartialPaymentCounter(
                payment_id,
            )))
            .unwrap_or(0);

        let mut total_paid = 0i128;
        for i in 1..=installment_counter {
            if let Some(record) = env.store().get::<PartialPaymentRecord>(&DataKey::State(
                StateDataKey::PartialPaymentRecord(payment_id, i),
            )) {
                total_paid += record.amount_paid;
            }
        }

        let outstanding = payment.amount - total_paid;

        // Cache the calculated balance
        env.store().set(
            &DataKey::Payment(PaymentKey::OutstandingBalance(payment_id)),
            &outstanding,
        );

        outstanding
    }

    /// Finalizes a payment that has been fully paid through installments.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to finalize
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not in Pending status or
    /// the outstanding balance is not zero.
    pub fn finalize_installment_payment(env: Env, payment_id: u64) -> Result<(), Error> {
        // Permissionless entry point: the contract itself is the recorded actor.
        let actor = env.current_contract_address();
        PaymentContract::do_finalize_installment_payment(&env, payment_id, actor)
    }

    fn do_finalize_installment_payment(
        env: &Env,
        payment_id: u64,
        actor: Address,
    ) -> Result<(), Error> {
        let env = env.clone();
        let mut payment = PaymentContract::get_payment(&env, payment_id);

        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        let outstanding_balance = PaymentContract::get_outstanding_balance(env.clone(), payment_id);
        if outstanding_balance != 0 {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Get installment counter for event
        let installment_counter: u32 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PartialPaymentCounter(
                payment_id,
            )))
            .unwrap_or(0);

        // Update payment status to Completed
        payment.status = PaymentStatus::Completed;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(&env, payment_id, PaymentStatus::Completed, actor);

        // Transfer or accumulate all collected funds (plus any escrowed,
        // fee-exempt tip, #675) to the merchant
        let tip = PaymentContract::get_tip(&env, payment_id);
        Self::settle_or_accumulate(
            &env,
            payment.merchant.clone(),
            payment.token.clone(),
            payment.amount + tip,
        )?;
        if tip > 0 {
            (PaymentTipSettled {
                payment_id,
                merchant: payment.merchant.clone(),
                tip_amount: tip,
            })
            .publish(&env);
        }

        // Emit payment fully paid event
        (PaymentFullyPaid {
            payment_id,
            total_installments: installment_counter,
            completed_at: env.ledger().timestamp(),
        })
        .publish(&env);

        // Also emit standard payment completed event for compatibility
        (PaymentCompleted {
            payment_id,
            merchant: payment.merchant,
            amount: payment.amount,
        })
        .publish(&env);

        Ok(())
    }

    /// Refunds a pending payment in full, returning funds to the customer.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing the refund (must be in the multisig admin list)
    /// * `payment_id` - The ID of the payment to refund
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the payment is not
    /// found, is expired, is not in Pending status, or the contract is paused.
    pub fn refund_payment(env: Env, admin: Address, payment_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "refund_payment")?;
        admin.require_auth();

        // Verify caller is in the multisig admin list
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        PaymentContract::do_refund_payment(&env, payment_id, admin)
    }

    fn do_refund_payment(env: &Env, payment_id: u64, actor: Address) -> Result<(), Error> {
        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let mut payment = PaymentContract::get_payment(env, payment_id);

        // Before updating status, check if payment is expired
        if PaymentContract::is_payment_expired(env, payment_id) {
            return Err(Error::Payment(PaymentError::Expired));
        }

        match payment.status {
            PaymentStatus::Pending => {
                payment.status = PaymentStatus::Refunded;
            }
            PaymentStatus::Completed | PaymentStatus::PartialRefunded => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
            PaymentStatus::Refunded => {
                return Err(Error::Payment(PaymentError::AlreadyProcessed));
            }
            PaymentStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
        }

        // #557: return any installments the customer already paid toward this
        // still-Pending payment before it becomes Refunded. A payment with no
        // installment history transfers nothing.
        PaymentContract::return_collected_installments(env, &payment, payment_id);
        PaymentContract::return_tip(env, &payment);
        PaymentContract::restore_spend_limit(env, &payment);

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(env, payment_id, PaymentStatus::Refunded, actor);

        // Update analytics
        let mut analytics: PaymentAnalytics = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
            .unwrap_or(PaymentAnalytics {
                total_payments_created: 0,
                total_payments_completed: 0,
                total_payments_cancelled: 0,
                total_payments_refunded: 0,
                total_volume: 0,
                total_refunded_volume: 0,
                unique_customers: 0,
                unique_merchants: 0,
            });
        analytics.total_payments_refunded += 1;
        analytics.total_refunded_volume += payment.amount;
        env.store()
            .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);
        let mut m_analytics: MerchantAnalytics = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::Analytics(
                payment.merchant.clone(),
            )))
            .unwrap_or(MerchantAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_completed: 0,
                total_cancelled: 0,
                total_refunded: 0,
                total_refunded_volume: 0,
            });
        m_analytics.total_refunded += 1;
        m_analytics.total_refunded_volume += payment.amount;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Analytics(payment.merchant.clone())),
            &m_analytics,
        );
        let mut c_analytics: CustomerAnalytics = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::Analytics(
                payment.customer.clone(),
            )))
            .unwrap_or(PaymentContract::default_customer_analytics());
        c_analytics.total_refunds += payment.amount;
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Analytics(payment.customer.clone())),
            &c_analytics,
        );

        (PaymentRefunded {
            payment_id,
            payer: payment.payer.clone(),
            customer: payment.customer,
            amount: payment.amount,
        })
        .publish(env);

        // Issue #674
        PaymentContract::invoke_payment_hooks(env, PaymentEventType::Refunded, payment_id);

        let now = env.ledger().timestamp();
        PaymentContract::update_merchant_bucket(
            env,
            payment.merchant.clone(),
            now,
            0,
            0,
            payment.amount,
            0,
        );
        PaymentContract::update_platform_daily_bucket(env, now, 0, payment.amount, 0);
        // Issue #765: refunds count against the day they are processed.
        PaymentContract::update_merchant_daily_settlement(
            env,
            payment.merchant.clone(),
            now,
            0,
            0,
            0,
            payment.amount,
        );

        Ok(())
    }

    /// Refunds a partial amount of a pending or partially-refunded payment.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing the refund (must be in the multisig admin list)
    /// * `payment_id` - The ID of the payment to partially refund
    /// * `refund_amount` - The amount to refund in base token units
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized, the payment is not
    /// found, is expired, is not in a refundable status, or the refund exceeds the payment amount.
    pub fn partial_refund(
        env: Env,
        admin: Address,
        payment_id: u64,
        refund_amount: i128,
    ) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let mut payment = PaymentContract::get_payment(&env, payment_id);

        if PaymentContract::is_payment_expired(&env, payment_id) {
            return Err(Error::Payment(PaymentError::Expired));
        }

        let previous_status = payment.status.clone();
        match payment.status {
            PaymentStatus::Pending | PaymentStatus::PartialRefunded => {
                let new_refunded = payment.refunded_amount + refund_amount;
                if new_refunded > payment.amount {
                    return Err(Error::Payment(PaymentError::RefundExceedsPayment));
                }
                payment.refunded_amount = new_refunded;
                payment.status = if new_refunded == payment.amount {
                    PaymentStatus::Refunded
                } else {
                    PaymentStatus::PartialRefunded
                };
            }
            _ => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
        }

        // A fully refunded payment also returns its escrowed tip (#675).
        if payment.status == PaymentStatus::Refunded {
            PaymentContract::return_tip(&env, &payment);
        }

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        if payment.status != previous_status {
            PaymentContract::record_status_change(&env, payment_id, payment.status.clone(), admin);
        }

        (PaymentRefunded {
            payment_id,
            payer: payment.payer.clone(),
            customer: payment.customer,
            amount: refund_amount,
        })
        .publish(&env);

        // Issue #674
        PaymentContract::invoke_payment_hooks(&env, PaymentEventType::Refunded, payment_id);

        // Issue #765: refunds count against the day they are processed.
        PaymentContract::update_merchant_daily_settlement(
            &env,
            payment.merchant.clone(),
            env.ledger().timestamp(),
            0,
            0,
            0,
            refund_amount,
        );

        Ok(())
    }

    /// Refunds a completed payment from the merchant's own balance.
    ///
    /// Completed payments have already been settled out of the contract, so the
    /// merchant returns `amount + tip` directly to the customer (#675) and the
    /// payment moves `Completed → Refunded` (#682). Platform fees already
    /// collected are not returned.
    ///
    /// # Arguments
    /// * `merchant` - The payment's merchant (must authorize and fund the refund)
    /// * `payment_id` - The ID of the completed payment
    ///
    /// # Returns
    /// `Ok(())` on success, `PaymentError::NotFound` if the payment does not exist,
    /// `BasicError::Unauthorized` if `merchant` is not the payment's merchant, or
    /// `PaymentError::InvalidStatus` if the payment is not `Completed`.
    pub fn refund_completed_payment(
        env: Env,
        merchant: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "refund_payment")?;
        merchant.require_auth();

        let mut payment: Payment = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;
        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if payment.status != PaymentStatus::Completed {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        let tip = PaymentContract::get_tip(&env, payment_id);
        let refund_amount = payment.amount + tip;
        if refund_amount > 0 {
            // #771: refunds go to the payer, not to the beneficiary.
            token::Client::new(&env, &payment.token).transfer(
                &merchant,
                &payment.payer,
                &refund_amount,
            );
        }

        payment.status = PaymentStatus::Refunded;
        payment.refunded_amount = payment.amount;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(&env, payment_id, PaymentStatus::Refunded, merchant);

        if tip > 0 {
            (PaymentTipReturned {
                payment_id,
                customer: payment.payer.clone(),
                tip_amount: tip,
            })
            .publish(&env);
        }
        (PaymentRefunded {
            payment_id,
            payer: payment.payer.clone(),
            customer: payment.customer,
            amount: payment.amount,
        })
        .publish(&env);

        // Issue #765: refunds count against the day they are processed.
        PaymentContract::update_merchant_daily_settlement(
            &env,
            payment.merchant.clone(),
            env.ledger().timestamp(),
            0,
            0,
            0,
            payment.amount,
        );

        Ok(())
    }

    /// Registers the refund contract allowed to call `record_refund` (#809).
    ///
    /// # Arguments
    /// * `admin` - The contract admin (must authorize)
    /// * `refund_contract` - Address of the refund contract
    ///
    /// # Returns
    /// `Ok(())` on success, or `BasicError::Unauthorized` if `admin` is not the
    /// contract admin.
    pub fn set_refund_contract(
        env: Env,
        admin: Address,
        refund_contract: Address,
    ) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin: Address = env
            .store()
            .get(&DataKey::Config(ConfigKey::Admin))
            .ok_or(Error::Basic(BasicError::Unauthorized))?;
        if admin != stored_admin {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store().set(
            &DataKey::Config(ConfigKey::RefundContract),
            &refund_contract,
        );
        (RefundContractSet {
            refund_contract,
            set_by: admin,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns the registered refund contract, if any (#809).
    pub fn get_refund_contract(env: Env) -> Option<Address> {
        env.store().get(&DataKey::Config(ConfigKey::RefundContract))
    }

    /// Records a refund processed by the registered refund contract (#809).
    ///
    /// Adds `amount` to the payment's `refunded_amount` and moves a `Completed`
    /// payment to `PartialRefunded`, or to `Refunded` once the full amount has
    /// been refunded. Funds are not moved: the refund contract has already
    /// paid the customer.
    ///
    /// # Arguments
    /// * `refund_contract` - The calling refund contract (must authorize and be registered)
    /// * `payment_id` - The payment the refund belongs to
    /// * `refund_id` - The refund contract's refund id, applied at most once
    /// * `amount` - The refunded amount in base token units
    ///
    /// # Returns
    /// `Ok(())` on success. Errors: `PaymentError::RefundContractNotSet` if no
    /// refund contract is registered, `BasicError::Unauthorized` if the caller is
    /// not the registered refund contract, `BasicError::InvalidAmount` if
    /// `amount <= 0`, `PaymentError::NotFound`, `PaymentError::AlreadyProcessed`
    /// if `refund_id` was already recorded or the payment is fully refunded,
    /// `PaymentError::InvalidStatus` if the payment is not `Completed` or
    /// `PartialRefunded`, and `PaymentError::RefundExceedsPayment` if the total
    /// refunded would exceed the payment amount.
    pub fn record_refund(
        env: Env,
        refund_contract: Address,
        payment_id: u64,
        refund_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "record_refund")?;
        let registered: Address = env
            .store()
            .get(&DataKey::Config(ConfigKey::RefundContract))
            .ok_or(Error::Payment(PaymentError::RefundContractNotSet))?;
        if refund_contract != registered {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        refund_contract.require_auth();

        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        let synced_key = DataKey::Payment(PaymentKey::RefundSynced(refund_id));
        if env.store().has(&synced_key) {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        let mut payment: Payment = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;
        match payment.status {
            PaymentStatus::Completed | PaymentStatus::PartialRefunded => {}
            PaymentStatus::Refunded => return Err(Error::Payment(PaymentError::AlreadyProcessed)),
            PaymentStatus::Pending | PaymentStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::InvalidStatus))
            }
        }

        let new_refunded = payment
            .refunded_amount
            .checked_add(amount)
            .ok_or(Error::Payment(PaymentError::RefundExceedsPayment))?;
        if new_refunded > payment.amount {
            return Err(Error::Payment(PaymentError::RefundExceedsPayment));
        }
        let previous_status = payment.status.clone();
        payment.refunded_amount = new_refunded;
        payment.status = if new_refunded == payment.amount {
            PaymentStatus::Refunded
        } else {
            PaymentStatus::PartialRefunded
        };

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        env.store().set(&synced_key, &payment_id);
        if payment.status != previous_status {
            PaymentContract::record_status_change(
                &env,
                payment_id,
                payment.status.clone(),
                refund_contract,
            );
        }

        (PaymentRefundSynced {
            payment_id,
            refund_id,
            amount,
            refunded_amount: new_refunded,
            status: payment.status,
        })
        .publish(&env);

        // Issue #765: refunds count against the day they are processed.
        PaymentContract::update_merchant_daily_settlement(
            &env,
            payment.merchant.clone(),
            env.ledger().timestamp(),
            0,
            0,
            0,
            amount,
        );

        Ok(())
    }

    /// Cancels a pending payment.
    ///
    /// # Arguments
    /// * `caller` - The customer or merchant who authorized the payment (must authorize)
    /// * `payment_id` - The ID of the payment to cancel
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the payment is not found, is not in Pending
    /// status, or the caller is not the customer or merchant.
    pub fn cancel_payment(env: Env, caller: Address, payment_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "cancel_payment")?;
        caller.require_auth();
        PaymentContract::do_cancel_payment(&env, caller, payment_id)
    }

    fn do_cancel_payment(env: &Env, caller: Address, payment_id: u64) -> Result<(), Error> {
        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let mut payment = PaymentContract::get_payment(env, payment_id);

        // Check authorization: caller must be customer, payer, merchant, or admin.
        // #771: a third-party payer may cancel the payment it funded.
        let is_authorized =
            payment.customer == caller || payment.payer == caller || payment.merchant == caller;
        if !is_authorized {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check payment status is Pending
        match payment.status {
            PaymentStatus::Pending => {
                payment.status = PaymentStatus::Cancelled;
            }
            PaymentStatus::Completed
            | PaymentStatus::Refunded
            | PaymentStatus::PartialRefunded
            | PaymentStatus::Cancelled => {
                return Err(Error::Payment(PaymentError::InvalidStatus));
            }
        }

        // #557: return any installments the customer already paid toward this
        // still-Pending payment before it becomes Cancelled. A payment with no
        // installment history transfers nothing.
        PaymentContract::return_collected_installments(env, &payment, payment_id);
        PaymentContract::return_tip(env, &payment);
        PaymentContract::restore_spend_limit(env, &payment);

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(
            env,
            payment_id,
            PaymentStatus::Cancelled,
            caller.clone(),
        );

        // Update analytics
        let mut analytics: PaymentAnalytics = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
            .unwrap_or(PaymentAnalytics {
                total_payments_created: 0,
                total_payments_completed: 0,
                total_payments_cancelled: 0,
                total_payments_refunded: 0,
                total_volume: 0,
                total_refunded_volume: 0,
                unique_customers: 0,
                unique_merchants: 0,
            });
        analytics.total_payments_cancelled += 1;
        env.store()
            .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);
        let mut m_analytics: MerchantAnalytics = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::Analytics(
                payment.merchant.clone(),
            )))
            .unwrap_or(MerchantAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_completed: 0,
                total_cancelled: 0,
                total_refunded: 0,
                total_refunded_volume: 0,
            });
        m_analytics.total_cancelled += 1;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Analytics(payment.merchant.clone())),
            &m_analytics,
        );
        let timestamp = env.ledger().timestamp();
        (PaymentCancelled {
            payment_id,
            cancelled_by: caller,
            timestamp,
        })
        .publish(env);

        // Issue #674
        PaymentContract::invoke_payment_hooks(env, PaymentEventType::Cancelled, payment_id);

        PaymentContract::update_merchant_bucket(
            env,
            payment.merchant.clone(),
            timestamp,
            0,
            0,
            0,
            1,
        );
        PaymentContract::update_platform_daily_bucket(env, timestamp, 0, 0, 1);

        Ok(())
    }

    /// Returns a paginated list of payments made by a customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query
    /// * `limit` - Maximum number of payments to return
    /// * `offset` - The number of payments to skip (for pagination)
    ///
    /// # Returns
    /// A `Vec<Payment>` containing the requested page of payments.
    pub fn get_payments_by_customer(
        env: Env,
        customer: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Payment> {
        let total_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(
                customer.clone(),
            )))
            .unwrap_or(0);

        let mut payments = Vec::new(&env);
        let start = offset;
        let end = (offset + limit).min(total_count);

        for i in start..end {
            if let Some(payment_id) =
                env.store()
                    .get::<u64>(&DataKey::Customer(CustomerDataKey::Payments(
                        customer.clone(),
                        i,
                    )))
            {
                if let Some(payment) = env
                    .store()
                    .get::<Payment>(&DataKey::Payment(PaymentKey::Data(payment_id)))
                {
                    payments.push_back(payment);
                }
            }
        }

        payments
    }

    /// Returns the total number of payments made by a customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query
    ///
    /// # Returns
    /// The total payment count for the customer, or 0 if none.
    pub fn get_payment_count_by_customer(env: Env, customer: Address) -> u64 {
        env.store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(customer)))
            .unwrap_or(0)
    }

    /// Returns a paginated list of payments received by a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    /// * `limit` - Maximum number of payments to return
    /// * `offset` - The number of payments to skip (for pagination)
    ///
    /// # Returns
    /// A `Vec<Payment>` containing the requested page of payments.
    pub fn get_payments_by_merchant(
        env: Env,
        merchant: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Payment> {
        let total_count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::PaymentCount(
                merchant.clone(),
            )))
            .unwrap_or(0);

        let mut payments = Vec::new(&env);
        let start = offset;
        let end = (offset + limit).min(total_count);

        for i in start..end {
            if let Some(payment_id) =
                env.store()
                    .get::<u64>(&DataKey::Merchant(MerchantDataKey::Payments(
                        merchant.clone(),
                        i,
                    )))
            {
                if let Some(payment) = env
                    .store()
                    .get::<Payment>(&DataKey::Payment(PaymentKey::Data(payment_id)))
                {
                    payments.push_back(payment);
                }
            }
        }

        payments
    }

    /// Returns the total number of payments received by a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    ///
    /// # Returns
    /// The total payment count for the merchant, or 0 if none.
    pub fn get_payment_count_by_merchant(env: Env, merchant: Address) -> u64 {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::PaymentCount(merchant)))
            .unwrap_or(0)
    }

    /// Returns the payment IDs for the given merchant on the requested page (100 per page).
    pub fn get_merchant_payments(env: Env, merchant: Address, page: u64) -> Vec<u64> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(
                merchant, page,
            )))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Adds a token to the list of allowed tokens for payments.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this change (must be in the multisig admin list)
    /// * `token` - The SPL token address to add to the allowed list
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized or multisig is not initialized.
    pub fn add_allowed_token(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut tokens: Vec<Address> = env
            .store()
            .get(&DataKey::Config(ConfigKey::AllowedTokens))
            .unwrap_or_else(|| Vec::new(&env));
        if !tokens.contains(&token) {
            tokens.push_back(token);
            env.store()
                .set(&DataKey::Config(ConfigKey::AllowedTokens), &tokens);
        }

        Ok(())
    }

    /// Removes a token from the list of allowed tokens for payments.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this change (must be in the multisig admin list)
    /// * `token` - The SPL token address to remove from the allowed list
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the admin is unauthorized or multisig is not initialized.
    pub fn remove_allowed_token(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let tokens: Vec<Address> = env
            .store()
            .get(&DataKey::Config(ConfigKey::AllowedTokens))
            .unwrap_or_else(|| Vec::new(&env));
        let mut updated = Vec::new(&env);
        for entry in tokens.iter() {
            if entry != token {
                updated.push_back(entry);
            }
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::AllowedTokens), &updated);

        Ok(())
    }

    /// Returns the list of allowed payment tokens.
    ///
    /// If no tokens have been configured, returns an empty list, which means all tokens are permitted.
    ///
    /// # Returns
    /// A vector of token addresses that have been explicitly allowed by an admin.
    /// Returns the list of all allowed tokens for payments.
    ///
    /// # Returns
    /// A `Vec<Address>` of allowed token addresses. Returns an empty vector if none are configured.
    pub fn get_allowed_tokens(env: Env) -> Vec<Address> {
        env.store()
            .get(&DataKey::Config(ConfigKey::AllowedTokens))
            .unwrap_or_else(|| Vec::new(&env))
    }

    // Mirrors the refund contract's token-registry bypass (Issue #191): an
    // empty allowlist means the allowlist hasn't been configured yet, so all
    // tokens are permitted until an admin opts in by calling
    // `add_allowed_token`.
    fn is_token_allowed(env: &Env, token: &Address) -> bool {
        let tokens: Vec<Address> = env
            .store()
            .get(&DataKey::Config(ConfigKey::AllowedTokens))
            .unwrap_or_else(|| Vec::new(env));
        tokens.is_empty() || tokens.contains(token)
    }

    const ACTIVE_SUBSCRIPTION_PAGE_SIZE: u64 = 100;

    fn merchant_active_subscription_count(env: &Env, merchant: &Address) -> u64 {
        env.store()
            .get(&DataKey::Merchant(
                MerchantDataKey::MerchantActiveSubscriptionCount(merchant.clone()),
            ))
            .unwrap_or(0)
    }

    fn set_active_subscription_at(
        env: &Env,
        merchant: &Address,
        flat_index: u64,
        subscription_id: u64,
    ) {
        let page_num = flat_index / Self::ACTIVE_SUBSCRIPTION_PAGE_SIZE;
        let page_offset = flat_index % Self::ACTIVE_SUBSCRIPTION_PAGE_SIZE;
        let mut page: Vec<u64> = env
            .store()
            .get(&DataKey::Merchant(
                MerchantDataKey::MerchantActiveSubscriptions(merchant.clone(), page_num),
            ))
            .unwrap_or_else(|| Vec::new(env));

        let page_offset_u32 = page_offset as u32;
        while page.len() <= page_offset_u32 {
            page.push_back(0);
        }
        page.set(page_offset_u32, subscription_id);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::MerchantActiveSubscriptions(
                merchant.clone(),
                page_num,
            )),
            &page,
        );
    }

    fn active_subscription_at(env: &Env, merchant: &Address, flat_index: u64) -> Option<u64> {
        let page_num = flat_index / Self::ACTIVE_SUBSCRIPTION_PAGE_SIZE;
        let page_offset = flat_index % Self::ACTIVE_SUBSCRIPTION_PAGE_SIZE;
        let page: Vec<u64> = env.store().get(&DataKey::Merchant(
            MerchantDataKey::MerchantActiveSubscriptions(merchant.clone(), page_num),
        ))?;
        let page_offset_u32 = page_offset as u32;
        if page_offset_u32 < page.len() {
            Some(page.get(page_offset_u32).unwrap())
        } else {
            None
        }
    }

    fn remove_active_subscription_page_entry(env: &Env, merchant: &Address, flat_index: u64) {
        let page_num = flat_index / Self::ACTIVE_SUBSCRIPTION_PAGE_SIZE;
        let page_offset = flat_index % Self::ACTIVE_SUBSCRIPTION_PAGE_SIZE;
        let page_offset_u32 = page_offset as u32;
        let page: Vec<u64> = env
            .store()
            .get(&DataKey::Merchant(
                MerchantDataKey::MerchantActiveSubscriptions(merchant.clone(), page_num),
            ))
            .unwrap_or_else(|| Vec::new(env));

        if page_offset_u32 < page.len() {
            let mut rebuilt = Vec::new(env);
            for i in 0..page.len() {
                if i != page_offset_u32 {
                    rebuilt.push_back(page.get(i).unwrap());
                }
            }
            if rebuilt.is_empty() {
                env.store().remove(&DataKey::Merchant(
                    MerchantDataKey::MerchantActiveSubscriptions(merchant.clone(), page_num),
                ));
            } else {
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::MerchantActiveSubscriptions(
                        merchant.clone(),
                        page_num,
                    )),
                    &rebuilt,
                );
            }
        }
    }

    fn add_to_merchant_active_subscriptions(env: &Env, merchant: &Address, subscription_id: u64) {
        let count = Self::merchant_active_subscription_count(env, merchant);
        Self::set_active_subscription_at(env, merchant, count, subscription_id);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::ActiveSubscriptionIndex(subscription_id)),
            &count,
        );
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::MerchantActiveSubscriptionCount(
                merchant.clone(),
            )),
            &(count + 1),
        );
    }

    fn remove_from_merchant_active_subscriptions(
        env: &Env,
        merchant: &Address,
        subscription_id: u64,
    ) {
        let count = Self::merchant_active_subscription_count(env, merchant);
        if count == 0 {
            return;
        }

        let index: u64 = match env.store().get(&DataKey::Merchant(
            MerchantDataKey::ActiveSubscriptionIndex(subscription_id),
        )) {
            Some(i) => i,
            None => return,
        };
        let last_index = count - 1;

        if index != last_index {
            if let Some(last_id) = Self::active_subscription_at(env, merchant, last_index) {
                Self::set_active_subscription_at(env, merchant, index, last_id);
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::ActiveSubscriptionIndex(last_id)),
                    &index,
                );
            }
        }

        Self::remove_active_subscription_page_entry(env, merchant, last_index);
        env.store().remove(&DataKey::Merchant(
            MerchantDataKey::ActiveSubscriptionIndex(subscription_id),
        ));
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::MerchantActiveSubscriptionCount(
                merchant.clone(),
            )),
            &last_index,
        );
    }

    // ── Issue #965: merchant MRR counter ────────────────────────────────
    //
    // `MrrTotal(merchant, token)` is the sum of every active subscription's
    // `MrrContribution`. Each subscription write calls `sync_subscription_mrr`,
    // which removes the contribution recorded last time and adds the one the
    // stored record implies now, so the counter never needs a full scan.

    /// Monthly recurring amount of `sub`: `amount * 30 days / interval` while it is
    /// `Active`, otherwise 0.
    fn monthly_recurring_amount(sub: &Subscription) -> i128 {
        if sub.status != SubscriptionStatus::Active || sub.interval == 0 || sub.amount <= 0 {
            return 0;
        }
        sub.amount.saturating_mul(SECONDS_PER_MRR_MONTH as i128) / sub.interval as i128
    }

    fn adjust_merchant_mrr(env: &Env, merchant: &Address, token: &Address, delta: i128) {
        let key = DataKey::Merchant(MerchantDataKey::MrrTotal(merchant.clone(), token.clone()));
        let total: i128 = env.store().get(&key).unwrap_or(0);
        env.store().set(&key, &total.saturating_add(delta));
    }

    fn sync_subscription_mrr(env: &Env, subscription_id: u64, sub: &Subscription) {
        let key = DataKey::Subscription(SubscriptionKey::MrrContribution(subscription_id));
        let previous: Option<MrrContribution> = env.store().get(&key);
        let monthly_amount = Self::monthly_recurring_amount(sub);

        let unchanged = match &previous {
            Some(p) => {
                p.monthly_amount == monthly_amount
                    && p.merchant == sub.merchant
                    && p.token == sub.token
            }
            None => monthly_amount == 0,
        };
        if unchanged {
            return;
        }

        if let Some(p) = previous {
            Self::adjust_merchant_mrr(env, &p.merchant, &p.token, -p.monthly_amount);
            env.store().remove(&key);
        }
        if monthly_amount > 0 {
            Self::adjust_merchant_mrr(env, &sub.merchant, &sub.token, monthly_amount);
            env.store().set(
                &key,
                &MrrContribution {
                    merchant: sub.merchant.clone(),
                    token: sub.token.clone(),
                    monthly_amount,
                },
            );
        }
    }

    // ── Issue #775: due-date index ──────────────────────────────────────
    //
    // Keeps a sorted `Vec<u64>` of distinct `next_payment_at` values that
    // currently have at least one subscription (the "index"), plus a
    // `Vec<u64>` of subscription ids per value (the "bucket"), mirroring the
    // escalation-timeout queue in the escrow contract. This lets
    // `get_subscriptions_due_before` walk only the due buckets instead of
    // scanning every subscription.

    /// Adds `sub_id` to the due-bucket for `next_payment_at`, inserting the
    /// timestamp into the sorted index if this is its first entry.
    fn index_due_subscription(env: &Env, next_payment_at: u64, sub_id: u64) {
        let bucket_key = DataKey::State(StateDataKey::SubscriptionDueBucket(next_payment_at));
        let mut bucket: Vec<u64> = env.store().get(&bucket_key).unwrap_or(Vec::new(env));
        let is_new_bucket = bucket.is_empty();
        bucket.push_back(sub_id);
        env.store().set(&bucket_key, &bucket);

        if is_new_bucket {
            let index_key = DataKey::State(StateDataKey::SubscriptionDueIndex);
            let mut index: Vec<u64> = env.store().get(&index_key).unwrap_or(Vec::new(env));
            let mut pos = index.len();
            for i in 0..index.len() {
                if index.get(i).unwrap() > next_payment_at {
                    pos = i;
                    break;
                }
            }
            index.insert(pos, next_payment_at);
            env.store().set(&index_key, &index);
        }
    }

    /// Removes `sub_id` from the due-bucket for `next_payment_at`, removing
    /// the timestamp from the sorted index if the bucket becomes empty.
    fn deindex_due_subscription(env: &Env, next_payment_at: u64, sub_id: u64) {
        let bucket_key = DataKey::State(StateDataKey::SubscriptionDueBucket(next_payment_at));
        let bucket: Vec<u64> = match env.store().get(&bucket_key) {
            Some(b) => b,
            None => return,
        };

        let mut remaining = Vec::new(env);
        for id in bucket.iter() {
            if id != sub_id {
                remaining.push_back(id);
            }
        }

        if remaining.is_empty() {
            env.store().remove(&bucket_key);
            let index_key = DataKey::State(StateDataKey::SubscriptionDueIndex);
            let index: Vec<u64> = env.store().get(&index_key).unwrap_or(Vec::new(env));
            let mut new_index = Vec::new(env);
            for value in index.iter() {
                if value != next_payment_at {
                    new_index.push_back(value);
                }
            }
            env.store().set(&index_key, &new_index);
        } else {
            env.store().set(&bucket_key, &remaining);
        }
    }

    /// Returns active subscriptions whose `next_payment_at` is at or before
    /// `timestamp`, using the due-date index rather than scanning every
    /// subscription. Only `SubscriptionStatus::Active` subscriptions are
    /// returned; paused, cancelled, expired, in-dunning and suspended
    /// subscriptions are excluded.
    ///
    /// # Arguments
    /// * `timestamp` - Upper bound (inclusive) on `next_payment_at`.
    /// * `offset` - Number of matching (active, due) subscriptions to skip.
    /// * `limit` - Maximum number of subscriptions to return.
    pub fn get_subscriptions_due_before(
        env: Env,
        timestamp: u64,
        offset: u64,
        limit: u64,
    ) -> Vec<Subscription> {
        let index: Vec<u64> = env
            .store()
            .get(&DataKey::State(StateDataKey::SubscriptionDueIndex))
            .unwrap_or(Vec::new(&env));

        let mut result = Vec::new(&env);
        let mut skipped = 0u64;

        for due_at in index.iter() {
            if due_at > timestamp {
                break;
            }
            if result.len() as u64 >= limit {
                break;
            }

            let bucket: Vec<u64> = env
                .store()
                .get(&DataKey::State(StateDataKey::SubscriptionDueBucket(due_at)))
                .unwrap_or(Vec::new(&env));

            for sub_id in bucket.iter() {
                if result.len() as u64 >= limit {
                    break;
                }
                let sub: Option<Subscription> = env
                    .store()
                    .get(&DataKey::Subscription(SubscriptionKey::Data(sub_id)));
                if let Some(sub) = sub {
                    if sub.status != SubscriptionStatus::Active {
                        continue;
                    }
                    if skipped < offset {
                        skipped += 1;
                        continue;
                    }
                    result.push_back(sub);
                }
            }
        }

        result
    }

    /// Returns active subscription IDs for a merchant (100 per page).
    pub fn get_merchant_subscriptions(env: Env, merchant: Address, page: u64) -> Vec<u64> {
        env.store()
            .get(&DataKey::Merchant(
                MerchantDataKey::MerchantActiveSubscriptions(merchant, page),
            ))
            .unwrap_or_else(|| Vec::new(&env))
    }

    // The customer subscription index holds one subscription id per slot,
    // `Subscriptions(customer, 0..count)`, the layout `create_subscription`
    // writes and `get_subscriptions_by_customer` reads.
    fn add_to_customer_subscriptions(env: &Env, customer: &Address, subscription_id: u64) {
        let count_key = DataKey::Customer(CustomerDataKey::SubscriptionCount(customer.clone()));
        let count: u64 = env.store().get(&count_key).unwrap_or(0);
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Subscriptions(customer.clone(), count)),
            &subscription_id,
        );
        env.store().set(&count_key, &(count + 1));
    }

    /// Removes `subscription_id` from the customer's index by moving the last
    /// entry into its slot, so the slots stay contiguous.
    fn remove_from_customer_subscriptions(env: &Env, customer: &Address, subscription_id: u64) {
        let count_key = DataKey::Customer(CustomerDataKey::SubscriptionCount(customer.clone()));
        let count: u64 = env.store().get(&count_key).unwrap_or(0);
        if count == 0 {
            return;
        }
        let last = count - 1;
        let last_key = DataKey::Customer(CustomerDataKey::Subscriptions(customer.clone(), last));

        for i in 0..count {
            let key = DataKey::Customer(CustomerDataKey::Subscriptions(customer.clone(), i));
            if env.store().get::<u64>(&key) == Some(subscription_id) {
                if i != last {
                    if let Some(last_id) = env.store().get::<u64>(&last_key) {
                        env.store().set(&key, &last_id);
                    }
                }
                env.store().remove(&last_key);
                env.store().set(&count_key, &last);
                return;
            }
        }
    }

    fn is_valid_currency(currency: &Currency) -> bool {
        matches!(
            currency,
            Currency::XLM | Currency::USDC | Currency::USDT | Currency::BTC | Currency::ETH
        )
    }

    /// Sets the manual conversion rate for a given currency.
    ///
    /// This rate is used when oracle-based rate fetching is disabled or unavailable.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `currency` - The fiat currency to set a conversion rate for.
    /// * `rate` - The conversion rate in base units (e.g., 1_0000000 = 1:1).
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized or the currency is invalid.
    pub fn set_conversion_rate(
        env: Env,
        admin: Address,
        currency: Currency,
        rate: i128,
    ) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if !PaymentContract::is_valid_currency(&currency) {
            return Err(Error::Basic(BasicError::InvalidCurrency));
        }

        env.store().set(
            &DataKey::Feature(FeatureKey::ConversionRate(currency)),
            &rate,
        );

        Ok(())
    }

    /// Returns the stored conversion rate for a given currency.
    ///
    /// Defaults to `1_0000000` (1:1) if no rate has been set.
    ///
    /// # Arguments
    /// * `currency` - The fiat currency to query the conversion rate for.
    ///
    /// # Returns
    /// The conversion rate in base units.
    pub fn get_conversion_rate(env: Env, currency: Currency) -> i128 {
        env.store()
            .get(&DataKey::Feature(FeatureKey::ConversionRate(currency)))
            .unwrap_or(1_0000000)
    }

    /// Configures the oracle-based price feed for a given currency.
    ///
    /// When enabled, the contract will fetch live conversion rates from the oracle
    /// contract instead of using the manual conversion rate.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `config` - The oracle rate configuration including oracle address, price feed ID,
    ///   staleness threshold, and currency.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized.
    pub fn set_oracle_rate_config(
        env: Env,
        admin: Address,
        config: OracleRateConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let multisig: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store().set(
            &DataKey::Feature(FeatureKey::OracleRateConfig(config.currency.clone())),
            &config,
        );
        Ok(())
    }

    /// Returns the oracle rate configuration for a given currency.
    ///
    /// # Arguments
    /// * `currency` - The fiat currency to query the oracle config for.
    ///
    /// # Returns
    /// `Some(OracleRateConfig)` if configured, `None` otherwise.
    pub fn get_oracle_rate_config(env: Env, currency: Currency) -> Option<OracleRateConfig> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::OracleRateConfig(currency)))
    }

    /// Fetches a fresh conversion rate from the oracle and stores it.
    ///
    /// If the oracle is disabled for this currency, returns the stored manual rate.
    /// If the oracle feed data is stale (older than `max_staleness_seconds`), returns an error.
    ///
    /// # Arguments
    /// * `currency` - The fiat currency to refresh the conversion rate for.
    ///
    /// # Returns
    /// The updated conversion rate on success.
    ///
    /// # Errors
    /// - `OracleNotConfigured` if no oracle config exists for the currency.
    /// - `OracleCallFailed` if the oracle contract call fails.
    /// - `OracleFeedStale` if the fetched data exceeds the staleness threshold.
    pub fn refresh_conversion_rate(env: Env, currency: Currency) -> Result<i128, Error> {
        let cfg: OracleRateConfig = env
            .store()
            .get(&DataKey::Feature(FeatureKey::OracleRateConfig(
                currency.clone(),
            )))
            .ok_or(Error::Basic(BasicError::OracleNotConfigured))?;

        if !cfg.enabled {
            return Ok(PaymentContract::get_conversion_rate(env, currency));
        }

        let args = (cfg.price_feed_id.clone(),).into_val(&env);
        let fetched = env
            .try_invoke_contract::<(i128, u64), Error>(
                &cfg.oracle_address,
                &Symbol::new(&env, "get_price"),
                args,
            )
            .map_err(|_| Error::Basic(BasicError::OracleCallFailed))?
            .map_err(|_| Error::Basic(BasicError::OracleCallFailed))?;

        let now = env.ledger().timestamp();
        if now.saturating_sub(fetched.1) > cfg.max_staleness_seconds {
            return Err(Error::Basic(BasicError::OracleFeedStale));
        }

        env.store().set(
            &DataKey::Feature(FeatureKey::ConversionRate(currency)),
            &fetched.0,
        );
        Ok(fetched.0)
    }

    // ── RECURRING / SUBSCRIPTION METHODS ────────────────────────────────────

    /// Sets a merchant-level price lock (#906): subscriptions created before
    /// `created_before` reject price proposals until `lock_until`. Pass
    /// `lock_until = 0` to clear the lock.
    ///
    /// # Errors
    /// `InvalidPriceLock` if `created_before` is in the future or `lock_until`
    /// is non-zero and not in the future.
    pub fn set_subscription_price_lock(
        env: Env,
        merchant: Address,
        created_before: u64,
        lock_until: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();
        let now = env.ledger().timestamp();
        let key = DataKey::Merchant(MerchantDataKey::PriceLock(merchant.clone()));
        if lock_until == 0 {
            env.store().remove(&key);
        } else {
            if created_before > now || lock_until <= now {
                return Err(Error::Subscription(SubscriptionError::InvalidPriceLock));
            }
            env.store().set(
                &key,
                &MerchantPriceLock {
                    created_before,
                    lock_until,
                },
            );
        }
        (SubscriptionPriceLockSet {
            merchant,
            created_before,
            lock_until,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns a merchant's price lock, if one is set (#906).
    pub fn get_subscription_price_lock(env: Env, merchant: Address) -> Option<MerchantPriceLock> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::PriceLock(merchant)))
    }

    /// Returns the timestamp until which a subscription's price is locked, or
    /// `None` if it is not currently locked (#906).
    pub fn get_sub_price_locked_until(
        env: Env,
        subscription_id: u64,
    ) -> Result<Option<u64>, Error> {
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        Ok(Self::price_lock_end(&env, &sub, env.ledger().timestamp()))
    }

    /// `Some(lock_until)` while `sub` is covered by its merchant's price lock.
    fn price_lock_end(env: &Env, sub: &Subscription, now: u64) -> Option<u64> {
        let lock: MerchantPriceLock =
            env.store()
                .get(&DataKey::Merchant(MerchantDataKey::PriceLock(
                    sub.merchant.clone(),
                )))?;
        (sub.created_at < lock.created_before && now < lock.lock_until).then_some(lock.lock_until)
    }

    /// Merchant proposes a new price for an active subscription (#665). The
    /// proposal only takes effect once the customer accepts it.
    ///
    /// # Errors
    /// `InvalidAmount`, `Unauthorized` (not the merchant), `NotFound`,
    /// `NotActive`, or `PriceLocked` while the subscription is price-locked (#906).
    pub fn propose_subscription_price(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        new_amount: i128,
        effective_from: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();
        if new_amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if sub.status != SubscriptionStatus::Active {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }
        if Self::price_lock_end(&env, &sub, env.ledger().timestamp()).is_some() {
            return Err(Error::Subscription(SubscriptionError::PriceLocked));
        }
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::PriceProposal(subscription_id)),
            &SubscriptionPriceProposal {
                new_amount,
                effective_from,
                accepted: false,
            },
        );
        (SubscriptionPriceProposed {
            subscription_id,
            new_amount,
            effective_from,
        })
        .publish(&env);
        Ok(())
    }

    /// Customer accepts a pending price proposal (#665). It is applied on the
    /// first charge at or after `effective_from` (0 = next charge).
    ///
    /// # Errors
    /// `NotFound`, `Unauthorized` (not the customer), `PriceProposalNotFound`,
    /// or `PriceProposalExpired` if `effective_from` has already passed.
    pub fn accept_subscription_price(
        env: Env,
        customer: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let key = DataKey::Subscription(SubscriptionKey::PriceProposal(subscription_id));
        let mut proposal: SubscriptionPriceProposal = env.store().get(&key).ok_or(
            Error::Subscription(SubscriptionError::PriceProposalNotFound),
        )?;
        if proposal.effective_from > 0 && env.ledger().timestamp() > proposal.effective_from {
            env.store().remove(&key);
            return Err(Error::Subscription(SubscriptionError::PriceProposalExpired));
        }
        proposal.accepted = true;
        env.store().set(&key, &proposal);
        (SubscriptionPriceAccepted {
            subscription_id,
            new_amount: proposal.new_amount,
            effective_from: proposal.effective_from,
        })
        .publish(&env);
        Ok(())
    }

    /// Create a new subscription. The customer authorises the creation.
    /// `interval`             – seconds between each automatic payment
    /// `duration`             – total lifetime in seconds (0 = indefinite)
    /// `max_retries`          – how many times to retry a failed cycle (0 uses DEFAULT)
    /// `trial_period_seconds` – free trial duration in seconds (0 = no trial)
    pub fn create_subscription(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        interval: u64,
        duration: u64,
        max_retries: u64,
        metadata: String,
        trial_period_seconds: u64,
    ) -> Result<u64, Error> {
        Self::create_subscription_v2(
            env,
            customer,
            merchant,
            amount,
            token,
            currency,
            interval,
            duration,
            max_retries,
            metadata,
            SubscriptionOptions {
                trial_period_seconds,
                min_cycles: 0,
                early_cancel_fee: 0,
            },
        )
    }

    /// Create a new subscription with a minimum term commitment (#968).
    /// Takes the same arguments as `create_subscription`, with the trial period and
    /// the commitment in `opts` (the contract spec allows at most 10 inputs).
    /// `opts.min_cycles`       – successful charges the customer must make before cancelling is free (0 = no commitment)
    /// `opts.early_cancel_fee` – fee the customer pays the merchant when cancelling inside the minimum term
    pub fn create_subscription_v2(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        interval: u64,
        duration: u64,
        max_retries: u64,
        metadata: String,
        opts: SubscriptionOptions,
    ) -> Result<u64, Error> {
        let SubscriptionOptions {
            trial_period_seconds,
            min_cycles,
            early_cancel_fee,
        } = opts;
        Self::require_not_paused(&env, "create_subscription")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        Self::require_registered_merchant(&env, &merchant)?;
        customer.require_auth();

        Self::insert_subscription(
            env,
            customer,
            merchant,
            amount,
            token,
            currency,
            interval,
            duration,
            max_retries,
            metadata,
            trial_period_seconds,
        )
    }

    /// Validates the terms and stores a new active subscription. Callers must
    /// have checked pause/registry state and the customer's authorisation.
    fn insert_subscription(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        interval: u64,
        duration: u64,
        max_retries: u64,
        metadata: String,
        trial_period_seconds: u64,
    ) -> Result<u64, Error> {
        if !PaymentContract::is_valid_currency(&currency) {
            return Err(Error::Basic(BasicError::InvalidCurrency));
        }
        if metadata.len() > MAX_METADATA_SIZE {
            return Err(Error::Basic(BasicError::MetadataTooLarge));
        }
        if interval == 0 {
            // return Err(Error::InvalidInterval);
            return Err(Error::Basic(BasicError::InvalidInterval));
        }
        if early_cancel_fee < 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        if min_cycles == 0 && early_cancel_fee > 0 {
            // A fee without a commitment term could never be charged.
            return Err(Error::Basic(BasicError::InvalidInput));
        }

        let counter: u64 = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Counter))
            .unwrap_or(0);
        let sub_id = counter + 1;

        let now = env.ledger().timestamp();
        let ends_at = if duration > 0 { now + duration } else { 0 };
        let retries = if max_retries == 0 {
            DEFAULT_MAX_RETRIES
        } else {
            max_retries
        };

        let trial_ends_at = if trial_period_seconds > 0 {
            now + trial_period_seconds
        } else {
            0
        };

        let sub = Subscription {
            id: sub_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            amount,
            token,
            currency,
            interval,
            duration,
            status: SubscriptionStatus::Active,
            created_at: now,
            next_payment_at: now + interval,
            ends_at,
            payment_count: 0,
            retry_count: 0,
            max_retries: retries,
            metadata,
            trial_data: SubscriptionTrialData {
                period_seconds: trial_period_seconds,
                ends_at: trial_ends_at,
                converted: false,
            },
            pause_data: SubscriptionPauseData {
                last_paused_at: 0,
                total_pause_duration: 0,
                proration_enabled: false,
                max_pause_seconds: 0,
                max_pauses_per_year: 0,
                pauses_this_year: 0,
                year_window_start: now,
            },
            cancel_at_period_end: false,
        };

        env.store()
            .set(&DataKey::Subscription(SubscriptionKey::Data(sub_id)), &sub);
        Self::sync_subscription_mrr(&env, sub_id, &sub);
        env.store()
            .set(&DataKey::Subscription(SubscriptionKey::Counter), &sub_id);

        // Issue #968: the commitment is keyed by subscription ID, so a transfer keeps it.
        if min_cycles > 0 {
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Commitment(sub_id)),
                &SubscriptionCommitment {
                    min_cycles,
                    early_cancel_fee,
                },
            );
        }

        // Index by customer
        let c_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::SubscriptionCount(
                customer.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Subscriptions(customer.clone(), c_count)),
            &sub_id,
        );
        env.store().set(
            &DataKey::Customer(CustomerDataKey::SubscriptionCount(customer)),
            &(c_count + 1),
        );

        // Index by merchant
        let m_count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::SubscriptionCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Subscriptions(merchant.clone(), m_count)),
            &sub_id,
        );
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::SubscriptionCount(merchant.clone())),
            &(m_count + 1),
        );

        Self::add_to_merchant_active_subscriptions(&env, &merchant, sub_id);

        Self::index_due_subscription(&env, sub.next_payment_at, sub_id);

        (SubscriptionCreated {
            subscription_id: sub_id,
            customer: sub.customer.clone(),
            merchant: sub.merchant.clone(),
            amount: sub.amount,
            interval: sub.interval,
        })
        .publish(&env);

        // Emit TrialStarted if trial is active
        if sub.trial_data.ends_at > 0 {
            (TrialStarted {
                subscription_id: sub_id,
                trial_ends_at: sub.trial_data.ends_at,
            })
            .publish(&env);
        }

        Ok(sub_id)
    }

    /// Create a subscription plan (#951): a merchant-defined recurring price that
    /// customers subscribe to with `subscribe_to_plan`, so the amount, token and
    /// interval are set once instead of on every subscription.
    ///
    /// `trial_seconds` is the free trial granted to each new subscriber (0 = none)
    /// and may not exceed `MAX_TRIAL_DURATION`. Returns the new plan id.
    ///
    /// # Errors
    /// `InvalidCurrency`, `InvalidAmount` if `amount` is not positive,
    /// `InvalidInterval` if `interval` is 0, `MetadataTooLarge`,
    /// `MaxTrialDurationExceeded`, or the merchant registry / pause errors.
    pub fn create_plan(
        env: Env,
        merchant: Address,
        token: Address,
        currency: Currency,
        amount: i128,
        interval: u64,
        trial_seconds: u64,
        metadata: String,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_plan")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        Self::require_registered_merchant(&env, &merchant)?;
        merchant.require_auth();

        if !PaymentContract::is_valid_currency(&currency) {
            return Err(Error::Basic(BasicError::InvalidCurrency));
        }
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        if interval == 0 {
            return Err(Error::Basic(BasicError::InvalidInterval));
        }
        if metadata.len() > MAX_METADATA_SIZE {
            return Err(Error::Basic(BasicError::MetadataTooLarge));
        }
        if trial_seconds > MAX_TRIAL_DURATION {
            return Err(Error::Subscription(
                SubscriptionError::MaxTrialDurationExceeded,
            ));
        }

        let counter: u64 = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::PlanCounter))
            .unwrap_or(0);
        let plan_id = counter + 1;

        let plan = SubscriptionPlan {
            id: plan_id,
            merchant: merchant.clone(),
            token: token.clone(),
            currency,
            amount,
            interval,
            trial_seconds,
            metadata,
            active: true,
            created_at: env.ledger().timestamp(),
        };
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Plan(plan_id)),
            &plan,
        );
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::PlanCounter),
            &plan_id,
        );

        // Index by merchant
        let count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::MerchantPlanCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        let page_key = DataKey::Merchant(MerchantDataKey::MerchantPlanPage(
            merchant.clone(),
            count / PLAN_PAGE_SIZE,
        ));
        let mut page: Vec<u64> = env.store().get(&page_key).unwrap_or_else(|| Vec::new(&env));
        page.push_back(plan_id);
        env.store().set(&page_key, &page);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::MerchantPlanCount(merchant.clone())),
            &(count + 1),
        );

        (PlanCreated {
            plan_id,
            merchant,
            token,
            amount,
            interval,
            trial_seconds,
        })
        .publish(&env);

        Ok(plan_id)
    }

    /// Returns the plan with `plan_id` (#951). Errors with `PlanNotFound`.
    pub fn get_plan(env: Env, plan_id: u64) -> Result<SubscriptionPlan, Error> {
        Self::load_plan(&env, plan_id)
    }

    /// Plan ids created by `merchant` on the requested page (100 per page, oldest
    /// first). Deactivated plans remain listed (#951).
    pub fn get_merchant_plans(env: Env, merchant: Address, page: u64) -> Vec<u64> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::MerchantPlanPage(
                merchant, page,
            )))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Deactivates a plan (#951). `subscribe_to_plan` then rejects new subscribers
    /// with `PlanInactive`. Subscriptions already created from the plan are not
    /// affected and keep billing.
    ///
    /// # Errors
    /// `PlanNotFound` if the plan does not exist, `Unauthorized` if `merchant` did
    /// not create it, `PlanInactive` if it is already deactivated.
    pub fn deactivate_plan(env: Env, merchant: Address, plan_id: u64) -> Result<(), Error> {
        merchant.require_auth();
        let mut plan = Self::load_plan(&env, plan_id)?;
        if plan.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if !plan.active {
            return Err(Error::Plan(PlanError::PlanInactive));
        }
        plan.active = false;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Plan(plan_id)),
            &plan,
        );
        (PlanDeactivated { plan_id, merchant }).publish(&env);
        Ok(())
    }

    /// Subscribes `customer` to an active plan (#951). The subscription takes the
    /// plan's amount, token, interval, trial and metadata, and records `plan_id`
    /// (see `get_subscription_plan`). Returns the new subscription id.
    ///
    /// # Errors
    /// `PlanNotFound`, `PlanInactive` if the plan is deactivated, or the same
    /// pause / registry / validation errors as `create_subscription`.
    pub fn subscribe_to_plan(env: Env, customer: Address, plan_id: u64) -> Result<u64, Error> {
        Self::require_not_paused(&env, "subscribe_to_plan")?;
        let plan = Self::load_plan(&env, plan_id)?;
        Self::require_merchant_not_paused(&env, &plan.merchant)?;
        Self::require_registered_merchant(&env, &plan.merchant)?;
        if !plan.active {
            return Err(Error::Plan(PlanError::PlanInactive));
        }
        customer.require_auth();

        let sub_id = Self::insert_subscription(
            env.clone(),
            customer,
            plan.merchant,
            plan.amount,
            plan.token,
            plan.currency,
            plan.interval,
            0,
            0,
            plan.metadata,
            plan.trial_seconds,
        )?;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::SubscriptionPlanId(sub_id)),
            &plan_id,
        );
        Ok(sub_id)
    }

    /// The plan `subscription_id` was created from, or `None` if it was created
    /// directly with `create_subscription` (#951).
    pub fn get_subscription_plan(env: Env, subscription_id: u64) -> Option<u64> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::SubscriptionPlanId(
                subscription_id,
            )))
    }

    fn load_plan(env: &Env, plan_id: u64) -> Result<SubscriptionPlan, Error> {
        let plan: SubscriptionPlan = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Plan(plan_id)))
            .ok_or(Error::Plan(PlanError::PlanNotFound))?;
        Ok(plan)
    }

    /// Extend the trial period for a subscription. Only callable by the merchant before the trial expires.
    /// The total trial duration cannot exceed `MAX_TRIAL_DURATION`.
    pub fn extend_trial(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        additional_seconds: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;

        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if sub.trial_data.ends_at == 0 {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let now = env.ledger().timestamp();
        if now >= sub.trial_data.ends_at {
            return Err(Error::Subscription(SubscriptionError::TrialExpired));
        }

        let new_total = sub
            .trial_data
            .period_seconds
            .checked_add(additional_seconds)
            .ok_or(Error::Subscription(
                SubscriptionError::MaxTrialDurationExceeded,
            ))?;

        if new_total > MAX_TRIAL_DURATION {
            return Err(Error::Subscription(
                SubscriptionError::MaxTrialDurationExceeded,
            ));
        }

        sub.trial_data.ends_at = sub
            .trial_data
            .ends_at
            .checked_add(additional_seconds)
            .ok_or(Error::Subscription(
                SubscriptionError::MaxTrialDurationExceeded,
            ))?;
        sub.trial_data.period_seconds = new_total;

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        Ok(())
    }

    /// Execute the next recurring payment for a subscription.
    /// Anyone (typically an off-chain keeper / cron) may call this once the
    /// payment is due. It handles retry logic internally.
    pub fn execute_recurring_payment(env: Env, subscription_id: u64) -> Result<(), Error> {
        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        let now = env.ledger().timestamp();

        // issue #667: auto-resume a paused subscription that has exceeded max_pause_seconds
        if sub.status == SubscriptionStatus::Paused
            && sub.pause_data.max_pause_seconds > 0
            && now >= sub.pause_data.last_paused_at + sub.pause_data.max_pause_seconds
        {
            let pause_duration = now - sub.pause_data.last_paused_at;
            let old_next_payment_at = sub.next_payment_at;
            sub.pause_data.total_pause_duration += pause_duration;
            sub.next_payment_at += pause_duration;
            if sub.ends_at > 0 {
                sub.ends_at += pause_duration;
            }
            sub.status = SubscriptionStatus::Active;
            Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
            Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);
            (SubscriptionResumed {
                subscription_id,
                next_payment_at: sub.next_payment_at,
            })
            .publish(&env);
            // Re-read updated sub before continuing normal flow
            sub = env
                .store()
                .get(&DataKey::Subscription(SubscriptionKey::Data(
                    subscription_id,
                )))
                .unwrap();
        }

        // Issue #967: a renewal held for approval is not charged. Once the grace
        // period passes without approval it enters the dunning flow.
        if sub.status == SubscriptionStatus::AwaitingApproval {
            let pending: PendingRenewal = env
                .store()
                .get(&DataKey::Subscription(SubscriptionKey::PendingRenewal(
                    subscription_id,
                )))
                .ok_or(Error::Subscription(SubscriptionError::NotAwaitingApproval))?;

            if now < pending.grace_ends_at {
                return Err(Error::Subscription(
                    SubscriptionError::RenewalAwaitingApproval,
                ));
            }

            PaymentContract::enter_dunning(
                &env,
                subscription_id,
                String::from_str(&env, "Renewal not approved"),
            );

            (RecurringPaymentFailed {
                subscription_id,
                retry_count: sub.retry_count + 1,
            })
            .publish(&env);

            return Ok(());
        }

        // InDunning path: enforce on-chain backoff before retrying
        if sub.status == SubscriptionStatus::InDunning {
            let mut dunning: DunningState = env
                .store()
                .get(&DataKey::State(StateDataKey::DunningState(subscription_id)))
                .ok_or(Error::Subscription(SubscriptionError::DunningNotFound))?;

            if now < dunning.next_retry_at {
                return Err(Error::Subscription(SubscriptionError::RetryTooEarly));
            }

            // Check merchant account is not paused
            let merchant_paused: bool = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::MerchantPaused(
                    sub.merchant.clone(),
                )))
                .unwrap_or(false);
            if merchant_paused {
                return Err(Error::Subscription(SubscriptionError::MerchantPaused));
            }
            Self::require_registered_merchant(&env, &sub.merchant)?;

            // Check customer spend limit (#282)
            let gross_amount = PaymentContract::get_discounted_subscription_amount(
                &env,
                subscription_id,
                Self::renewal_amount(&env, &sub)?,
            );
            // issue #753: deduct any seat-proration credit
            let seat_credit = Self::get_subscription_seat_credit(env.clone(), subscription_id);
            let seat_used = seat_credit.min(gross_amount).max(0);
            // issue #975: then any merchant-issued service credit
            let merchant_used = Self::get_subscription_credit(env.clone(), subscription_id)
                .min(gross_amount - seat_used)
                .max(0);
            let credit_used = seat_used + merchant_used;
            let charge_amount = gross_amount - credit_used;
            if PaymentContract::check_and_update_spend_limit(&env, &sub.customer, charge_amount)
                .is_err()
            {
                return Err(Error::Feature(FeatureError::SpendLimitExceeded));
            }

            let token_client = token::Client::new(&env, &sub.token);
            let contract_address = env.current_contract_address();
            // Issue #967: a dunning retry may not charge a renewal held above the ceiling
            let held = Self::renewal_held(&env, subscription_id, charge_amount);
            let transfer_ok = !held
                && ((credit_used > 0 && charge_amount == 0)
                    || token_client
                        .try_transfer_from(
                            &contract_address,
                            &sub.customer,
                            &sub.merchant,
                            &charge_amount,
                        )
                        .is_ok());

            if transfer_ok {
                Self::set_subscription_seat_credit(
                    &env,
                    subscription_id,
                    seat_credit - credit_used,
                );
                Self::clear_pending_renewal(&env, subscription_id);
                sub.payment_count += 1;
                sub.retry_count = 0;
                let old_next_payment_at = sub.next_payment_at;
                sub.next_payment_at += sub.interval;
                sub.status = SubscriptionStatus::Active;

                if sub.ends_at > 0 && sub.next_payment_at >= sub.ends_at {
                    sub.status = SubscriptionStatus::Expired;
                }

                Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
                Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);

                env.store().set(
                    &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                    &sub,
                );
                Self::sync_subscription_mrr(&env, subscription_id, &sub);
                env.store()
                    .remove(&DataKey::State(StateDataKey::DunningState(subscription_id)));

                (DunningResolved {
                    subscription_id,
                    resolved_at: now,
                })
                .publish(&env);

                (RecurringPaymentExecuted {
                    subscription_id,
                    payment_count: sub.payment_count,
                    amount: charge_amount,
                    next_payment_at: sub.next_payment_at,
                })
                .publish(&env);
            } else {
                dunning.retry_count += 1;
                dunning.last_failed_at = now;

                if dunning.retry_count >= dunning.max_retries {
                    sub.status = SubscriptionStatus::Suspended;
                    env.store().set(
                        &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                        &sub,
                    );
                    Self::sync_subscription_mrr(&env, subscription_id, &sub);
                    env.store().set(
                        &DataKey::State(StateDataKey::DunningState(subscription_id)),
                        &dunning,
                    );

                    (SubscriptionSuspended {
                        subscription_id,
                        reason: String::from_str(&env, "Maximum retries exceeded"),
                    })
                    .publish(&env);

                    return Ok(());
                }

                // Exponential backoff: backoff_seconds * 2^retry_count
                dunning.next_retry_at = now + (dunning.backoff_seconds << dunning.retry_count);
                env.store().set(
                    &DataKey::State(StateDataKey::DunningState(subscription_id)),
                    &dunning,
                );

                (RecurringPaymentFailed {
                    subscription_id,
                    retry_count: dunning.retry_count as u64,
                })
                .publish(&env);

                return Ok(());
            }

            return Ok(());
        }

        // Must be Active for the normal payment path
        if sub.status != SubscriptionStatus::Active {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }

        // Check subscription has not ended
        if sub.ends_at > 0 && now >= sub.ends_at {
            sub.status = SubscriptionStatus::Expired;
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);
            return Err(Error::Subscription(SubscriptionError::Ended));
        }

        // Check merchant account is not paused
        let merchant_paused: bool = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::MerchantPaused(
                sub.merchant.clone(),
            )))
            .unwrap_or(false);
        if merchant_paused {
            return Err(Error::Subscription(SubscriptionError::MerchantPaused));
        }
        Self::require_registered_merchant(&env, &sub.merchant)?;

        // Check payment is due
        if now < sub.next_payment_at {
            return Err(Error::Subscription(SubscriptionError::PaymentNotDue));
        }

        // Skip charge if still within trial period
        if sub.trial_data.ends_at > 0 && now < sub.trial_data.ends_at {
            let old_next_payment_at = sub.next_payment_at;
            sub.next_payment_at += sub.interval;
            Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
            Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);
            return Ok(());
        }

        // Check customer spend limit (#282)
        let gross_amount = PaymentContract::get_discounted_subscription_amount(
            &env,
            subscription_id,
            Self::renewal_amount(&env, &sub)?,
        );
        // issue #753: deduct any seat-proration credit
        let seat_credit = Self::get_subscription_seat_credit(env.clone(), subscription_id);
        let seat_used = seat_credit.min(gross_amount).max(0);
        // issue #975: then any merchant-issued service credit
        let merchant_used = Self::get_subscription_credit(env.clone(), subscription_id)
            .min(gross_amount - seat_used)
            .max(0);
        let credit_used = seat_used + merchant_used;
        let charge_amount = gross_amount - credit_used;

        // Issue #967: hold a renewal above the customer's ceiling until it is approved
        if Self::renewal_held(&env, subscription_id, charge_amount) {
            let grace_ends_at = now + RENEWAL_APPROVAL_GRACE_SECONDS;
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::PendingRenewal(subscription_id)),
                &PendingRenewal {
                    grace_ends_at,
                    approved: false,
                },
            );
            sub.status = SubscriptionStatus::AwaitingApproval;
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);

            (RenewalAwaitingApproval {
                subscription_id,
                amount: charge_amount,
                max_amount: Self::get_renewal_ceiling(env.clone(), subscription_id).unwrap_or(0),
                approval_deadline: grace_ends_at,
            })
            .publish(&env);

            return Ok(());
        }

        if PaymentContract::check_and_update_spend_limit(&env, &sub.customer, charge_amount)
            .is_err()
        {
            return Err(Error::Feature(FeatureError::SpendLimitExceeded));
        }

        // Issue #680: apply pending token change at the start of each new cycle
        if let Some(pending_token) =
            env.store()
                .get::<Address>(&DataKey::Subscription(SubscriptionKey::NextToken(
                    subscription_id,
                )))
        {
            sub.token = pending_token;
            env.store()
                .remove(&DataKey::Subscription(SubscriptionKey::NextToken(
                    subscription_id,
                )));
        }

        // Attempt token transfer
        let token_client = token::Client::new(&env, &sub.token);
        let contract_address = env.current_contract_address();

        let transfer_ok = (credit_used > 0 && charge_amount == 0)
            || token_client
                .try_transfer_from(
                    &contract_address,
                    &sub.customer,
                    &sub.merchant,
                    &charge_amount,
                )
                .is_ok();

        if transfer_ok {
            Self::set_subscription_seat_credit(&env, subscription_id, seat_credit - credit_used);
            Self::clear_pending_renewal(&env, subscription_id);

            // Mark converted on first post-trial charge
            if sub.trial_data.ends_at > 0 && !sub.trial_data.converted {
                sub.trial_data.converted = true;
                (TrialConverted {
                    subscription_id,
                    converted_at: now,
                })
                .publish(&env);
            }

            sub.payment_count += 1;
            sub.retry_count = 0;
            let old_next_payment_at = sub.next_payment_at;
            sub.next_payment_at += sub.interval;
            Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
            Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);

            // issue #664: honour scheduled cancellation — mark Cancelled after this final charge
            if sub.cancel_at_period_end {
                sub.status = SubscriptionStatus::Cancelled;
                env.store().set(
                    &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                    &sub,
                );
                Self::sync_subscription_mrr(&env, subscription_id, &sub);
                Self::remove_from_merchant_active_subscriptions(
                    &env,
                    &sub.merchant,
                    subscription_id,
                );
                // Issue #770: a scheduled end-of-period cancellation still
                // counts as churn for the merchant.
                PaymentContract::record_churn(
                    &env,
                    &sub.merchant,
                    &CancellationReason::Unspecified,
                );
                env.store().set(
                    &DataKey::Subscription(SubscriptionKey::CancellationReason(subscription_id)),
                    &CancellationReason::Unspecified,
                );
                (RecurringPaymentExecuted {
                    subscription_id,
                    payment_count: sub.payment_count,
                    amount: charge_amount,
                    next_payment_at: sub.next_payment_at,
                })
                .publish(&env);
                (SubscriptionCancelled {
                    subscription_id,
                    cancelled_by: sub.customer.clone(),
                })
                .publish(&env);
                return Ok(());
            }

            // Auto-expire when duration is reached
            if sub.ends_at > 0 && sub.next_payment_at >= sub.ends_at {
                sub.status = SubscriptionStatus::Expired;
            }

            // issue #665: apply an accepted price proposal once effective_from is reached
            // issue #906: deferred while the subscription is price-locked
            if let Some(proposal) = env
                .store()
                .get::<SubscriptionPriceProposal>(&DataKey::Subscription(
                    SubscriptionKey::PriceProposal(subscription_id),
                ))
                .filter(|p| {
                    p.accepted && PaymentContract::price_lock_end(&env, &sub, now).is_none()
                })
            {
                let effective = if proposal.effective_from == 0 {
                    now
                } else {
                    proposal.effective_from
                };
                if now >= effective {
                    sub.amount = proposal.new_amount;
                    // issue #753: on a seat-based subscription the new price is per seat
                    let seats_key = DataKey::Subscription(SubscriptionKey::Seats(subscription_id));
                    if let Some(mut seats) = env.store().get::<SubscriptionSeats>(&seats_key) {
                        seats.unit_amount = proposal.new_amount;
                        sub.amount = proposal.new_amount.saturating_mul(seats.quantity as i128);
                        env.store().set(&seats_key, &seats);
                    }
                    env.store()
                        .remove(&DataKey::Subscription(SubscriptionKey::PriceProposal(
                            subscription_id,
                        )));
                }
            }

            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);

            (RecurringPaymentExecuted {
                subscription_id,
                payment_count: sub.payment_count,
                amount: charge_amount,
                next_payment_at: sub.next_payment_at,
            })
            .publish(&env);
        } else {
            // Failed payment — enter dunning instead of immediate cancellation
            PaymentContract::enter_dunning(
                &env,
                subscription_id,
                String::from_str(&env, "Payment transfer failed"),
            );

            (RecurringPaymentFailed {
                subscription_id,
                retry_count: sub.retry_count + 1,
            })
            .publish(&env);

            return Ok(());
        }

        Ok(())
    }

    /// Issue #772: Execute recurring payments for multiple subscriptions in a single transaction.
    /// This allows keepers to batch-process multiple due subscriptions efficiently.
    /// A failure on one item does not revert the others.
    ///
    /// # Arguments
    /// * `subscription_ids` - Vector of subscription IDs to process.
    ///
    /// # Returns
    /// A vector of results, one per subscription ID, indicating success or failure.
    ///
    /// # Errors
    /// - `InvalidInput` if the batch is empty or exceeds the configured limit.
    pub fn execute_recurring_payments_batch(
        env: Env,
        subscription_ids: Vec<u64>,
    ) -> Result<Vec<BatchRecurringPaymentResult>, Error> {
        let len = subscription_ids.len();
        let batch_limit = Self::get_recurring_batch_limit(env.clone());

        if len == 0 || len > batch_limit {
            return Err(Error::Basic(BasicError::InvalidInput));
        }

        let mut results = Vec::new(&env);

        for i in 0..len {
            let subscription_id = subscription_ids.get(i).unwrap();

            let result = match Self::execute_recurring_payment(env.clone(), subscription_id) {
                Ok(_) => BatchRecurringPaymentResult {
                    subscription_id,
                    success: true,
                    error_code: 0,
                },
                Err(e) => {
                    let error_code = Self::error_to_code(&e);
                    BatchRecurringPaymentResult {
                        subscription_id,
                        success: false,
                        error_code,
                    }
                }
            };

            results.push_back(result);
        }

        Ok(results)
    }

    /// Helper function to map errors to numeric codes for batch results.
    fn error_to_code(error: &Error) -> u32 {
        match error {
            Error::Basic(BasicError::Unauthorized) => 1,
            Error::Basic(BasicError::InvalidInput) => 2,
            Error::Basic(BasicError::NotFound) => 3,
            Error::Subscription(SubscriptionError::NotFound) => 10,
            Error::Subscription(SubscriptionError::NotActive) => 11,
            Error::Subscription(SubscriptionError::PaymentNotDue) => 12,
            Error::Subscription(SubscriptionError::Ended) => 13,
            Error::Subscription(SubscriptionError::MerchantPaused) => 14,
            Error::Subscription(SubscriptionError::RetryTooEarly) => 15,
            Error::Subscription(SubscriptionError::DunningNotFound) => 16,
            Error::Feature(FeatureError::SpendLimitExceeded) => 20,
            _ => 999, // Unknown error
        }
    }

    /// Creates a new metered (usage-based) subscription.
    ///
    /// The merchant authorises creation. Usage is reported separately via `report_usage`
    /// and billed via `execute_metered_billing`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant creating the subscription.
    /// * `customer` - The customer being subscribed.
    /// * `price_per_unit` - The cost per usage unit in token base units.
    /// * `unit_name` - A human-readable name for the usage unit (e.g., "API calls").
    /// * `token` - The payment token address.
    /// * `billing_cap` - Optional maximum billable amount per billing cycle.
    /// * `max_units_per_period` - Optional maximum number of units that can be accumulated per period.
    ///
    /// # Returns
    /// The metered subscription ID on success.
    ///
    /// # Errors
    /// - `Unauthorized` if the caller is not the merchant.
    pub fn create_metered_subscription(
        env: Env,
        merchant: Address,
        customer: Address,
        price_per_unit: i128,
        unit_name: String,
        token: Address,
        billing_cap: Option<i128>,
        max_units_per_period: Option<u64>,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_metered_subscription")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        Self::require_registered_merchant(&env, &merchant)?;
        merchant.require_auth();

        let counter: u64 = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::MeteredCounter))
            .unwrap_or(0);
        let sub_id = counter + 1;

        let now = env.ledger().timestamp();

        let sub = MeteredSubscription {
            subscription_id: sub_id,
            merchant,
            customer,
            token,
            price_per_unit,
            unit_name,
            accumulated_units: 0,
            billing_cap,
            last_reset_at: now,
            max_units_per_period,
        };

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Metered(sub_id)),
            &sub,
        );
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::MeteredCounter),
            &sub_id,
        );

        Ok(sub_id)
    }

    /// Reports usage units for a metered subscription.
    ///
    /// The reported units are accumulated until the next billing cycle.
    ///
    /// # Arguments
    /// * `merchant` - The merchant authorizing the usage report (must own the subscription).
    /// * `subscription_id` - The metered subscription to report usage for.
    /// * `units` - The number of usage units to add to the accumulator.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// - `MeteredNotFound` if the subscription does not exist.
    /// - `Unauthorized` if the caller is not the subscription's merchant.
    /// - `UsageCapExceeded` if adding the units would exceed `max_units_per_period`.
    pub fn report_usage(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        units: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let mut sub: MeteredSubscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Metered(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::MeteredNotFound))?;

        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if let Some(max_units) = sub.max_units_per_period {
            if sub.accumulated_units.saturating_add(units) > max_units {
                return Err(Error::Subscription(SubscriptionError::UsageCapExceeded));
            }
        }

        sub.accumulated_units = sub.accumulated_units.saturating_add(units);

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Metered(subscription_id)),
            &sub,
        );

        (UsageReported {
            subscription_id,
            units,
            accumulated: sub.accumulated_units,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns the current usage state of a metered subscription.
    ///
    /// # Arguments
    /// * `subscription_id` - The metered subscription to query.
    ///
    /// # Returns
    /// The `MeteredSubscription` containing accumulated units, billing cap, and other usage data.
    ///
    /// # Panics
    /// Panics if the metered subscription is not found.
    pub fn get_current_usage(env: Env, subscription_id: u64) -> MeteredSubscription {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::Metered(
                subscription_id,
            )))
            .expect("MeteredSubscription not found")
    }

    /// Sets or updates the billing cap for a metered subscription.
    ///
    /// The billing cap limits the maximum amount that can be charged per billing cycle.
    ///
    /// # Arguments
    /// * `merchant` - The merchant authorizing the update (must own the subscription).
    /// * `subscription_id` - The metered subscription to update.
    /// * `cap` - The new billing cap amount in token base units.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// - `MeteredNotFound` if the subscription does not exist.
    /// - `Unauthorized` if the caller is not the subscription's merchant.
    pub fn set_billing_cap(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        cap: i128,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let mut sub: MeteredSubscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Metered(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::MeteredNotFound))?;

        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        sub.billing_cap = Some(cap);

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Metered(subscription_id)),
            &sub,
        );

        Ok(())
    }

    /// Sets the graduated price tiers for a metered subscription (Issue #953).
    ///
    /// Once set, usage is priced by these tiers instead of `price_per_unit`. Tiers are
    /// applied cumulatively to the units pending at billing time, and `billing_cap` is
    /// still applied after tier pricing.
    ///
    /// # Arguments
    /// * `merchant` - The merchant authorizing the update (must own the subscription).
    /// * `subscription_id` - The metered subscription to update.
    /// * `tiers` - Non-empty, ascending tiers. Every tier except the last must have
    ///   `up_to_units: Some(n)` with `n` greater than the previous tier's bound; the last
    ///   tier must have `up_to_units: None`. Prices must be non-negative.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// - `MeteredNotFound` if the subscription does not exist.
    /// - `Unauthorized` if the caller is not the subscription's merchant.
    /// - `InvalidPriceTiers` if the tiers are empty, unordered, unbounded before the last tier, or have a negative price.
    pub fn set_metered_price_tiers(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        tiers: Vec<MeteredPriceTier>,
    ) -> Result<(), Error> {
        merchant.require_auth();

        let sub: MeteredSubscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Metered(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::MeteredNotFound))?;

        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let tier_count = tiers.len();
        if tier_count == 0 {
            return Err(Error::FeatureExt(FeatureExtError::InvalidPriceTiers));
        }
        let mut floor: u64 = 0;
        for (i, tier) in tiers.iter().enumerate() {
            if tier.price_per_unit < 0 {
                return Err(Error::FeatureExt(FeatureExtError::InvalidPriceTiers));
            }
            let is_last = i as u32 + 1 == tier_count;
            match tier.up_to_units {
                Some(upper) if !is_last && upper > floor => floor = upper,
                None if is_last => {}
                _ => return Err(Error::FeatureExt(FeatureExtError::InvalidPriceTiers)),
            }
        }

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::MeteredTiers(subscription_id)),
            &tiers,
        );

        (MeteredPriceTiersSet {
            subscription_id,
            tier_count,
        })
        .publish(&env);

        Ok(())
    }

    /// Previews the charge for `units` on a metered subscription without moving funds.
    ///
    /// Uses the same pricing as `execute_metered_billing` (tiers if set, otherwise
    /// `price_per_unit`) and applies `billing_cap` if set, so the result equals what
    /// billing would charge for that many pending units. Does not check pause state or
    /// the customer's allowance, and emits no events.
    ///
    /// # Arguments
    /// * `subscription_id` - The metered subscription to quote.
    /// * `units` - The number of pending units to price.
    ///
    /// # Returns
    /// The amount that would be charged, in token base units.
    ///
    /// # Errors
    /// - `MeteredNotFound` if the subscription does not exist.
    /// - `BillingOverflow` if pricing the units overflows `i128`.
    pub fn quote_metered_charge(env: Env, subscription_id: u64, units: u64) -> Result<i128, Error> {
        let sub: MeteredSubscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Metered(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::MeteredNotFound))?;

        let mut amount = Self::metered_charge(&env, subscription_id, sub.price_per_unit, units)?;
        if let Some(cap) = sub.billing_cap {
            if amount > cap {
                amount = cap;
            }
        }
        Ok(amount)
    }

    /// Internal: the uncapped charge for `units` on a metered subscription.
    ///
    /// Without tiers this is `units × price_per_unit`. With tiers, each tier prices the
    /// slice of units that falls inside its range. All multiplication and addition is checked.
    fn metered_charge(
        env: &Env,
        subscription_id: u64,
        price_per_unit: i128,
        units: u64,
    ) -> Result<i128, Error> {
        let overflow = || Error::Payment(PaymentError::BillingOverflow);

        let tiers: Option<Vec<MeteredPriceTier>> =
            env.store()
                .get(&DataKey::Subscription(SubscriptionKey::MeteredTiers(
                    subscription_id,
                )));
        let Some(tiers) = tiers else {
            return (units as i128)
                .checked_mul(price_per_unit)
                .ok_or_else(overflow);
        };

        let mut amount: i128 = 0;
        let mut floor: u64 = 0;
        for tier in tiers.iter() {
            if units <= floor {
                break;
            }
            let ceiling = tier.up_to_units.unwrap_or(u64::MAX);
            let tier_units = units.min(ceiling) - floor;
            let tier_amount = (tier_units as i128)
                .checked_mul(tier.price_per_unit)
                .ok_or_else(overflow)?;
            amount = amount.checked_add(tier_amount).ok_or_else(overflow)?;
            floor = ceiling;
        }
        Ok(amount)
    }

    /// Executes a billing cycle for a metered subscription.
    ///
    /// Calculates the total charge from accumulated units × price per unit, or from the
    /// graduated tiers if set via `set_metered_price_tiers` (capped by `billing_cap` if set),
    /// transfers the amount from the customer to the merchant, and resets the usage accumulator.
    ///
    /// # Arguments
    /// * `subscription_id` - The metered subscription to bill.
    ///
    /// # Returns
    /// The total amount charged on success, or `0` if no usage was accumulated.
    ///
    /// # Errors
    /// - `MeteredNotFound` if the subscription does not exist.
    /// - `BillingOverflow` if the multiplication of units × price overflows.
    pub fn execute_metered_billing(env: Env, subscription_id: u64) -> Result<i128, Error> {
        let mut sub: MeteredSubscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Metered(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::MeteredNotFound))?;

        Self::require_merchant_not_paused(&env, &sub.merchant)?;

        let units_billed = sub.accumulated_units;
        if units_billed == 0 {
            return Ok(0);
        }

        let mut amount =
            Self::metered_charge(&env, subscription_id, sub.price_per_unit, units_billed)?;

        let mut cap_hit = false;

        if let Some(cap) = sub.billing_cap {
            if amount > cap {
                amount = cap;
                cap_hit = true;
            }
        }

        let token_client = token::Client::new(&env, &sub.token);
        let contract_address = env.current_contract_address();
        token_client.transfer_from(&contract_address, &sub.customer, &sub.merchant, &amount);

        sub.accumulated_units = 0;
        sub.last_reset_at = env.ledger().timestamp();

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Metered(subscription_id)),
            &sub,
        );

        if cap_hit {
            (BillingCapReached {
                subscription_id,
                cap: sub.billing_cap.unwrap_or(0),
            })
            .publish(&env);
        }

        (MeteredBillingExecuted {
            subscription_id,
            amount,
            units_billed,
        })
        .publish(&env);

        Ok(amount)
    }

    /// Cancel a subscription. Only the customer, merchant, or admin may call this.
    ///
    /// The cancellation is recorded as `CancellationReason::Unspecified` in the
    /// merchant's churn analytics (#770).
    pub fn cancel_subscription(
        env: Env,
        caller: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        PaymentContract::cancel_subscription_with_reason(
            env,
            caller,
            subscription_id,
            CancellationReason::Unspecified,
        )
    }

    /// Cancels a subscription and records why it was cancelled (#770).
    ///
    /// Merchants can then see *why* customers churn: the reason is counted per
    /// merchant and can be read back with `get_churn_analytics`.
    ///
    /// # Arguments
    /// * `caller` - The customer, merchant or admin cancelling the subscription (must authorize)
    /// * `subscription_id` - The subscription to cancel
    /// * `reason_code` - Why the subscription is being cancelled
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if the subscription does not exist, the
    /// caller is not authorized to cancel it, or the subscription is already
    /// cancelled or expired.
    pub fn cancel_subscription_with_reason(
        env: Env,
        caller: Address,
        subscription_id: u64,
        reason_code: CancellationReason,
    ) -> Result<(), Error> {
        caller.require_auth();

        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        let config: Option<MultiSigConfig> =
            env.store().get(&DataKey::Config(ConfigKey::MultiSigConfig));

        let is_authorized = sub.customer == caller
            || sub.merchant == caller
            || config.is_some_and(|c| c.admins.contains(&caller));

        if !is_authorized {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if sub.status == SubscriptionStatus::Cancelled || sub.status == SubscriptionStatus::Expired
        {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Issue #968: only the customer pays the early cancellation fee. Merchant and
        // admin cancellations are never penalised. The fee is pulled before any state
        // changes, so a failed payment leaves the subscription active.
        if caller == sub.customer {
            let fee = Self::early_cancellation_fee_due(&env, &sub);
            if fee > 0 {
                let contract_address = env.current_contract_address();
                let transferred = token::Client::new(&env, &sub.token).try_transfer_from(
                    &contract_address,
                    &sub.customer,
                    &sub.merchant,
                    &fee,
                );
                if !matches!(transferred, Ok(Ok(()))) {
                    return Err(Error::Subscription(
                        SubscriptionError::EarlyCancellationFeeUnpaid,
                    ));
                }
                (EarlyCancellationFeeCharged {
                    subscription_id,
                    customer: sub.customer.clone(),
                    merchant: sub.merchant.clone(),
                    fee_amount: fee,
                })
                .publish(&env);
            }
        }

        sub.status = SubscriptionStatus::Cancelled;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);
        // Issue #770: remember the reason on the subscription itself.
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::CancellationReason(subscription_id)),
            &reason_code,
        );
        // Issue #770: count the cancellation for the merchant, per reason.
        PaymentContract::record_churn(&env, &sub.merchant, &reason_code);

        Self::remove_from_merchant_active_subscriptions(&env, &sub.merchant, subscription_id);

        // Emit TrialCancelled if cancelled during trial
        let now = env.ledger().timestamp();
        if sub.trial_data.ends_at > 0 && now < sub.trial_data.ends_at {
            (TrialCancelled {
                subscription_id,
                cancelled_at: now,
            })
            .publish(&env);
        }

        // Issue #681: prorated refund on mid-cycle cancellation
        let refund_flag: bool = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::RefundUnusedOnCancel(
                sub.merchant.clone(),
            )))
            .unwrap_or(false);

        if refund_flag && sub.interval > 0 && sub.amount > 0 {
            // Compute the unused portion of the current cycle.
            // `next_payment_at` is when the *next* charge is due; the current
            // cycle started at `next_payment_at - interval`.
            let cycle_start = sub.next_payment_at.saturating_sub(sub.interval);
            if now > cycle_start && now < sub.next_payment_at {
                let elapsed = now - cycle_start;
                // unused_fraction = (interval - elapsed) / interval
                // refund = amount * unused_fraction, rounded down (never more than charged)
                let unused_seconds = sub.interval - elapsed;
                // Use u128 arithmetic to avoid overflow
                let refund_amount = ((sub.amount as u128).saturating_mul(unused_seconds as u128)
                    / (sub.interval as u128)) as i128;

                if refund_amount > 0 && refund_amount <= sub.amount {
                    let token_client = token::Client::new(&env, &sub.token);
                    let contract_address = env.current_contract_address();
                    // Transfer from merchant back to customer (merchant must have allowance
                    // for the contract, or the contract pulls from merchant's balance).
                    // Best-effort: only emit and transfer if the transfer succeeds.
                    if token_client
                        .try_transfer_from(
                            &contract_address,
                            &sub.merchant,
                            &sub.customer,
                            &refund_amount,
                        )
                        .is_ok()
                    {
                        (SubscriptionProratedRefund {
                            subscription_id,
                            refund_amount,
                        })
                        .publish(&env);
                    }
                }
            }
        }

        (SubscriptionCancelled {
            subscription_id,
            cancelled_by: caller.clone(),
        })
        .publish(&env);

        // Issue #770: the reason the customer gave for leaving.
        (SubscriptionCancelledWithReason {
            subscription_id,
            cancelled_by: caller,
            reason: reason_code,
        })
        .publish(&env);

        Ok(())
    }

    /// Early cancellation fee owed if the customer cancels now (#968).
    ///
    /// Zero when there is no commitment, when `min_cycles` successful charges have
    /// already been made, or when the subscription is already cancelled or expired.
    fn early_cancellation_fee_due(env: &Env, sub: &Subscription) -> i128 {
        if sub.status == SubscriptionStatus::Cancelled || sub.status == SubscriptionStatus::Expired
        {
            return 0;
        }
        let commitment: Option<SubscriptionCommitment> = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Commitment(sub.id)));
        match commitment {
            Some(c) if sub.payment_count < c.min_cycles => c.early_cancel_fee,
            _ => 0,
        }
    }

    /// Records a subscription cancellation in the merchant's churn counters (#770).
    fn record_churn(env: &Env, merchant: &Address, reason: &CancellationReason) {
        let total: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::ChurnTotal(
                merchant.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::ChurnTotal(merchant.clone())),
            &(total + 1),
        );

        let count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::ChurnCount(
                merchant.clone(),
                reason.code(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::ChurnCount(merchant.clone(), reason.code())),
            &(count + 1),
        );
    }

    /// Returns the churn analytics of a merchant (#770).
    ///
    /// The counters are per merchant: `total_cancellations` is the number of
    /// subscriptions cancelled for this merchant and `by_reason` breaks the
    /// cancellations down by the reason that was given.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to report on.
    ///
    /// # Returns
    /// A `ChurnAnalytics` record. A merchant without cancellations gets a
    /// zero-valued record.
    pub fn get_churn_analytics(env: Env, merchant: Address) -> ChurnAnalytics {
        let total: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::ChurnTotal(
                merchant.clone(),
            )))
            .unwrap_or(0);

        let mut by_reason: Map<CancellationReason, u64> = Map::new(&env);
        for code in 0..=8u32 {
            let count: u64 = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::ChurnCount(
                    merchant.clone(),
                    code,
                )))
                .unwrap_or(0);
            if count > 0 {
                if let Some(reason) = CancellationReason::from_code(code) {
                    by_reason.set(reason, count);
                }
            }
        }

        ChurnAnalytics {
            merchant,
            total_cancellations: total,
            by_reason,
        }
    }

    /// Returns the reason a subscription was cancelled with, if any (#770).
    ///
    /// # Arguments
    /// * `subscription_id` - The subscription to inspect.
    ///
    /// # Returns
    /// `Some(reason)` when the subscription was cancelled, `None` otherwise.
    pub fn get_sub_cancel_reason(env: Env, subscription_id: u64) -> Option<CancellationReason> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::CancellationReason(
                subscription_id,
            )))
    }

    /// Returns the early cancellation fee the customer would pay if they cancelled
    /// now (#968). Read-only.
    ///
    /// # Arguments
    /// * `subscription_id` - The subscription to inspect.
    ///
    /// # Returns
    /// The fee in the subscription's token, or `0` when cancelling now is free.
    /// Returns `SubscriptionError::NotFound` if the subscription does not exist.
    pub fn get_early_cancellation_fee(env: Env, subscription_id: u64) -> Result<i128, Error> {
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        Ok(Self::early_cancellation_fee_due(&env, &sub))
    }

    /// Transfer a subscription to another customer.
    ///
    /// Allows the current customer to transfer their subscription to a new customer.
    /// The merchant can also authorize the transfer if needed.
    ///
    /// # Arguments
    /// * `caller` - The current customer or merchant authorizing the transfer.
    /// * `subscription_id` - The ID of the subscription to transfer.
    /// * `new_customer` - The address of the new customer to receive the subscription.
    ///
    /// # Errors
    /// Returns `SubscriptionNotFound` if the subscription doesn't exist.
    /// Returns `Unauthorized` if the caller is neither the customer nor the merchant.
    /// Returns `InvalidStatus` if the subscription is cancelled or expired.
    /// Returns `InvalidTransferRecipient` if the new customer is the same as the current customer.
    /// Returns `SubscriptionNotTransferable` if the subscription is in dunning or suspended status.
    pub fn transfer_subscription(
        env: Env,
        caller: Address,
        subscription_id: u64,
        new_customer: Address,
    ) -> Result<(), Error> {
        caller.require_auth();

        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        // Only customer or merchant can transfer
        let is_authorized = sub.customer == caller || sub.merchant == caller;
        if !is_authorized {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Cannot transfer cancelled or expired subscriptions
        if sub.status == SubscriptionStatus::Cancelled || sub.status == SubscriptionStatus::Expired
        {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Cannot transfer subscriptions in dunning or suspended status
        if sub.status == SubscriptionStatus::InDunning
            || sub.status == SubscriptionStatus::Suspended
        {
            return Err(Error::Subscription(
                SubscriptionError::SubscriptionNotTransferable,
            ));
        }

        // New customer must be different from current customer
        if sub.customer == new_customer {
            return Err(Error::Subscription(
                SubscriptionError::InvalidTransferRecipient,
            ));
        }

        let old_customer = sub.customer.clone();

        // Update subscription with new customer
        sub.customer = new_customer.clone();
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        // Update customer subscription indices
        // Remove from old customer's subscription list
        Self::remove_from_customer_subscriptions(&env, &old_customer, subscription_id);

        // Add to new customer's subscription list
        Self::add_to_customer_subscriptions(&env, &new_customer, subscription_id);

        // Transfer any dunning state to new customer if it exists
        if let Some(_dunning_state) = env
            .store()
            .get::<DunningState>(&DataKey::State(StateDataKey::DunningState(subscription_id)))
        {
            env.store()
                .remove(&DataKey::State(StateDataKey::DunningState(subscription_id)));
            // Clear dunning for clean transfer
        }

        (SubscriptionTransferred {
            subscription_id,
            from_customer: old_customer,
            to_customer: new_customer,
            transferred_by: caller,
            transferred_at: env.ledger().timestamp(),
        })
        .publish(&env);

        Ok(())
    }

    /// Pause an active subscription. Only the customer may pause.
    pub fn pause_subscription(
        env: Env,
        customer: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if sub.status != SubscriptionStatus::Active {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }

        let now = env.ledger().timestamp();

        // issue #667: enforce yearly pause count limit
        if sub.pause_data.max_pauses_per_year > 0 {
            let year_secs: u64 = 365 * 24 * 3600;
            if now >= sub.pause_data.year_window_start + year_secs {
                // roll window
                sub.pause_data.year_window_start = now;
                sub.pause_data.pauses_this_year = 0;
            }
            if sub.pause_data.pauses_this_year >= sub.pause_data.max_pauses_per_year {
                return Err(Error::Subscription(SubscriptionError::PauseLimitExceeded));
            }
        }

        // issue #667: enforce max pause duration (checked against next_payment_at so it can't
        // exceed the remaining billing cycle length if max_pause_seconds is small)
        if sub.pause_data.max_pause_seconds > 0 {
            let time_until_due = sub.next_payment_at.saturating_sub(now);
            if sub.pause_data.max_pause_seconds > time_until_due
                && sub.pause_data.max_pause_seconds < sub.interval
            {
                // max_pause_seconds is less than a full interval — flag but still allow;
                // the auto-resume check in execute_recurring_payment will enforce it.
                // Actual rejection only when max_pause_seconds is 0 (unlimited) — already handled above.
            }
            // Nothing to block at pause time; auto-resume on execute covers enforcement.
        }

        sub.status = SubscriptionStatus::Paused;
        sub.pause_data.last_paused_at = now;
        if sub.pause_data.max_pauses_per_year > 0 {
            sub.pause_data.pauses_this_year += 1;
        }
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        (SubscriptionPaused { subscription_id }).publish(&env);

        Ok(())
    }

    /// Resume a paused subscription. Resets `next_payment_at` from now.
    pub fn resume_subscription(
        env: Env,
        customer: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if sub.status != SubscriptionStatus::Paused {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        let now = env.ledger().timestamp();
        let pause_duration = now - sub.pause_data.last_paused_at;
        sub.pause_data.total_pause_duration += pause_duration;

        // Shift next billing date by pause duration
        let old_next_payment_at = sub.next_payment_at;
        sub.next_payment_at += pause_duration;
        Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
        Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);

        // Shift ends_at if it's a fixed-duration subscription
        if sub.ends_at > 0 {
            sub.ends_at += pause_duration;
        }

        if sub.pause_data.proration_enabled {
            // Proration formula: (Full Amount * Remaining Time in Cycle) / Cycle Duration
            let remaining_time = sub.next_payment_at - now;
            let prorated_amount = (sub.amount * remaining_time as i128) / sub.interval as i128;

            if prorated_amount > 0 {
                let merchant_paused: bool = env
                    .store()
                    .get(&DataKey::Merchant(MerchantDataKey::MerchantPaused(
                        sub.merchant.clone(),
                    )))
                    .unwrap_or(false);
                if merchant_paused {
                    return Err(Error::Subscription(SubscriptionError::MerchantPaused));
                }

                if PaymentContract::check_and_update_spend_limit(
                    &env,
                    &sub.customer,
                    prorated_amount,
                )
                .is_err()
                {
                    return Err(Error::Feature(FeatureError::SpendLimitExceeded));
                }

                let token_client = token::Client::new(&env, &sub.token);
                let contract_address = env.current_contract_address();
                let transfer_ok = token_client
                    .try_transfer_from(
                        &contract_address,
                        &sub.customer,
                        &sub.merchant,
                        &prorated_amount,
                    )
                    .is_ok();
                if !transfer_ok {
                    return Err(Error::Payment(PaymentError::TransferFailed));
                }

                sub.payment_count += 1;
            }

            (SubscriptionResumedProrated {
                subscription_id,
                pause_duration,
                new_next_billing_date: sub.next_payment_at,
                prorated_amount,
            })
            .publish(&env);
        } else {
            (SubscriptionResumed {
                subscription_id,
                next_payment_at: sub.next_payment_at,
            })
            .publish(&env);
        }

        sub.status = SubscriptionStatus::Active;

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        Ok(())
    }

    /// Caps how many billing cycles a merchant's customers may skip per
    /// subscription within a rolling year (#666). A cap of 0 disables skipping.
    /// Without a configured cap, skips are unlimited.
    ///
    /// # Arguments
    /// * `merchant` - The merchant configuring the cap (must authorize)
    /// * `max_skips_per_year` - Maximum skips per subscription per rolling 365 days
    pub fn set_skip_cap(env: Env, merchant: Address, max_skips_per_year: u32) {
        merchant.require_auth();
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::SkipCap(merchant.clone())),
            &max_skips_per_year,
        );
        (SkipCapSet {
            merchant,
            max_skips_per_year,
        })
        .publish(&env);
    }

    /// Returns the merchant's skip cap, or `None` if skips are uncapped (#666).
    pub fn get_skip_cap(env: Env, merchant: Address) -> Option<u32> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::SkipCap(merchant)))
    }

    /// Returns the skips a subscription has used in its current rolling year (#666).
    pub fn get_skip_usage(env: Env, subscription_id: u64) -> SubscriptionSkipUsage {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::SkipUsage(
                subscription_id,
            )))
            .unwrap_or(SubscriptionSkipUsage {
                window_start: 0,
                count: 0,
            })
    }

    /// Skips the next billing cycle of an active subscription without charging
    /// (#666). `next_payment_at` advances by exactly one `interval`; the
    /// subscription stays `Active`. Only the subscription's customer may skip.
    ///
    /// # Arguments
    /// * `customer` - The subscription's customer (must authorize)
    /// * `subscription_id` - The subscription to skip a cycle on
    ///
    /// # Returns
    /// `Ok(new_next_payment_at)` on success, or `SubscriptionError::NotFound`,
    /// `BasicError::Unauthorized`, `SubscriptionError::NotActive`, or
    /// `SubscriptionError::SkipCapExceeded` if the merchant's yearly cap is used up.
    pub fn skip_next_cycle(
        env: Env,
        customer: Address,
        subscription_id: u64,
    ) -> Result<u64, Error> {
        customer.require_auth();

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if sub.status != SubscriptionStatus::Active {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }

        let now = env.ledger().timestamp();
        let mut usage = PaymentContract::get_skip_usage(env.clone(), subscription_id);
        if usage.count == 0 || now >= usage.window_start + SKIP_WINDOW_SECONDS {
            usage = SubscriptionSkipUsage {
                window_start: now,
                count: 0,
            };
        }
        if let Some(cap) = PaymentContract::get_skip_cap(env.clone(), sub.merchant.clone()) {
            if usage.count >= cap {
                return Err(Error::Subscription(SubscriptionError::SkipCapExceeded));
            }
        }
        usage.count += 1;

        let skipped_payment_at = sub.next_payment_at;
        sub.next_payment_at += sub.interval;
        Self::deindex_due_subscription(&env, skipped_payment_at, subscription_id);
        Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::SkipUsage(subscription_id)),
            &usage,
        );

        (SubscriptionCycleSkipped {
            subscription_id,
            customer,
            skipped_payment_at,
            next_payment_at: sub.next_payment_at,
            skips_used: usage.count,
        })
        .publish(&env);

        Ok(sub.next_payment_at)
    }

    /// Read a single subscription.
    pub fn get_subscription(env: Env, subscription_id: u64) -> Subscription {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .expect("Subscription not found")
    }

    /// Paginated list of subscriptions for a customer.
    pub fn get_subscriptions_by_customer(
        env: Env,
        customer: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Subscription> {
        let total: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::SubscriptionCount(
                customer.clone(),
            )))
            .unwrap_or(0);

        let mut result = Vec::new(&env);
        let end = (offset + limit).min(total);

        for i in offset..end {
            if let Some(sub_id) =
                env.store()
                    .get::<u64>(&DataKey::Customer(CustomerDataKey::Subscriptions(
                        customer.clone(),
                        i,
                    )))
            {
                if let Some(sub) = env
                    .store()
                    .get::<Subscription>(&DataKey::Subscription(SubscriptionKey::Data(sub_id)))
                {
                    result.push_back(sub);
                }
            }
        }

        result
    }

    /// Spend summary over a customer's subscriptions billed in `token` (#964).
    ///
    /// Only `Active` subscriptions are counted; paused, cancelled, expired,
    /// in-dunning and suspended subscriptions are excluded. Returns
    /// `(active_count, monthly_equivalent, next_30_days_due)`:
    /// - `active_count` – number of matching active subscriptions.
    /// - `monthly_equivalent` – sum of `amount` normalised to a 30-day month,
    ///   i.e. `amount * SPEND_MONTH_SECONDS / interval` per subscription.
    /// - `next_30_days_due` – sum of charges billed within the next 30 days,
    ///   including overdue cycles. Cycles that are not charged (inside a free
    ///   trial, or at/after `ends_at`) are not counted.
    ///
    /// Read-only: no authorisation required, no errors, no events.
    pub fn get_customer_subscription_spend(
        env: Env,
        customer: Address,
        token: Address,
    ) -> (u32, i128, i128) {
        let total: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::SubscriptionCount(
                customer.clone(),
            )))
            .unwrap_or(0);
        let window_end = env.ledger().timestamp().saturating_add(SPEND_MONTH_SECONDS);

        let mut active_count: u32 = 0;
        let mut monthly_equivalent: i128 = 0;
        let mut next_30_days_due: i128 = 0;

        for i in 0..total {
            if let Some(sub_id) =
                env.store()
                    .get::<u64>(&DataKey::Customer(CustomerDataKey::Subscriptions(
                        customer.clone(),
                        i,
                    )))
            {
                if let Some(sub) = env
                    .store()
                    .get::<Subscription>(&DataKey::Subscription(SubscriptionKey::Data(sub_id)))
                {
                    if sub.status != SubscriptionStatus::Active
                        || sub.token != token
                        || sub.interval == 0
                    {
                        continue;
                    }

                    active_count = active_count.saturating_add(1);
                    monthly_equivalent = monthly_equivalent.saturating_add(
                        sub.amount.saturating_mul(SPEND_MONTH_SECONDS as i128)
                            / sub.interval as i128,
                    );

                    // First cycle that is actually billed: cycles that fall inside
                    // a free trial are skipped without a charge.
                    let mut first = sub.next_payment_at;
                    if sub.trial_data.ends_at > first {
                        let skipped = (sub.trial_data.ends_at - first - 1) / sub.interval + 1;
                        first = first.saturating_add(skipped.saturating_mul(sub.interval));
                    }

                    // No charge at or after `ends_at` (0 = no hard end).
                    let mut limit = window_end;
                    if sub.ends_at > 0 {
                        limit = limit.min(sub.ends_at - 1);
                    }

                    if first <= limit {
                        let cycles = ((limit - first) / sub.interval + 1) as i128;
                        next_30_days_due =
                            next_30_days_due.saturating_add(sub.amount.saturating_mul(cycles));
                    }
                }
            }
        }

        (active_count, monthly_equivalent, next_30_days_due)
    }

    /// Paginated list of subscriptions for a merchant.
    pub fn get_subscriptions_by_merchant(
        env: Env,
        merchant: Address,
        limit: u64,
        offset: u64,
    ) -> Vec<Subscription> {
        let total: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::SubscriptionCount(
                merchant.clone(),
            )))
            .unwrap_or(0);

        let mut result = Vec::new(&env);
        let end = (offset + limit).min(total);

        for i in offset..end {
            if let Some(sub_id) =
                env.store()
                    .get::<u64>(&DataKey::Merchant(MerchantDataKey::Subscriptions(
                        merchant.clone(),
                        i,
                    )))
            {
                if let Some(sub) = env
                    .store()
                    .get::<Subscription>(&DataKey::Subscription(SubscriptionKey::Data(sub_id)))
                {
                    result.push_back(sub);
                }
            }
        }

        result
    }

    // ── DUNNING MANAGEMENT METHODS ─────────────────────────────────────

    /// Admin sets the dunning configuration for the contract.
    pub fn set_dunning_config(
        env: Env,
        admin: Address,
        config: DunningConfig,
    ) -> Result<(), Error> {
        admin.require_auth();

        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        env.store()
            .set(&DataKey::Config(ConfigKey::DunningConfig), &config);

        Ok(())
    }

    /// Returns the current dunning configuration.
    /// Returns default config if not yet set.
    pub fn get_dunning_config(env: Env) -> DunningConfig {
        env.store()
            .get(&DataKey::Config(ConfigKey::DunningConfig))
            .unwrap_or(DunningConfig {
                initial_backoff_seconds: 3600, // 1 hour
                max_retries: 5,
            })
    }

    /// Issue #772: Set the maximum batch size for recurring payment execution.
    /// Only callable by an admin.
    pub fn set_recurring_batch_limit(env: Env, admin: Address, limit: u32) -> Result<(), Error> {
        admin.require_auth();

        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if limit == 0 || limit > 100 {
            return Err(Error::Basic(BasicError::InvalidInput));
        }

        env.store().set(
            &DataKey::Config(ConfigKey::RecurringPaymentBatchLimit),
            &limit,
        );

        Ok(())
    }

    /// Issue #772: Returns the current batch limit for recurring payments.
    /// Returns default of 50 if not set.
    pub fn get_recurring_batch_limit(env: Env) -> u32 {
        env.store()
            .get(&DataKey::Config(ConfigKey::RecurringPaymentBatchLimit))
            .unwrap_or(50u32)
    }

    /// Returns the dunning state for a subscription, if any.
    pub fn get_dunning_state(env: Env, subscription_id: u64) -> Option<DunningState> {
        env.store()
            .get(&DataKey::State(StateDataKey::DunningState(subscription_id)))
    }

    /// Sets the most a single renewal of a subscription may charge without the
    /// customer's approval (#967). A renewal above this amount is held as
    /// `AwaitingApproval` and emits `RenewalAwaitingApproval`.
    ///
    /// # Arguments
    /// * `customer` - The subscription's customer (must authorize)
    /// * `subscription_id` - The subscription to set the ceiling on
    /// * `max_amount` - The largest renewal charge allowed without approval (must be positive)
    ///
    /// # Errors
    /// - `Unauthorized` if the caller is not the subscription's customer
    /// - `InvalidAmount` if `max_amount` is not positive
    /// - `SubscriptionError::NotFound` if the subscription does not exist
    pub fn set_renewal_ceiling(
        env: Env,
        customer: Address,
        subscription_id: u64,
        max_amount: i128,
    ) -> Result<(), Error> {
        customer.require_auth();

        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if max_amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::RenewalCeiling(subscription_id)),
            &max_amount,
        );

        Ok(())
    }

    /// Returns the renewal ceiling set for a subscription, if any (#967).
    pub fn get_renewal_ceiling(env: Env, subscription_id: u64) -> Option<i128> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::RenewalCeiling(
                subscription_id,
            )))
    }

    /// Approves a renewal that was held because it exceeded the customer's
    /// renewal ceiling (#967). The approved amount is charged by the next
    /// billing attempt: `execute_recurring_payment`, or a dunning retry if the
    /// renewal has already entered dunning.
    ///
    /// # Arguments
    /// * `customer` - The subscription's customer (must authorize)
    /// * `subscription_id` - The subscription whose held renewal is approved
    ///
    /// # Errors
    /// - `Unauthorized` if the caller is not the subscription's customer
    /// - `SubscriptionError::NotFound` if the subscription does not exist
    /// - `SubscriptionError::NotAwaitingApproval` if no unapproved renewal is held
    pub fn approve_pending_renewal(
        env: Env,
        customer: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if sub.status != SubscriptionStatus::AwaitingApproval
            && sub.status != SubscriptionStatus::InDunning
        {
            return Err(Error::Subscription(SubscriptionError::NotAwaitingApproval));
        }

        let pending_key = DataKey::Subscription(SubscriptionKey::PendingRenewal(subscription_id));
        let mut pending: PendingRenewal = env
            .store()
            .get(&pending_key)
            .ok_or(Error::Subscription(SubscriptionError::NotAwaitingApproval))?;
        if pending.approved {
            return Err(Error::Subscription(SubscriptionError::NotAwaitingApproval));
        }

        pending.approved = true;
        env.store().set(&pending_key, &pending);

        // Resume billing; the next execution charges the approved renewal.
        if sub.status == SubscriptionStatus::AwaitingApproval {
            sub.status = SubscriptionStatus::Active;
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);
        }

        Ok(())
    }

    /// Retry a failed payment for a subscription in dunning.
    /// Validates that the retry is due before attempting.
    pub fn retry_failed_payment(env: Env, subscription_id: u64) -> Result<(), Error> {
        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        if sub.status != SubscriptionStatus::InDunning {
            return Err(Error::Subscription(SubscriptionError::NotInDunning));
        }

        let mut dunning: DunningState = env
            .store()
            .get(&DataKey::State(StateDataKey::DunningState(subscription_id)))
            .ok_or(Error::Subscription(SubscriptionError::DunningNotFound))?;

        let now = env.ledger().timestamp();

        // Enforce backoff window
        if now < dunning.next_retry_at {
            return Err(Error::Subscription(SubscriptionError::RetryTooEarly));
        }

        // Attempt the payment (issue #975: merchant-issued credit is applied first)
        let gross_amount =
            PaymentContract::get_discounted_subscription_amount(&env, subscription_id, sub.amount);
        let merchant_used = Self::get_subscription_credit(env.clone(), subscription_id)
            .min(gross_amount)
            .max(0);
        let charge_amount = gross_amount - merchant_used;
        let token_client = token::Client::new(&env, &sub.token);
        let contract_address = env.current_contract_address();

        // Issue #967: a dunning retry may not charge a renewal held above the ceiling
        let transfer_ok = !Self::renewal_held(&env, subscription_id, charge_amount)
            && token_client
                .try_transfer_from(
                    &contract_address,
                    &sub.customer,
                    &sub.merchant,
                    &charge_amount,
                )
                .is_ok();

        if transfer_ok {
            Self::consume_subscription_credit(&env, subscription_id, merchant_used);
            sub.payment_count += 1;
            sub.retry_count = 0;
            let old_next_payment_at = sub.next_payment_at;
            sub.next_payment_at = now + sub.interval;
            sub.status = SubscriptionStatus::Active;

            if sub.ends_at > 0 && sub.next_payment_at >= sub.ends_at {
                sub.status = SubscriptionStatus::Expired;
            }

            Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
            Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);

            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);
            env.store()
                .remove(&DataKey::State(StateDataKey::DunningState(subscription_id)));
            Self::clear_pending_renewal(&env, subscription_id);

            (DunningResolved {
                subscription_id,
                resolved_at: now,
            })
            .publish(&env);

            (RecurringPaymentExecuted {
                subscription_id,
                payment_count: sub.payment_count,
                amount: charge_amount,
                next_payment_at: sub.next_payment_at,
            })
            .publish(&env);

            Ok(())
        } else {
            dunning.retry_count += 1;
            dunning.last_failed_at = now;

            if dunning.retry_count >= dunning.max_retries {
                sub.status = SubscriptionStatus::Suspended;
                env.store().set(
                    &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                    &sub,
                );
                Self::sync_subscription_mrr(&env, subscription_id, &sub);
                env.store().set(
                    &DataKey::State(StateDataKey::DunningState(subscription_id)),
                    &dunning,
                );

                (SubscriptionSuspended {
                    subscription_id,
                    reason: String::from_str(&env, "Maximum retries exceeded"),
                })
                .publish(&env);

                return Ok(());
            }

            // Exponential backoff: backoff_seconds * 2^retry_count
            dunning.next_retry_at = now + (dunning.backoff_seconds << dunning.retry_count);
            env.store().set(
                &DataKey::State(StateDataKey::DunningState(subscription_id)),
                &dunning,
            );

            (DunningRetryScheduled {
                subscription_id,
                retry_at: dunning.next_retry_at,
            })
            .publish(&env);

            (RecurringPaymentFailed {
                subscription_id,
                retry_count: dunning.retry_count as u64,
            })
            .publish(&env);

            Ok(())
        }
    }

    /// Admin resolves dunning for a subscription, returning it to active state.
    pub fn resolve_dunning(env: Env, admin: Address, subscription_id: u64) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        if sub.status != SubscriptionStatus::InDunning
            && sub.status != SubscriptionStatus::Suspended
        {
            return Err(Error::Subscription(SubscriptionError::NotInDunning));
        }

        // Reset to active state
        sub.status = SubscriptionStatus::Active;
        sub.retry_count = 0;
        let old_next_payment_at = sub.next_payment_at;
        sub.next_payment_at = env.ledger().timestamp() + sub.interval;
        Self::deindex_due_subscription(&env, old_next_payment_at, subscription_id);
        Self::index_due_subscription(&env, sub.next_payment_at, subscription_id);

        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        // Remove dunning state
        env.store()
            .remove(&DataKey::State(StateDataKey::DunningState(subscription_id)));

        (DunningResolved {
            subscription_id,
            resolved_at: env.ledger().timestamp(),
        })
        .publish(&env);

        Ok(())
    }

    /// Returns any installment deposits already collected for a still-`Pending`
    /// payment back to the customer, and returns the amount actually transferred.
    ///
    /// `pay_installment` moves real tokens into the contract while the payment
    /// stays `Pending`. The refund and cancel paths call this helper first so a
    /// partially-paid payment does not strand the customer's funds in the
    /// contract when it is marked `Refunded` / `Cancelled` (#557).
    fn return_collected_installments(env: &Env, payment: &Payment, payment_id: u64) -> i128 {
        let deposited = PaymentContract::get_payment_deposited_amount(env, payment_id);
        if deposited <= 0 {
            return 0;
        }

        let token_client = token::Client::new(env, &payment.token);
        let contract_address = env.current_contract_address();
        let contract_balance = token_client.balance(&contract_address);
        let refund_amount = if deposited <= contract_balance {
            deposited
        } else {
            contract_balance
        };

        if refund_amount > 0 {
            // #771: refunds go to the payer, not to the beneficiary.
            token_client.transfer(&contract_address, &payment.payer, &refund_amount);

            // Clear the cached outstanding balance so a later query recomputes
            // against the now-terminal payment instead of returning stale data.
            env.store().set(
                &DataKey::Payment(PaymentKey::OutstandingBalance(payment_id)),
                &payment.amount,
            );
        }

        refund_amount
    }

    /// Sum of installment deposits actually received for a pending payment.
    fn get_payment_deposited_amount(env: &Env, payment_id: u64) -> i128 {
        let installment_counter: u32 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PartialPaymentCounter(
                payment_id,
            )))
            .unwrap_or(0);

        let mut total_deposited = 0i128;
        for i in 1..=installment_counter {
            if let Some(record) = env.store().get::<PartialPaymentRecord>(&DataKey::State(
                StateDataKey::PartialPaymentRecord(payment_id, i),
            )) {
                total_deposited += record.amount_paid;
            }
        }
        total_deposited
    }

    /// Apply an active subscription group's discount_bps to a billing amount.
    fn get_discounted_subscription_amount(env: &Env, subscription_id: u64, amount: i128) -> i128 {
        if let Some(group_id) =
            env.store()
                .get::<u64>(&DataKey::Subscription(SubscriptionKey::GroupMembership(
                    subscription_id,
                )))
        {
            if let Some(group) = env
                .store()
                .get::<SubscriptionGroup>(&DataKey::Subscription(SubscriptionKey::Group(group_id)))
            {
                if group.active && group.discount_bps > 0 {
                    let bps = group.discount_bps.min(10_000) as i128;
                    return amount * (10_000 - bps) / 10_000;
                }
            }
        }
        amount
    }

    /// Internal function to enter dunning for a subscription.
    /// Issue #967: true when `charge_amount` exceeds the customer's renewal ceiling
    /// and the renewal has not been approved.
    fn renewal_held(env: &Env, subscription_id: u64, charge_amount: i128) -> bool {
        let Some(ceiling) = Self::get_renewal_ceiling(env.clone(), subscription_id) else {
            return false;
        };
        if charge_amount <= ceiling {
            return false;
        }
        let pending_key = DataKey::Subscription(SubscriptionKey::PendingRenewal(subscription_id));
        !env.store()
            .get::<PendingRenewal>(&pending_key)
            .is_some_and(|pending| pending.approved)
    }

    /// Issue #967: drops the held-renewal record once a renewal has been charged.
    fn clear_pending_renewal(env: &Env, subscription_id: u64) {
        let key = DataKey::Subscription(SubscriptionKey::PendingRenewal(subscription_id));
        if env.store().has(&key) {
            env.store().remove(&key);
        }
    }

    fn enter_dunning(env: &Env, subscription_id: u64, _reason: String) {
        let config = PaymentContract::get_dunning_config(env.clone());
        let now = env.ledger().timestamp();

        // retry_count = 0: first retry uses backoff * 2^0 = backoff (1x)
        // each subsequent failure increments retry_count, giving backoff * 2^retry_count
        let dunning_state = DunningState {
            subscription_id,
            retry_count: 0,
            next_retry_at: now + config.initial_backoff_seconds,
            backoff_seconds: config.initial_backoff_seconds,
            max_retries: config.max_retries,
            last_failed_at: now,
        };

        env.store().set(
            &DataKey::State(StateDataKey::DunningState(subscription_id)),
            &dunning_state,
        );

        // Update subscription status
        if let Some(mut sub) =
            env.store()
                .get::<Subscription>(&DataKey::Subscription(SubscriptionKey::Data(
                    subscription_id,
                )))
        {
            sub.status = SubscriptionStatus::InDunning;
            env.store().set(
                &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
                &sub,
            );
            Self::sync_subscription_mrr(&env, subscription_id, &sub);
        }

        (SubscriptionEnteredDunning {
            subscription_id,
            attempt: 1,
            next_retry_at: dunning_state.next_retry_at,
        })
        .publish(env);
    }

    // ── RATE LIMITING / ANTI-FRAUD METHODS ──────────────────────────────────

    /// Admin sets the global rate limit configuration.
    pub fn set_rate_limit_config(
        env: Env,
        admin: Address,
        config: RateLimitConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::RateLimitConfig), &config);
        Ok(())
    }

    /// Returns the current rate limit configuration.
    /// Defaults to unlimited if not yet configured.
    pub fn get_rate_limit_config(env: Env) -> RateLimitConfig {
        env.store()
            .get(&DataKey::Config(ConfigKey::RateLimitConfig))
            .unwrap_or(RateLimitConfig {
                max_payments_per_window: 0,
                window_duration: 0,
                max_payment_amount: 0,
                max_daily_volume: 0,
            })
    }

    /// Returns the per-address rate limit state (or a zeroed default).
    pub fn get_address_rate_limit(env: Env, address: Address) -> AddressRateLimit {
        env.store()
            .get(&DataKey::Customer(CustomerDataKey::RateLimit(
                address.clone(),
            )))
            .unwrap_or(AddressRateLimit {
                address: address.clone(),
                payment_count: 0,
                window_start: 0,
                daily_volume: 0,
                last_payment_at: 0,
                flagged: false,
            })
    }

    /// Admin flags a suspicious address, blocking it from creating payments.
    pub fn flag_address(
        env: Env,
        admin: Address,
        address: Address,
        reason: String,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let mut rate_limit: AddressRateLimit = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::RateLimit(
                address.clone(),
            )))
            .unwrap_or(AddressRateLimit {
                address: address.clone(),
                payment_count: 0,
                window_start: 0,
                daily_volume: 0,
                last_payment_at: 0,
                flagged: false,
            });
        if rate_limit.flagged {
            return Err(Error::Basic(BasicError::AddressAlreadyFlagged));
        }
        rate_limit.flagged = true;
        env.store().set(
            &DataKey::Customer(CustomerDataKey::RateLimit(address.clone())),
            &rate_limit,
        );
        env.store().set(
            &DataKey::Customer(CustomerDataKey::FlagReason(address.clone())),
            &reason,
        );
        (AddressFlagged { address, reason }).publish(&env);
        Ok(())
    }

    /// Admin removes the flag from an address, allowing it to create payments again.
    pub fn unflag_address(env: Env, admin: Address, address: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let mut rate_limit: AddressRateLimit = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::RateLimit(
                address.clone(),
            )))
            .unwrap_or(AddressRateLimit {
                address: address.clone(),
                payment_count: 0,
                window_start: 0,
                daily_volume: 0,
                last_payment_at: 0,
                flagged: false,
            });
        if !rate_limit.flagged {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        rate_limit.flagged = false;
        env.store().set(
            &DataKey::Customer(CustomerDataKey::RateLimit(address.clone())),
            &rate_limit,
        );
        env.store()
            .remove(&DataKey::Customer(CustomerDataKey::FlagReason(
                address.clone(),
            )));
        (AddressUnflagged { address }).publish(&env);
        Ok(())
    }

    /// Checks whether an address has been flagged by an admin.
    ///
    /// Flagged addresses are blocked from creating payments unless explicitly allowlisted.
    ///
    /// # Arguments
    /// * `address` - The address to check.
    ///
    /// # Returns
    /// `true` if the address is flagged, `false` otherwise.
    pub fn is_address_flagged(env: Env, address: Address) -> bool {
        let rate_limit: AddressRateLimit = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::RateLimit(
                address.clone(),
            )))
            .unwrap_or(AddressRateLimit {
                address,
                payment_count: 0,
                window_start: 0,
                daily_volume: 0,
                last_payment_at: 0,
                flagged: false,
            });
        rate_limit.flagged
    }

    /// Returns the reason an address was flagged, if any.
    ///
    /// # Arguments
    /// * `address` - The address to query.
    ///
    /// # Returns
    /// `Some(reason)` if the address is flagged and a reason was recorded, `None` otherwise.
    pub fn get_flag_reason(env: Env, address: Address) -> Option<String> {
        env.store()
            .get(&DataKey::Customer(CustomerDataKey::FlagReason(address)))
    }

    /// Adds an address to the allowlist, bypassing the flagged-address block.
    ///
    /// Allowlisted addresses can create payments even if they have been flagged.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `address` - The address to allowlist.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized.
    pub fn add_to_allowlist(env: Env, admin: Address, address: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Allowlist(address)),
            &true,
        );
        Ok(())
    }

    /// Removes an address from the allowlist.
    ///
    /// Once removed, a flagged address will again be blocked from creating payments.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `address` - The address to remove from the allowlist.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized.
    pub fn remove_from_allowlist(env: Env, admin: Address, address: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .remove(&DataKey::Customer(CustomerDataKey::Allowlist(address)));
        Ok(())
    }

    /// Internal check called by create_payment. Validates the address against
    /// the configured rate limits and updates per-address counters.
    fn check_rate_limit_internal(env: &Env, address: &Address, amount: i128) -> Result<(), Error> {
        // If no config is set, rate limiting is disabled.
        let config: Option<RateLimitConfig> = env
            .store()
            .get(&DataKey::Config(ConfigKey::RateLimitConfig));
        let config = match config {
            None => {
                return Ok(());
            }
            Some(c) => c,
        };

        let mut rate_limit: AddressRateLimit = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::RateLimit(
                address.clone(),
            )))
            .unwrap_or(AddressRateLimit {
                address: address.clone(),
                payment_count: 0,
                window_start: 0,
                daily_volume: 0,
                last_payment_at: 0,
                flagged: false,
            });

        // Block flagged addresses unless explicitly allowlisted.
        if rate_limit.flagged && !PaymentContract::is_allowlisted(env, address) {
            return Err(Error::Basic(BasicError::AddressFlagged));
        }

        // Reject payment if it exceeds the single-transaction amount cap.
        if config.max_payment_amount > 0 && amount > config.max_payment_amount {
            return Err(Error::Basic(BasicError::AmountExceedsLimit));
        }

        let now = env.ledger().timestamp();

        // Reset daily volume counter when a calendar-day boundary is crossed.
        if rate_limit.window_start > 0
            && now / SECONDS_PER_DAY > rate_limit.window_start / SECONDS_PER_DAY
        {
            rate_limit.daily_volume = 0;
        }

        // Reset window payment counter when the window duration has elapsed.
        if config.window_duration > 0
            && rate_limit.window_start > 0
            && now >= rate_limit.window_start + config.window_duration
        {
            rate_limit.payment_count = 0;
            rate_limit.window_start = now;
        } else if rate_limit.window_start == 0 {
            // First payment — initialise the window.
            rate_limit.window_start = now;
        }

        // Enforce per-window payment count limit.
        if config.max_payments_per_window > 0
            && rate_limit.payment_count >= config.max_payments_per_window
        {
            (RateLimitBreached {
                address: address.clone(),
                payment_count: rate_limit.payment_count,
            })
            .publish(env);
            return Err(Error::Basic(BasicError::RateLimitExceeded));
        }

        // Enforce daily volume limit.
        if config.max_daily_volume > 0 {
            let new_volume = rate_limit.daily_volume.saturating_add(amount);
            if new_volume > config.max_daily_volume {
                return Err(Error::Basic(BasicError::DailyVolumeExceeded));
            }
            rate_limit.daily_volume = new_volume;
        }

        // Record successful check: increment counters and persist.
        rate_limit.payment_count += 1;
        rate_limit.last_payment_at = now;

        env.store().set(
            &DataKey::Customer(CustomerDataKey::RateLimit(address.clone())),
            &rate_limit,
        );

        Ok(())
    }

    fn is_allowlisted(env: &Env, address: &Address) -> bool {
        env.store()
            .get(&DataKey::Customer(CustomerDataKey::Allowlist(
                address.clone(),
            )))
            .unwrap_or(false)
    }

    /// Sets a custom rate limit configuration for a specific merchant.
    ///
    /// Overrides the global rate limit for this merchant. Use `reset_merchant_rate_limit`
    /// to revert to global defaults.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `merchant` - The merchant to configure the rate limit for.
    /// * `config` - The merchant-specific rate limit configuration.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized.
    pub fn set_merchant_rate_limit(
        env: Env,
        admin: Address,
        merchant: Address,
        config: MerchantRateLimit,
    ) -> Result<(), Error> {
        admin.require_auth();
        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store().set(
            &DataKey::Feature(FeatureKey::MerchantRateLimit(merchant)),
            &config,
        );
        Ok(())
    }

    /// Returns the custom rate limit configuration for a merchant, if set.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    ///
    /// # Returns
    /// `Some(MerchantRateLimit)` if a custom config exists, `None` if the merchant uses global defaults.
    pub fn get_merchant_rate_limit(env: Env, merchant: Address) -> Option<MerchantRateLimit> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::MerchantRateLimit(merchant)))
    }

    /// Removes the custom rate limit for a merchant, reverting to global defaults.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `merchant` - The merchant whose rate limit config should be removed.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized.
    pub fn reset_merchant_rate_limit(
        env: Env,
        admin: Address,
        merchant: Address,
    ) -> Result<(), Error> {
        admin.require_auth();
        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .remove(&DataKey::Feature(FeatureKey::MerchantRateLimit(merchant)));
        Ok(())
    }

    /// Checks whether a payment of the given amount would pass the merchant's rate limit.
    ///
    /// Considers the merchant's verification tier limits, custom merchant limits,
    /// and the global rate limit config. Does **not** update any counters — use
    /// this as a read-only pre-check.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to check rate limits for.
    /// * `amount` - The proposed payment amount.
    ///
    /// # Returns
    /// `true` if the payment is allowed, `false` if it would exceed a rate limit.
    pub fn check_rate_limit(env: Env, merchant: Address, amount: i128) -> bool {
        let level = Self::get_merchant_verification_level(env.clone(), merchant.clone());
        let tier_limits_opt = Self::get_tier_limits(env.clone(), level);

        let (max_tx, max_amt) =
            if let Some(tier_limits) = tier_limits_opt {
                (tier_limits.tx_per_period, tier_limits.volume_limit)
            } else if let Some(custom_limit) = env.store().get::<MerchantRateLimit>(
                &DataKey::Feature(FeatureKey::MerchantRateLimit(merchant.clone())),
            ) {
                (
                    custom_limit.max_transactions_per_hour,
                    custom_limit.max_amount_per_hour,
                )
            } else {
                // Fallback to global config
                let config: Option<RateLimitConfig> = env
                    .store()
                    .get(&DataKey::Config(ConfigKey::RateLimitConfig));
                if let Some(config) = config {
                    if config.max_payment_amount > 0 && amount > config.max_payment_amount {
                        return false;
                    }
                }
                return true;
            };

        if let Some(l) =
            env.store()
                .get::<MerchantRateLimit>(&DataKey::Feature(FeatureKey::MerchantRateLimit(
                    merchant.clone(),
                )))
        {
            let now = env.ledger().timestamp();
            let reset_needed = l.window_start > 0 && now >= l.window_start + 3600;
            let current_transactions = if reset_needed {
                0
            } else {
                l.current_transactions
            };
            let current_amount = if reset_needed { 0 } else { l.current_amount };

            if max_tx > 0 && current_transactions >= max_tx {
                return false;
            }
            if max_amt > 0 && current_amount + amount > max_amt {
                return false;
            }
            true
        } else {
            if max_amt > 0 && amount > max_amt {
                return false;
            }
            true
        }
    }

    fn check_merchant_rate_limit(env: &Env, merchant: &Address, amount: i128) -> Result<(), Error> {
        let level = Self::get_merchant_verification_level(env.clone(), merchant.clone());
        let tier_limits_opt = Self::get_tier_limits(env.clone(), level);

        let (max_tx, max_amt) =
            if let Some(tier_limits) = tier_limits_opt {
                (tier_limits.tx_per_period, tier_limits.volume_limit)
            } else if let Some(custom_limit) = env.store().get::<MerchantRateLimit>(
                &DataKey::Feature(FeatureKey::MerchantRateLimit(merchant.clone())),
            ) {
                (
                    custom_limit.max_transactions_per_hour,
                    custom_limit.max_amount_per_hour,
                )
            } else {
                let config: Option<RateLimitConfig> = env
                    .store()
                    .get(&DataKey::Config(ConfigKey::RateLimitConfig));
                if let Some(config) = config {
                    if config.max_payment_amount > 0 && amount > config.max_payment_amount {
                        return Err(Error::Basic(BasicError::AmountExceedsLimit));
                    }
                }
                return Ok(());
            };

        let mut limit = env
            .store()
            .get::<MerchantRateLimit>(&DataKey::Feature(FeatureKey::MerchantRateLimit(
                merchant.clone(),
            )))
            .unwrap_or(MerchantRateLimit {
                merchant: merchant.clone(),
                max_transactions_per_hour: max_tx,
                max_amount_per_hour: max_amt,
                current_transactions: 0,
                current_amount: 0,
                window_start: 0,
            });

        limit.max_transactions_per_hour = max_tx;
        limit.max_amount_per_hour = max_amt;

        let now = env.ledger().timestamp();

        if limit.window_start > 0 && now >= limit.window_start + 3600 {
            limit.current_transactions = 0;
            limit.current_amount = 0;
            limit.window_start = now;
        } else if limit.window_start == 0 {
            limit.window_start = now;
        }

        if limit.max_transactions_per_hour > 0
            && limit.current_transactions >= limit.max_transactions_per_hour
        {
            return Err(Error::Payment(PaymentError::MerchantRateLimitExceeded));
        }
        if limit.max_amount_per_hour > 0
            && limit.current_amount + amount > limit.max_amount_per_hour
        {
            return Err(Error::Payment(PaymentError::AmountRateLimitExceeded));
        }

        limit.current_transactions += 1;
        limit.current_amount += amount;
        env.store().set(
            &DataKey::Feature(FeatureKey::MerchantRateLimit(merchant.clone())),
            &limit,
        );

        Ok(())
    }

    fn invoke_escrow_create(
        env: &Env,
        escrow_contract: &Address,
        customer: &Address,
        merchant: &Address,
        amount: i128,
        token: &Address,
        release_timestamp: u64,
        min_hold_period: u64,
    ) -> Result<u64, Error> {
        let client = EscrowContractClient::new(env, escrow_contract);
        let expiry = release_timestamp + 86400 * 7;
        let call = client.try_create_escrow(
            customer,
            merchant,
            &amount,
            token,
            &release_timestamp,
            &min_hold_period,
            &expiry,
            &false,
        );
        match call {
            Ok(Ok(escrow_id)) => Ok(escrow_id),
            _ => Err(Error::Feature(FeatureError::EscrowBridgeFailed)),
        }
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
            ActionType::CompletePayment => {
                let payment_id = PaymentContract::read_u64_from_bytes(&proposal.data, 0);
                PaymentContract::do_complete_payment(env, payment_id, proposal.proposer.clone())?;
            }
            ActionType::RefundPayment => {
                let payment_id = PaymentContract::read_u64_from_bytes(&proposal.data, 0);
                PaymentContract::do_refund_payment(env, payment_id, proposal.proposer.clone())?;
            }
            ActionType::AddAdmin => {
                let new_admin = proposal.target.clone();
                let mut config: MultiSigConfig = env
                    .store()
                    .get(&DataKey::Config(ConfigKey::MultiSigConfig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if !config.admins.contains(&new_admin) {
                    config.admins.push_back(new_admin.clone());
                    config.total_admins += 1;
                    env.store()
                        .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);
                    (AdminAdded { admin: new_admin }).publish(env);
                }
            }
            ActionType::RemoveAdmin => {
                let admin_to_remove = proposal.target.clone();
                let mut config: MultiSigConfig = env
                    .store()
                    .get(&DataKey::Config(ConfigKey::MultiSigConfig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if config.total_admins <= config.required_signatures {
                    return Err(Error::Basic(BasicError::InsufficientAdmins));
                }
                let mut new_admins = Vec::new(env);
                for a in config.admins.iter() {
                    if a != admin_to_remove {
                        new_admins.push_back(a);
                    }
                }
                config.admins = new_admins;
                config.total_admins -= 1;
                env.store()
                    .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);
                (AdminRemoved {
                    admin: admin_to_remove,
                })
                .publish(env);
            }
            ActionType::UpdateRequiredSignatures => {
                let required = PaymentContract::read_u64_from_bytes(&proposal.data, 0) as u32;
                let mut config: MultiSigConfig = env
                    .store()
                    .get(&DataKey::Config(ConfigKey::MultiSigConfig))
                    .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
                if required == 0 || required > config.total_admins {
                    return Err(Error::Basic(BasicError::InsufficientAdmins));
                }
                config.required_signatures = required;
                env.store()
                    .set(&DataKey::Config(ConfigKey::MultiSigConfig), &config);
            }
            ActionType::UpgradeContract => {
                let hash = BytesN::<32>::try_from(proposal.data.clone())
                    .map_err(|_| Error::Basic(BasicError::Unauthorized))?;
                PaymentContract::do_upgrade(env, hash, proposal.proposer.clone());
            }
            _ => {}
        }
        Ok(())
    }

    // ── FEE MANAGEMENT ───────────────────────────────────────────────────────

    /// Admin sets the platform fee configuration.
    pub fn set_fee_config(env: Env, admin: Address, fee_config: FeeConfig) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        (FeeConfigUpdated {
            fee_bps: fee_config.fee_bps,
            treasury: fee_config.treasury.clone(),
        })
        .publish(&env);
        env.store()
            .set(&DataKey::Config(ConfigKey::FeeConfig), &fee_config);
        Ok(())
    }

    /// Returns the current fee configuration.
    pub fn get_fee_config(env: Env) -> Result<FeeConfig, Error> {
        env.store()
            .get(&DataKey::Config(ConfigKey::FeeConfig))
            .ok_or(Error::Feature(FeatureError::FeeConfigNotFound))
    }

    /// Admin sets a platform fee rate for a specific token, overriding the global
    /// `FeeConfig::fee_bps` for payments settled in that token.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `token` - The token the rate applies to.
    /// * `fee_bps` - The platform fee in basis points (1..=10000).
    ///
    /// # Returns
    /// `Ok(())` on success. Returns `InvalidBps` if `fee_bps` is out of range, or
    /// `Unauthorized` if the caller is not an admin.
    pub fn set_token_fee_bps(
        env: Env,
        admin: Address,
        token: Address,
        fee_bps: u32,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        Self::validate_bps(fee_bps)?;

        env.store().set(
            &DataKey::Feature(FeatureKey::TokenFeeBps(token.clone())),
            &fee_bps,
        );
        (TokenFeeBpsSet { token, fee_bps }).publish(&env);
        Ok(())
    }

    /// Admin removes a token's fee rate, so the token falls back to the global rate.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `token` - The token whose rate should be removed.
    ///
    /// # Returns
    /// `Ok(())` on success. Returns `TokenFeeBpsNotSet` if no rate is set for `token`,
    /// or `Unauthorized` if the caller is not an admin.
    pub fn remove_token_fee_bps(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let key = DataKey::Feature(FeatureKey::TokenFeeBps(token.clone()));
        if !env.store().has(&key) {
            return Err(Error::FeatureExt(FeatureExtError::TokenFeeBpsNotSet));
        }
        env.store().remove(&key);
        (TokenFeeBpsRemoved { token }).publish(&env);
        Ok(())
    }

    /// Returns the platform fee rate in basis points for a token, falling back to
    /// the global `FeeConfig::fee_bps` when no token rate is set (0 if no fee config exists).
    ///
    /// # Arguments
    /// * `token` - The token to query.
    pub fn get_token_fee_bps(env: Env, token: Address) -> u32 {
        let config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        let global_fee_bps = config.map(|c| c.fee_bps).unwrap_or(0);
        Self::resolve_token_fee_bps(&env, &token, global_fee_bps)
    }

    /// Internal: the platform fee rate for `token`, or `global_fee_bps` if unset.
    /// Shared by `calculate_fee` and `deduct_fee` so quotes and charges agree.
    fn resolve_token_fee_bps(env: &Env, token: &Address, global_fee_bps: u32) -> u32 {
        let stored: Option<u32> = env
            .store()
            .get(&DataKey::Feature(FeatureKey::TokenFeeBps(token.clone())));
        stored.unwrap_or(global_fee_bps)
    }

    /// Admin sets the maximum forward chain depth.
    ///
    /// # Arguments
    /// * `admin` - The admin address (must be in multisig config)
    /// * `max_depth` - Maximum allowed hops in a forward chain (default: 5)
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized or contract is paused.
    pub fn set_max_forward_depth(env: Env, admin: Address, max_depth: u32) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_max_forward_depth")?;
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::MaxForwardDepth), &max_depth);
        Ok(())
    }

    /// Returns the maximum forward chain depth.
    pub fn get_max_forward_depth(env: Env) -> u32 {
        env.store()
            .get(&DataKey::Config(ConfigKey::MaxForwardDepth))
            .unwrap_or(5)
    }

    /// Calculates the fee for a given amount and merchant (accounting for tier discount and waivers).
    pub fn calculate_fee(
        env: Env,
        amount: i128,
        merchant: Address,
        customer: Address,
        currency: Currency,
        token: Address,
    ) -> i128 {
        let config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        let config = match config {
            None => {
                return 0;
            }
            Some(c) if !c.active => {
                return 0;
            }
            Some(c) => c,
        };

        // Token rate, then merchant override / tier discount and waivers
        let token_fee_bps = PaymentContract::resolve_token_fee_bps(&env, &token, config.fee_bps);
        let effective_fee_bps = PaymentContract::merchant_fee_bps(&env, merchant, token_fee_bps);

        // Risk-based surcharge applied at completion time by `deduct_fee`.
        let risk_surcharge_bps =
            PaymentContract::risk_surcharge_bps(&env, &customer, amount, &currency);

        PaymentContract::compute_fee_amount(
            amount,
            effective_fee_bps,
            &FeeTier::Standard, // Tier already applied in get_effective_fee_bps
            config.min_fee,
            config.max_fee,
            risk_surcharge_bps,
        )
    }

    /// Returns the fee record for a given merchant.
    pub fn get_merchant_fee_record(env: Env, merchant: Address) -> MerchantFeeRecord {
        PaymentContract::get_or_default_merchant_fee_record(&env, merchant)
    }

    /// Returns only the current tier for a given merchant.
    pub fn get_merchant_tier(env: Env, merchant: Address) -> FeeTier {
        PaymentContract::get_or_default_merchant_fee_record(&env, merchant).fee_tier
    }

    /// Admin manually sets merchant tier (supports explicit downgrade/override).
    pub fn manually_set_merchant_tier(
        env: Env,
        admin: Address,
        merchant: Address,
        tier: FeeTier,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let mut record =
            PaymentContract::get_or_default_merchant_fee_record(&env, merchant.clone());
        let old_tier = record.fee_tier.clone();
        record.fee_tier = tier.clone();
        if PaymentContract::tier_rank(&tier) < PaymentContract::tier_rank(&old_tier) {
            record.tier_volume_baseline = record.total_volume;
        }
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::FeeRecord(merchant)),
            &record,
        );
        Ok(())
    }

    /// Returns tier thresholds as (tier, minimum-volume) pairs.
    pub fn get_tier_thresholds(env: Env) -> Vec<(FeeTier, i128)> {
        PaymentContract::get_stored_or_default_thresholds(&env)
    }

    /// Admin sets ascending tier thresholds.
    pub fn set_tier_thresholds(
        env: Env,
        admin: Address,
        thresholds: Vec<(FeeTier, i128)>,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        PaymentContract::validate_thresholds(&thresholds)?;
        env.store()
            .set(&DataKey::Config(ConfigKey::TierThresholds), &thresholds);
        Ok(())
    }

    /// Returns the total fees accumulated in the contract.
    pub fn get_accumulated_fees(env: Env) -> i128 {
        env.store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0)
    }

    /// Admin withdraws accumulated fees to the treasury address.
    pub fn withdraw_fees(env: Env, admin: Address, amount: i128) -> Result<(), Error> {
        admin.require_auth();
        let multisig: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let fee_config: FeeConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::FeeConfig))
            .ok_or(Error::Feature(FeatureError::FeeConfigNotFound))?;
        let accumulated: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0);
        if amount > accumulated {
            return Err(Error::Feature(FeatureError::InsufficientFees));
        }
        let token_client = token::Client::new(&env, &fee_config.fee_token);
        token_client.transfer(
            &env.current_contract_address(),
            &fee_config.treasury,
            &amount,
        );
        env.store().set(
            &DataKey::Payment(PaymentKey::AccumulatedFees),
            &(accumulated - amount),
        );
        (FeesWithdrawn {
            amount,
            treasury: fee_config.treasury.clone(),
        })
        .publish(&env);
        Ok(())
    }

    /// Internal: deducts the platform fee from a payment, transfers fee to contract,
    /// updates merchant record and accumulated fees, and returns the net amount.
    fn deduct_fee(
        env: &Env,
        payment_id: u64,
        amount: i128,
        merchant: Address,
        token: &Address,
        customer: &Address,
        currency: Currency,
    ) -> (i128, i128) {
        let config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        let config = match config {
            None => {
                return (amount, 0);
            }
            Some(c) if !c.active => {
                return (amount, 0);
            }
            Some(c) => c,
        };

        if !PaymentContract::is_token_allowed(env, token) {
            return (amount, 0);
        }

        let record = PaymentContract::get_or_default_merchant_fee_record(env, merchant.clone());
        let token_fee_bps = PaymentContract::resolve_token_fee_bps(env, token, config.fee_bps);
        // Risk-based surcharge (opt-in: only applied when a RiskFeeConfig has
        // been configured). Previewed by `calculate_fee`.
        let risk_surcharge_bps =
            PaymentContract::risk_surcharge_bps(env, customer, amount, &currency);
        let fee = PaymentContract::compute_fee_amount(
            amount,
            token_fee_bps,
            &record.fee_tier,
            config.min_fee,
            config.max_fee,
            risk_surcharge_bps,
        );

        if fee <= 0 {
            return (amount, 0);
        }

        let net_amount = amount.saturating_sub(fee);

        // Transfer fee from customer to contract
        let token_client = token::Client::new(env, token);
        let contract_address = env.current_contract_address();
        token_client.transfer_from(&contract_address, customer, &contract_address, &fee);

        // Update accumulated fees
        let accumulated: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Payment(PaymentKey::AccumulatedFees),
            &(accumulated + fee),
        );

        if risk_surcharge_bps > 0 {
            let base_fee_bps = token_fee_bps
                - (token_fee_bps * PaymentContract::get_tier_discount_bps(&record.fee_tier))
                    / 10000;
            (RiskFeeApplied {
                payment_id,
                base_fee_bps,
                risk_surcharge_bps,
                total_fee_bps: base_fee_bps + risk_surcharge_bps,
            })
            .publish(env);
        }

        (FeeCollected {
            payment_id,
            fee_amount: fee,
            merchant,
        })
        .publish(env);

        (net_amount, fee)
    }

    /// Computes the fee amount applying the tier discount, adding the
    /// risk-based surcharge, then clamping to min/max.
    fn compute_fee_amount(
        amount: i128,
        fee_bps: u32,
        tier: &FeeTier,
        min_fee: i128,
        max_fee: i128,
        risk_surcharge_bps: u32,
    ) -> i128 {
        let discount = PaymentContract::get_tier_discount_bps(tier);
        let effective_bps = fee_bps - (fee_bps * discount) / 10000 + risk_surcharge_bps;
        let raw_fee = (amount * (effective_bps as i128)) / 10000;

        let fee = if min_fee > 0 && raw_fee < min_fee {
            min_fee
        } else {
            raw_fee
        };
        let fee = if max_fee > 0 && fee > max_fee {
            max_fee
        } else {
            fee
        };

        if fee < 0 {
            0
        } else {
            fee
        }
    }

    /// Risk-based fee surcharge (in bps) applied to a payment on top of the
    /// tier/waiver-adjusted platform fee.
    ///
    /// Opt-in: returns 0 unless an admin has explicitly configured a
    /// `RiskFeeConfig`. Both the preview path (`calculate_fee`) and the
    /// deduction path (`deduct_fee`) call this so they stay in sync. Surcharge
    /// components: large amount, new customer (fewer than 3 prior payments),
    /// and high-risk currency (BTC/ETH).
    fn risk_surcharge_bps(env: &Env, customer: &Address, amount: i128, currency: &Currency) -> u32 {
        let config: RiskFeeConfig =
            match env.store().get(&DataKey::Config(ConfigKey::RiskFeeConfig)) {
                Some(c) => c,
                None => return 0,
            };

        let mut surcharge: u32 = 0;

        if amount > config.large_amount_threshold {
            surcharge += config.large_amount_surcharge_bps;
        }

        let customer_payment_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(
                customer.clone(),
            )))
            .unwrap_or(0);
        if customer_payment_count < 3 {
            surcharge += config.new_customer_surcharge_bps;
        }

        match currency {
            Currency::BTC | Currency::ETH => {
                surcharge += config.high_risk_currency_surcharge;
            }
            _ => {}
        }

        surcharge
    }

    fn get_tier_discount_bps(tier: &FeeTier) -> u32 {
        match tier {
            FeeTier::Standard => 0,
            FeeTier::Premium => 750,     // 7.5% discount on fee
            FeeTier::Enterprise => 2000, // 20% discount on fee
        }
    }

    fn get_or_default_merchant_fee_record(env: &Env, merchant: Address) -> MerchantFeeRecord {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::FeeRecord(
                merchant.clone(),
            )))
            .unwrap_or(MerchantFeeRecord {
                merchant,
                total_fees_paid: 0,
                total_volume: 0,
                fee_tier: FeeTier::Standard,
                tier_volume_baseline: 0,
            })
    }

    fn default_tier_thresholds_for_volume() -> [(FeeTier, i128); 2] {
        [
            (FeeTier::Premium, PREMIUM_VOLUME_THRESHOLD),
            (FeeTier::Enterprise, ENTERPRISE_VOLUME_THRESHOLD),
        ]
    }

    fn get_stored_or_default_thresholds(env: &Env) -> Vec<(FeeTier, i128)> {
        env.store()
            .get(&DataKey::Config(ConfigKey::TierThresholds))
            .unwrap_or_else(|| {
                let defaults = PaymentContract::default_tier_thresholds_for_volume();
                Vec::from_array(env, defaults)
            })
    }

    fn tier_rank(tier: &FeeTier) -> u32 {
        match tier {
            FeeTier::Standard => 0,
            FeeTier::Premium => 1,
            FeeTier::Enterprise => 2,
        }
    }

    fn calculate_tier(env: &Env, total_volume: i128) -> FeeTier {
        let thresholds = PaymentContract::get_stored_or_default_thresholds(env);
        let mut premium_threshold = PREMIUM_VOLUME_THRESHOLD;
        let mut enterprise_threshold = ENTERPRISE_VOLUME_THRESHOLD;
        for pair in thresholds.iter() {
            match pair.0 {
                FeeTier::Standard => {}
                FeeTier::Premium => premium_threshold = pair.1,
                FeeTier::Enterprise => enterprise_threshold = pair.1,
            }
        }

        if total_volume >= enterprise_threshold {
            FeeTier::Enterprise
        } else if total_volume >= premium_threshold {
            FeeTier::Premium
        } else {
            FeeTier::Standard
        }
    }

    fn validate_thresholds(thresholds: &Vec<(FeeTier, i128)>) -> Result<(), Error> {
        if thresholds.len() < 2 || thresholds.len() > 3 {
            return Err(Error::Basic(BasicError::InvalidTierThresholds));
        }

        let mut has_premium = false;
        let mut has_enterprise = false;
        let mut prev_rank: Option<u32> = None;
        let mut prev_value: Option<i128> = None;

        for pair in thresholds.iter() {
            let rank = PaymentContract::tier_rank(&pair.0);
            if let Some(r) = prev_rank {
                if rank <= r {
                    return Err(Error::Basic(BasicError::InvalidTierThresholds));
                }
            }
            if let Some(v) = prev_value {
                if pair.1 <= v {
                    return Err(Error::Basic(BasicError::InvalidTierThresholds));
                }
            }
            if pair.1 < 0 {
                return Err(Error::Basic(BasicError::InvalidTierThresholds));
            }

            match pair.0 {
                FeeTier::Premium => has_premium = true,
                FeeTier::Enterprise => has_enterprise = true,
                FeeTier::Standard => {}
            }
            prev_rank = Some(rank);
            prev_value = Some(pair.1);
        }

        if !has_premium || !has_enterprise {
            return Err(Error::Basic(BasicError::InvalidTierThresholds));
        }
        Ok(())
    }

    fn update_merchant_fee_record_post_completion(
        env: &Env,
        merchant: Address,
        amount: i128,
        fee_amount: i128,
    ) {
        let mut record = PaymentContract::get_or_default_merchant_fee_record(env, merchant.clone());
        record.total_volume += amount;
        record.total_fees_paid += fee_amount;

        // Automatic tier changes are monotonic upgrades only.
        let old_tier = record.fee_tier.clone();
        let volume_for_tier = record
            .total_volume
            .saturating_sub(record.tier_volume_baseline);
        let computed_tier = PaymentContract::calculate_tier(env, volume_for_tier);
        if PaymentContract::tier_rank(&computed_tier) > PaymentContract::tier_rank(&record.fee_tier)
        {
            record.fee_tier = computed_tier.clone();
            (MerchantTierUpgraded {
                merchant: merchant.clone(),
                old_tier,
                new_tier: computed_tier,
            })
            .publish(env);
        }

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::FeeRecord(merchant)),
            &record,
        );
    }

    // ── FEE WAIVER FUNCTIONS ───────────────────────────────────────────────────

    /// Grants a fee waiver to a merchant, reducing their platform fee by the specified BPS.
    ///
    /// The waiver applies to all future payments until it expires or is revoked.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `merchant` - The merchant to grant the waiver to.
    /// * `waiver_bps` - The fee reduction in basis points (0–10000, where 10000 = 100% waiver).
    /// * `valid_until` - The ledger timestamp at which the waiver expires.
    /// * `reason` - A human-readable reason for granting the waiver.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized or the BPS value is invalid.
    pub fn grant_fee_waiver(
        env: Env,
        admin: Address,
        merchant: Address,
        waiver_bps: u32,
        valid_until: u64,
        reason: String,
    ) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Validate waiver_bps is between 0 and 10000 (100%)
        if Self::validate_bps(waiver_bps).is_err() {
            return Err(Error::Basic(BasicError::InvalidTierThresholds));
        }

        let waiver = FeeWaiver {
            merchant: merchant.clone(),
            waiver_bps,
            valid_until,
            reason,
            granted_by: admin.clone(),
        };

        env.store().set(
            &DataKey::Customer(CustomerDataKey::FeeWaiver(merchant.clone())),
            &waiver,
        );

        (FeeWaiverGranted {
            merchant,
            waiver_bps,
            valid_until,
        })
        .publish(&env);

        Ok(())
    }

    /// Revokes an active fee waiver for a merchant.
    ///
    /// After revocation, the merchant reverts to their standard fee tier.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `merchant` - The merchant whose waiver should be revoked.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized or no waiver exists.
    pub fn revoke_fee_waiver(env: Env, admin: Address, merchant: Address) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if waiver exists
        let _waiver: FeeWaiver = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::FeeWaiver(
                merchant.clone(),
            )))
            .ok_or(Error::Payment(PaymentError::NotFound))?; // Reuse existing error

        // Remove the waiver
        env.store()
            .remove(&DataKey::Customer(CustomerDataKey::FeeWaiver(
                merchant.clone(),
            )));

        (FeeWaiverRevoked {
            merchant,
            revoked_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns the active fee waiver for a merchant, if any.
    ///
    /// Automatically removes and returns `None` if the waiver has expired.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    ///
    /// # Returns
    /// `Some(FeeWaiver)` if a valid waiver exists, `None` otherwise.
    pub fn get_fee_waiver(env: Env, merchant: Address) -> Option<FeeWaiver> {
        let waiver: Option<FeeWaiver> =
            env.store()
                .get(&DataKey::Customer(CustomerDataKey::FeeWaiver(
                    merchant.clone(),
                )));

        // Check if waiver is expired
        if let Some(w) = waiver {
            if env.ledger().timestamp() > w.valid_until {
                // Remove expired waiver and publish expiration event
                env.store()
                    .remove(&DataKey::Customer(CustomerDataKey::FeeWaiver(
                        merchant.clone(),
                    )));

                (FeeWaiverExpired { merchant }).publish(&env);
                None
            } else {
                Some(w)
            }
        } else {
            None
        }
    }

    /// Sets a negotiated fee rate for a merchant, replacing any existing override.
    ///
    /// While active, the override's `fee_bps` replaces the tier-derived rate in
    /// `get_effective_fee_bps`; fee waivers still apply on top. Once `expires_at`
    /// has passed, the merchant falls back to their tier rate.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `merchant` - The merchant to set the negotiated rate for.
    /// * `fee_bps` - The negotiated fee in basis points (1..=10000).
    /// * `expires_at` - Ledger timestamp after which the override no longer applies.
    ///
    /// # Returns
    /// `Ok(())` on success. Returns `InvalidBps` if `fee_bps` is out of range,
    /// `InvalidFeeOverrideExpiry` if `expires_at` is not in the future, or an error
    /// if the caller is not an admin.
    pub fn set_merchant_fee_override(
        env: Env,
        admin: Address,
        merchant: Address,
        fee_bps: u32,
        expires_at: u64,
    ) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        Self::validate_bps(fee_bps)?;

        if expires_at <= env.ledger().timestamp() {
            return Err(Error::FeatureExt(FeatureExtError::InvalidFeeOverrideExpiry));
        }

        let override_record = MerchantFeeOverride {
            merchant: merchant.clone(),
            fee_bps,
            expires_at,
            set_by: admin,
        };
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::FeeOverride(merchant.clone())),
            &override_record,
        );

        (MerchantFeeOverrideSet {
            merchant,
            fee_bps,
            expires_at,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns the merchant's negotiated fee override, if it is still active.
    ///
    /// Read-only: an expired override is reported as `None` but is not removed.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    ///
    /// # Returns
    /// `Some(MerchantFeeOverride)` if an override exists and has not expired, `None` otherwise.
    pub fn get_merchant_fee_override(env: Env, merchant: Address) -> Option<MerchantFeeOverride> {
        let record: Option<MerchantFeeOverride> = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::FeeOverride(merchant)));
        let record = record?;
        if env.ledger().timestamp() <= record.expires_at {
            Some(record)
        } else {
            None
        }
    }

    /// Computes the effective fee rate for a merchant after applying the negotiated
    /// override (if active) or the tier discount, then any fee waiver.
    ///
    /// Returns 0 if no fee config exists or fees are inactive.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to compute the effective fee for.
    ///
    /// # Returns
    /// The effective fee in basis points.
    pub fn get_effective_fee_bps(env: Env, merchant: Address) -> u32 {
        // Get base fee configuration
        let config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        let config = match config {
            None => return 0,
            Some(c) if !c.active => return 0,
            Some(c) => c,
        };

        PaymentContract::merchant_fee_bps(&env, merchant, config.fee_bps)
    }

    /// Internal: applies a merchant's negotiated override (or tier discount) to
    /// `base_fee_bps`, then any fee waiver. `base_fee_bps` is the platform rate
    /// (token-specific or global) before merchant adjustments.
    fn merchant_fee_bps(env: &Env, merchant: Address, base_fee_bps: u32) -> u32 {
        // A negotiated override replaces the tier-derived rate
        let active_override =
            PaymentContract::get_merchant_fee_override(env.clone(), merchant.clone());
        let base_bps = match active_override {
            Some(override_record) => override_record.fee_bps,
            None => {
                // Get merchant's tier discount
                let record =
                    PaymentContract::get_or_default_merchant_fee_record(env, merchant.clone());
                let tier_discount = PaymentContract::get_tier_discount_bps(&record.fee_tier);
                base_fee_bps - (base_fee_bps * tier_discount) / 10000
            }
        };

        // Get waiver discount
        let waiver = PaymentContract::get_fee_waiver(env.clone(), merchant);
        if let Some(w) = waiver {
            base_bps - (base_bps * w.waiver_bps) / 10000
        } else {
            base_bps
        }
    }

    // ── FEE REBATE FUNCTIONS ──────────────────────────────────────────────────

    /// Configures the fee rebate program for merchants.
    ///
    /// When active, merchants accrue a rebate on fees paid above a volume threshold,
    /// which they can later claim via `claim_fee_rebate`.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing this operation (must be a multisig admin).
    /// * `config` - The rebate configuration including BPS, threshold volume, and period.
    ///
    /// # Returns
    /// `Ok(())` on success, or an error if unauthorized.
    pub fn configure_fee_rebate(
        env: Env,
        admin: Address,
        config: FeeRebateConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let multisig: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::FeeRebateConfig), &config);
        Ok(())
    }

    /// Returns the current rebate accrual state for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to query.
    ///
    /// # Returns
    /// `Some(MerchantRebateAccrual)` if accrual data exists, `None` otherwise.
    pub fn get_rebate_accrual(env: Env, merchant: Address) -> Option<MerchantRebateAccrual> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::RebateAccrual(merchant)))
    }

    /// Claims the accrued fee rebate for a merchant.
    ///
    /// Transfers the rebate amount from accumulated fees to the merchant and resets the accrual.
    ///
    /// # Arguments
    /// * `merchant` - The merchant claiming the rebate.
    ///
    /// # Returns
    /// The rebate amount transferred on success.
    ///
    /// # Errors
    /// - `RebateConfigNotFound` if the rebate program is not configured or inactive.
    /// - `RebateThresholdNotMet` if no accrual data exists for the merchant.
    /// - `RebateAlreadyClaimed` if the accrued rebate is zero (already claimed).
    pub fn claim_fee_rebate(env: Env, merchant: Address) -> Result<i128, Error> {
        merchant.require_auth();

        let config: FeeRebateConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::FeeRebateConfig))
            .ok_or(Error::Feature(FeatureError::RebateConfigNotFound))?;

        if !config.active {
            return Err(Error::Feature(FeatureError::RebateConfigNotFound));
        }

        let accrual: MerchantRebateAccrual = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::RebateAccrual(
                merchant.clone(),
            )))
            .ok_or(Error::Feature(FeatureError::RebateThresholdNotMet))?;

        if accrual.accrued_rebate == 0 {
            return Err(Error::Feature(FeatureError::RebateAlreadyClaimed));
        }

        let rebate = accrual.accrued_rebate;

        // Deduct from accumulated fees and transfer to merchant
        let accumulated: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Payment(PaymentKey::AccumulatedFees),
            &(accumulated - rebate),
        );

        let fee_config: FeeConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::FeeConfig))
            .ok_or(Error::Feature(FeatureError::FeeConfigNotFound))?;
        let token_client = token::Client::new(&env, &fee_config.fee_token);
        token_client.transfer(&env.current_contract_address(), &merchant, &rebate);

        // Reset accrual (keep period_start and period_volume, zero out rebate)
        let reset = MerchantRebateAccrual {
            merchant: accrual.merchant,
            accrued_rebate: 0,
            period_start: accrual.period_start,
            period_volume: accrual.period_volume,
        };
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::RebateAccrual(merchant)),
            &reset,
        );

        Ok(rebate)
    }

    fn maybe_accrue_fee_rebate(
        env: &Env,
        merchant: Address,
        payment_amount: i128,
        fee_amount: i128,
    ) {
        let config: Option<FeeRebateConfig> = env
            .store()
            .get(&DataKey::Config(ConfigKey::FeeRebateConfig));
        let config = match config {
            Some(c) if c.active => c,
            _ => return,
        };

        let now = env.ledger().timestamp();

        let mut accrual: MerchantRebateAccrual = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::RebateAccrual(
                merchant.clone(),
            )))
            .unwrap_or(MerchantRebateAccrual {
                merchant: merchant.clone(),
                accrued_rebate: 0,
                period_start: now,
                period_volume: 0,
            });

        // Reset period if elapsed
        if now >= accrual.period_start + config.rebate_period_seconds {
            accrual.period_start = now;
            accrual.period_volume = 0;
            accrual.accrued_rebate = 0;
        }

        accrual.period_volume += payment_amount;

        // Only accrue rebate on volume above the threshold
        if accrual.period_volume > config.threshold_volume && fee_amount > 0 {
            let rebate = (fee_amount * (config.rebate_bps as i128)) / 10000;
            accrual.accrued_rebate += rebate;
        }

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::RebateAccrual(merchant)),
            &accrual,
        );
    }

    // ── BATCH PAYMENT OPERATIONS ──────────────────────────────────────────────

    fn validate_batch_size(len: u32) -> Result<(), Error> {
        const MAX_BATCH_SIZE: u32 = 50;
        if len == 0 || len > MAX_BATCH_SIZE {
            return Err(Error::Basic(BasicError::InvalidBatchSize));
        }
        Ok(())
    }

    /// Creates multiple payments in a single transaction.
    ///
    /// Each unique customer in the batch must authorize the transaction. Individual
    /// payment failures do not revert the entire batch — results are returned per entry.
    ///
    /// # Arguments
    /// * `entries` - A vector of `BatchPaymentEntry` structs describing each payment.
    ///
    /// # Returns
    /// A vector of `BatchResult` indicating success/failure for each entry.
    ///
    /// # Errors
    /// - `InvalidBatchSize` if the batch is empty or exceeds 50 entries.
    /// - `ContractPaused` if the contract is paused.
    pub fn create_batch_payment(
        env: Env,
        entries: Vec<BatchPaymentEntry>,
    ) -> Result<Vec<BatchResult>, Error> {
        Self::require_not_paused(&env, "create_batch_payment")?;
        PaymentContract::validate_batch_size(entries.len())?;

        // Require auth for all unique customers in the batch
        let mut seen_customers: Vec<Address> = Vec::new(&env);
        for entry in entries.iter() {
            if !seen_customers.contains(&entry.customer) {
                entry.customer.require_auth();
                seen_customers.push_back(entry.customer.clone());
            }
        }

        let mut results = Vec::new(&env);

        for entry in entries.iter() {
            let result = PaymentContract::do_create_payment(
                &env,
                entry.customer.clone(),
                entry.customer.clone(),
                entry.merchant.clone(),
                entry.amount,
                entry.token.clone(),
                entry.currency.clone(),
                entry.expiration_duration,
                entry.metadata.clone(),
            );

            match result {
                Ok(payment_id) => {
                    results.push_back(BatchResult {
                        payment_id,
                        success: true,
                        error_code: None,
                    });
                }
                Err(e) => {
                    results.push_back(BatchResult {
                        payment_id: 0,
                        success: false,
                        error_code: Some(e.to_u32()),
                    });
                }
            }
        }

        Ok(results)
    }

    /// Completes multiple payments in a single transaction.
    ///
    /// Only admin (multisig) users may call this. Each payment is individually
    /// completed — failures do not revert the batch.
    ///
    /// # Arguments
    /// * `admin` - The admin authorizing the batch completion.
    /// * `payment_ids` - A vector of payment IDs to complete.
    ///
    /// # Returns
    /// A vector of `BatchResult` indicating success/failure for each payment.
    ///
    /// # Errors
    /// - `InvalidBatchSize` if the batch is empty or exceeds 50 entries.
    /// - `Unauthorized` if the caller is not a multisig admin.
    /// - `ContractPaused` if the contract is paused.
    pub fn complete_batch_payment(
        env: Env,
        admin: Address,
        payment_ids: Vec<u64>,
    ) -> Result<Vec<BatchResult>, Error> {
        Self::require_not_paused(&env, "complete_batch_payment")?;
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        PaymentContract::validate_batch_size(payment_ids.len())?;

        let mut results = Vec::new(&env);

        for payment_id in payment_ids.iter() {
            let result = PaymentContract::do_complete_payment(&env, payment_id, admin.clone());

            match result {
                Ok(()) => {
                    results.push_back(BatchResult {
                        payment_id,
                        success: true,
                        error_code: None,
                    });
                }
                Err(e) => {
                    results.push_back(BatchResult {
                        payment_id,
                        success: false,
                        error_code: Some(e.to_u32()),
                    });
                }
            }
        }

        Ok(results)
    }

    /// Cancels multiple payments in a single transaction.
    ///
    /// The caller must be authorized for each payment (customer, merchant, or admin).
    /// Individual cancellation failures do not revert the batch.
    ///
    /// # Arguments
    /// * `caller` - The address authorizing the cancellations.
    /// * `payment_ids` - A vector of payment IDs to cancel.
    ///
    /// # Returns
    /// A vector of `BatchResult` indicating success/failure for each payment.
    ///
    /// # Errors
    /// - `InvalidBatchSize` if the batch is empty or exceeds 50 entries.
    /// - `ContractPaused` if the contract is paused.
    pub fn cancel_batch_payment(
        env: Env,
        caller: Address,
        payment_ids: Vec<u64>,
    ) -> Result<Vec<BatchResult>, Error> {
        Self::require_not_paused(&env, "cancel_batch_payment")?;
        caller.require_auth();

        PaymentContract::validate_batch_size(payment_ids.len())?;

        let mut results = Vec::new(&env);

        for payment_id in payment_ids.iter() {
            let result = PaymentContract::do_cancel_payment(&env, caller.clone(), payment_id);

            match result {
                Ok(()) => {
                    results.push_back(BatchResult {
                        payment_id,
                        success: true,
                        error_code: None,
                    });
                }
                Err(e) => {
                    results.push_back(BatchResult {
                        payment_id,
                        success: false,
                        error_code: Some(e.to_u32()),
                    });
                }
            }
        }

        Ok(results)
    }

    /// Creates a batch of payments atomically with aggregated transfers.
    ///
    /// Validates each entry (currency, metadata, sanctions, rate limits, spend limits),
    /// creates payment records, and executes token transfers. Transfers to merchants
    /// are aggregated by token/merchant pair for gas efficiency.
    ///
    /// # Arguments
    /// * `admin` - Admin address initiating the batch (must be a multi-sig admin).
    /// * `entries` - Vector of `BatchPaymentEntry` items to process.
    ///
    /// # Returns
    /// A vector of `BatchResult` indicating success/failure and payment ID for each entry.
    ///
    /// # Errors
    /// Returns an error if the contract is paused, admin is unauthorized,
    /// or the batch size exceeds the configured maximum.
    pub fn create_payment_batch_optimized(
        env: Env,
        admin: Address,
        entries: Vec<BatchPaymentEntry>,
    ) -> Result<Vec<BatchResult>, Error> {
        Self::require_not_paused(&env, "create_payment_batch_optimized")?;
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        PaymentContract::validate_batch_size(entries.len())?;

        // Require auth for all unique customers in the batch
        let mut seen_customers: Vec<Address> = Vec::new(&env);
        for entry in entries.iter() {
            if !seen_customers.contains(&entry.customer) {
                entry.customer.require_auth();
                seen_customers.push_back(entry.customer.clone());
            }
        }

        let mut results = Vec::new(&env);

        for entry in entries.iter() {
            // Validate currency
            if !PaymentContract::is_valid_currency(&entry.currency) {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(Error::Basic(BasicError::InvalidCurrency).to_u32()),
                });
                continue;
            }

            // Validate metadata size
            if entry.metadata.len() > MAX_METADATA_SIZE {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(Error::Basic(BasicError::MetadataTooLarge).to_u32()),
                });
                continue;
            }

            // Enforce sanctions/flag checks
            if PaymentContract::is_address_flagged(env.clone(), entry.customer.clone())
                && !PaymentContract::is_allowlisted(&env, &entry.customer)
            {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(Error::Basic(BasicError::AddressFlagged).to_u32()),
                });
                continue;
            }

            // Check rate limits
            if let Err(e) =
                PaymentContract::check_rate_limit_internal(&env, &entry.customer, entry.amount)
            {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(e.to_u32()),
                });
                continue;
            }

            // Issue #669: merchant registry enforcement
            if let Err(e) = Self::require_registered_merchant(&env, &entry.merchant) {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(e.to_u32()),
                });
                continue;
            }

            // Check merchant rate limits
            if let Err(e) =
                PaymentContract::check_merchant_rate_limit(&env, &entry.merchant, entry.amount)
            {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(e.to_u32()),
                });
                continue;
            }

            // Check customer spend limit
            if let Err(e) =
                PaymentContract::check_and_update_spend_limit(&env, &entry.customer, entry.amount)
            {
                results.push_back(BatchResult {
                    payment_id: 0,
                    success: false,
                    error_code: Some(e.to_u32()),
                });
                continue;
            }

            // Create payment record
            let counter: u64 = env
                .store()
                .get(&DataKey::Payment(PaymentKey::Counter))
                .unwrap_or(0);
            let payment_id = counter + 1;

            let current_timestamp = env.ledger().timestamp();
            let expires_at = if entry.expiration_duration > 0 {
                current_timestamp + entry.expiration_duration
            } else {
                0
            };

            let payment = Payment {
                id: payment_id,
                customer: entry.customer.clone(),
                payer: entry.customer.clone(),
                merchant: entry.merchant.clone(),
                amount: entry.amount,
                token: entry.token.clone(),
                currency: entry.currency.clone(),
                status: PaymentStatus::Pending, // completed via do_complete_payment below
                created_at: current_timestamp,
                expires_at,
                metadata: entry.metadata.clone(),
                notes: String::from_str(&env, ""),
                refunded_amount: 0,
            };

            env.store()
                .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
            env.store()
                .set(&DataKey::Payment(PaymentKey::Counter), &payment_id);
            PaymentContract::record_status_change(
                &env,
                payment_id,
                PaymentStatus::Pending,
                entry.customer.clone(),
            );

            // Index by customer
            let customer_count: u64 = env
                .store()
                .get(&DataKey::Customer(CustomerDataKey::PaymentCount(
                    entry.customer.clone(),
                )))
                .unwrap_or(0);
            env.store().set(
                &DataKey::Customer(CustomerDataKey::Payments(
                    entry.customer.clone(),
                    customer_count,
                )),
                &payment_id,
            );
            env.store().set(
                &DataKey::Customer(CustomerDataKey::PaymentCount(entry.customer.clone())),
                &(customer_count + 1),
            );

            // Index by merchant
            let merchant_count: u64 = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::PaymentCount(
                    entry.merchant.clone(),
                )))
                .unwrap_or(0);
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::Payments(
                    entry.merchant.clone(),
                    merchant_count,
                )),
                &payment_id,
            );
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::PaymentCount(entry.merchant.clone())),
                &(merchant_count + 1),
            );

            // Paged merchant payment index (100 entries per page)
            {
                const PAGE_SIZE: u64 = 100;
                let page_num = merchant_count / PAGE_SIZE;
                let mut page: Vec<u64> = env
                    .store()
                    .get(&DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(
                        entry.merchant.clone(),
                        page_num,
                    )))
                    .unwrap_or_else(|| Vec::new(&env));
                page.push_back(payment_id);
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(
                        entry.merchant.clone(),
                        page_num,
                    )),
                    &page,
                );
            }

            // Complete through the shared path so the platform fee (including
            // the risk surcharge), finality-delay hold, payment forwarding,
            // loyalty accrual, fee-rebate accrual, auto-escrow and analytics
            // are all applied — identical to a normal payment completion.
            match PaymentContract::do_complete_payment(&env, payment_id, admin.clone()) {
                Ok(()) => results.push_back(BatchResult {
                    payment_id,
                    success: true,
                    error_code: None,
                }),
                Err(e) => results.push_back(BatchResult {
                    payment_id,
                    success: false,
                    error_code: Some(e.to_u32()),
                }),
            }
        }

        Ok(results)
    }

    /// Estimates the gas cost for executing a batch payment operation.
    ///
    /// Uses a rough heuristic based on entry count and unique token/merchant groups.
    ///
    /// # Arguments
    /// * `entries` - The batch payment entries to estimate gas for.
    ///
    /// # Returns
    /// Estimated gas units as a `u32`.
    pub fn get_batch_gas_estimate(env: Env, entries: Vec<BatchPaymentEntry>) -> u32 {
        // Estimate based on number of entries and groups
        let mut groups: Vec<(Address, Address)> = Vec::new(&env);
        for entry in entries.iter() {
            let mut found = false;
            for g in groups.iter() {
                if g.0 == entry.token && g.1 == entry.merchant {
                    found = true;
                    break;
                }
            }
            if !found {
                groups.push_back((entry.token.clone(), entry.merchant.clone()));
            }
        }
        // Rough estimate: base cost + per entry + per group
        1000 + entries.len() * 500 + groups.len() * 300
    }

    /// Creates a conditional payment that is only completed when a specified condition is met.
    ///
    /// The payment is created in `Pending` status and stored with its condition.
    /// The condition can be time-based, oracle-based, or cross-contract state-based.
    ///
    /// # Arguments
    /// * `customer` - The customer initiating the payment (must authorize).
    /// * `merchant` - The merchant receiving the payment.
    /// * `amount` - Payment amount in base token units.
    /// * `token` - Address of the token contract.
    /// * `currency` - Currency enum for the payment.
    /// * `expiration_duration` - Seconds until the payment expires (0 for no expiration).
    /// * `metadata` - Optional descriptive metadata string.
    /// * `condition` - The `ConditionType` that must be satisfied to complete payment.
    ///
    /// # Returns
    /// The payment ID on success.
    ///
    /// # Errors
    /// Returns an error if the base payment creation fails.
    pub fn create_conditional_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        currency: Currency,
        expiration_duration: u64,
        metadata: String,
        condition: ConditionType,
    ) -> Result<u64, Error> {
        customer.require_auth();

        // Create the base payment first
        let payment_id = PaymentContract::do_create_payment(
            &env,
            customer.clone(),
            customer.clone(),
            merchant.clone(),
            amount,
            token.clone(),
            currency,
            expiration_duration,
            metadata,
        )?;

        // Create the conditional payment
        let conditional_payment = ConditionalPayment {
            payment_id,
            condition: condition.clone(),
            condition_met: false,
            evaluated_at: None,
        };

        env.store().set(
            &DataKey::State(StateDataKey::ConditionalPayment(payment_id)),
            &conditional_payment,
        );

        // Publish event with condition type
        let condition_type_str = match &condition {
            ConditionType::TimestampAfter(_) => String::from_str(&env, "TimestampAfter"),
            ConditionType::TimestampBefore(_) => String::from_str(&env, "TimestampBefore"),
            ConditionType::OraclePrice(_, _, _, _) => String::from_str(&env, "OraclePrice"),
            ConditionType::CrossContractState(_, _) => String::from_str(&env, "CrossContractState"),
        };

        (ConditionalPaymentCreated {
            payment_id,
            condition_type: condition_type_str,
        })
        .publish(&env);

        Ok(payment_id)
    }

    /// Evaluates the condition of a conditional payment and caches the result.
    ///
    /// For time-based conditions, compares the current ledger timestamp against
    /// the target. For cross-contract conditions, invokes the target contract
    /// to retrieve its state hash. Oracle conditions are not yet supported.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the conditional payment to evaluate.
    ///
    /// # Returns
    /// `true` if the condition is met, `false` otherwise.
    ///
    /// # Errors
    /// Returns an error if the conditional payment is not found or if
    /// oracle/cross-contract evaluation fails.
    pub fn evaluate_condition(env: Env, payment_id: u64) -> Result<bool, Error> {
        let mut conditional_payment: ConditionalPayment = env
            .store()
            .get(&DataKey::State(StateDataKey::ConditionalPayment(
                payment_id,
            )))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        // Return cached result if already evaluated
        if let Some(_evaluated_at) = conditional_payment.evaluated_at {
            return Ok(conditional_payment.condition_met);
        }

        let current_timestamp = env.ledger().timestamp();
        let condition_met = match &conditional_payment.condition {
            ConditionType::TimestampAfter(timestamp) => current_timestamp > *timestamp,
            ConditionType::TimestampBefore(timestamp) => current_timestamp < *timestamp,
            ConditionType::OraclePrice(_oracle_contract, _asset, _threshold, _comparison) => {
                // Mock oracle call - in real implementation this would call the oracle contract
                // For now, return false to indicate oracle call failed
                return Err(Error::Basic(BasicError::OracleCallFailed));
            }
            ConditionType::CrossContractState(target_contract, expected_state_hash) => {
                let fetched = env
                    .try_invoke_contract::<BytesN<32>, Error>(
                        target_contract,
                        &Symbol::new(&env, "get_state_hash"),
                        Vec::new(&env),
                    )
                    .map_err(|_| Error::Feature(FeatureError::ConditionEvaluationFailed))?
                    .map_err(|_| Error::Feature(FeatureError::ConditionEvaluationFailed))?;
                fetched == *expected_state_hash
            }
        };

        // Cache the result
        conditional_payment.condition_met = condition_met;
        conditional_payment.evaluated_at = Some(current_timestamp);

        env.store().set(
            &DataKey::State(StateDataKey::ConditionalPayment(payment_id)),
            &conditional_payment,
        );

        (ConditionEvaluated {
            payment_id,
            met: condition_met,
            evaluated_at: current_timestamp,
        })
        .publish(&env);

        Ok(condition_met)
    }

    /// Completes a conditional payment after evaluating its condition.
    ///
    /// Only an admin can call this function. The payment must be in `Pending` status,
    /// not expired, and the condition must evaluate to `true`.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `payment_id` - The ID of the conditional payment to complete.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the admin is unauthorized, payment not found,
    /// already processed, expired, or condition not met.
    pub fn complete_conditional_payment(
        env: Env,
        admin: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        // Check if conditional payment exists
        if !env
            .store()
            .has(&DataKey::State(StateDataKey::ConditionalPayment(
                payment_id,
            )))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Check if payment is expired
        if PaymentContract::is_payment_expired(&env, payment_id) {
            return Err(Error::Payment(PaymentError::Expired));
        }

        // Evaluate condition
        let condition_met = PaymentContract::evaluate_condition(env.clone(), payment_id)?;
        if !condition_met {
            return Err(Error::Feature(FeatureError::ConditionNotMet));
        }

        // Complete the payment
        PaymentContract::do_complete_payment(&env, payment_id, admin)?;

        Ok(())
    }

    /// Executes a conditional payment if its condition is met.
    ///
    /// Unlike `complete_conditional_payment`, this can be called by anyone.
    /// It evaluates the condition and completes the payment atomically.
    /// If already completed, it returns `Ok(())` silently.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the conditional payment.
    ///
    /// # Returns
    /// `Ok(())` on success or if already completed.
    ///
    /// # Errors
    /// Returns an error if the payment is not found, not in pending status,
    /// or the condition is not met.
    pub fn execute_if_condition_met(env: Env, payment_id: u64) -> Result<(), Error> {
        if !env
            .store()
            .has(&DataKey::State(StateDataKey::ConditionalPayment(
                payment_id,
            )))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }
        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.status == PaymentStatus::Completed {
            return Ok(());
        }
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        let condition_met = PaymentContract::evaluate_condition(env.clone(), payment_id)?;
        if !condition_met {
            return Err(Error::Feature(FeatureError::ConditionNotMet));
        }
        // Permissionless execution: the contract itself is the recorded actor.
        PaymentContract::do_complete_payment(&env, payment_id, env.current_contract_address())
    }

    /// Retrieves the conditional payment record for a given payment ID.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the conditional payment.
    ///
    /// # Returns
    /// The `ConditionalPayment` record.
    ///
    /// # Errors
    /// Returns `PaymentError::NotFound` if no conditional payment exists.
    pub fn get_conditional_payment(env: Env, payment_id: u64) -> Result<ConditionalPayment, Error> {
        env.store()
            .get(&DataKey::State(StateDataKey::ConditionalPayment(
                payment_id,
            )))
            .ok_or(Error::Payment(PaymentError::NotFound))
    }

    // ── ANALYTICS FUNCTIONS ────────────────────────────────────────────────

    /// Returns the global payment analytics for the entire platform.
    ///
    /// # Returns
    /// A `PaymentAnalytics` struct with aggregate counts and volume totals.
    /// Returns zeroed defaults if no analytics data has been recorded.
    pub fn get_payment_analytics(env: Env) -> PaymentAnalytics {
        env.store()
            .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
            .unwrap_or(PaymentAnalytics {
                total_payments_created: 0,
                total_payments_completed: 0,
                total_payments_cancelled: 0,
                total_payments_refunded: 0,
                total_volume: 0,
                total_refunded_volume: 0,
                unique_customers: 0,
                unique_merchants: 0,
            })
    }

    /// Returns the monthly recurring revenue (MRR) of a merchant's active subscriptions in `token` (#965).
    ///
    /// The value is maintained incrementally on every subscription write, so this is a
    /// single storage read. Only subscriptions with status `Active` count; each contributes
    /// `amount * 30 days / interval`.
    ///
    /// # Arguments
    /// * `merchant` - The merchant whose recurring revenue is queried.
    /// * `token` - The token the subscriptions are billed in.
    ///
    /// # Returns
    /// The MRR as `i128` in the token's smallest unit. Returns 0 if none exists.
    pub fn get_merchant_mrr(env: Env, merchant: Address, token: Address) -> i128 {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::MrrTotal(
                merchant, token,
            )))
            .unwrap_or(0)
    }

    /// Returns analytics data for a specific merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query analytics for.
    ///
    /// # Returns
    /// A `MerchantAnalytics` struct with per-merchant payment counts and volume.
    /// Returns zeroed defaults if no analytics data exists for this merchant.
    pub fn get_merchant_analytics(env: Env, merchant: Address) -> MerchantAnalytics {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::Analytics(merchant)))
            .unwrap_or(MerchantAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_completed: 0,
                total_cancelled: 0,
                total_refunded: 0,
                total_refunded_volume: 0,
            })
    }

    /// Returns the total transaction volume for a specific merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address.
    ///
    /// # Returns
    /// Total volume as `i128`.
    pub fn get_merchant_total_volume(env: Env, merchant: Address) -> i128 {
        PaymentContract::get_merchant_analytics(env, merchant).total_volume
    }

    /// Returns analytics data for a specific customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query analytics for.
    ///
    /// # Returns
    /// A `CustomerAnalytics` struct with payment counts, volume, and behavioral metrics.
    pub fn get_customer_analytics(env: Env, customer: Address) -> CustomerAnalytics {
        env.store()
            .get(&DataKey::Customer(CustomerDataKey::Analytics(customer)))
            .unwrap_or(PaymentContract::default_customer_analytics())
    }

    /// Returns the top merchants by volume for a given customer, up to the specified limit.
    ///
    /// # Arguments
    /// * `customer` - The customer address.
    /// * `limit` - Maximum number of merchants to return.
    ///
    /// # Returns
    /// A vector of `(Address, i128)` tuples representing (merchant, total_volume),
    /// sorted by descending volume.
    pub fn get_customer_top_merchants(
        env: Env,
        customer: Address,
        limit: u32,
    ) -> Vec<(Address, i128)> {
        let count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::MerchantCount(
                customer.clone(),
            )))
            .unwrap_or(0);

        let mut pairs: Vec<(Address, i128)> = Vec::new(&env);
        for i in 0..count {
            if let Some(merchant) =
                env.store()
                    .get::<Address>(&DataKey::Customer(CustomerDataKey::MerchantList(
                        customer.clone(),
                        i,
                    )))
            {
                let vol: i128 = env
                    .store()
                    .get(&DataKey::Customer(CustomerDataKey::MerchantVolume(
                        customer.clone(),
                        merchant.clone(),
                    )))
                    .unwrap_or(0);
                pairs.push_back((merchant, vol));
            }
        }

        // Select top `limit` by descending volume (selection without in-place swap)
        let result_len = core::cmp::min(pairs.len(), limit);
        let mut result: Vec<(Address, i128)> = Vec::new(&env);
        let mut selected: Vec<bool> = Vec::new(&env);
        for _ in 0..pairs.len() {
            selected.push_back(false);
        }

        for _ in 0..result_len {
            let mut best_idx: u32 = 0;
            let mut best_vol: i128 = -1;
            for j in 0..pairs.len() {
                if !selected.get(j).unwrap_or(true) {
                    let vol = pairs.get(j).map(|(_, v)| v).unwrap_or(0);
                    if vol > best_vol {
                        best_vol = vol;
                        best_idx = j;
                    }
                }
            }
            if best_vol >= 0 {
                result.push_back(pairs.get(best_idx).unwrap());
                selected.set(best_idx, true);
            }
        }
        result
    }

    /// Returns the total spending volume for a customer in a specific month.
    ///
    /// # Arguments
    /// * `customer` - The customer address.
    /// * `month_timestamp` - Unix timestamp representing the start of the month.
    ///
    /// # Returns
    /// Volume as `i128` for the specified month. Returns 0 if no data exists.
    pub fn get_customer_monthly_volume(env: Env, customer: Address, month_timestamp: u64) -> i128 {
        env.store()
            .get(&DataKey::Customer(CustomerDataKey::MonthlyVolume(
                customer,
                month_timestamp,
            )))
            .unwrap_or(0)
    }

    /// Returns hourly analytics buckets for a merchant within a time range.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address.
    /// * `from` - Start timestamp (inclusive).
    /// * `to` - End timestamp (exclusive).
    ///
    /// # Returns
    /// A vector of `AnalyticsBucket` for each hour that has recorded data.
    ///
    /// # Errors
    /// Returns an error if `from >= to`.
    pub fn get_merchant_analytics_range(
        env: Env,
        merchant: Address,
        from: u64,
        to: u64,
    ) -> Result<Vec<AnalyticsBucket>, Error> {
        if from >= to {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        let mut out = Vec::new(&env);
        let mut bucket_start = PaymentContract::hour_bucket_start(from);
        while bucket_start < to {
            if let Some(bucket) = env.store().get::<AnalyticsBucket>(&DataKey::Merchant(
                MerchantDataKey::AnalyticsBucket(merchant.clone(), bucket_start),
            )) {
                out.push_back(bucket);
            }
            bucket_start += 3600;
        }
        Ok(out)
    }

    /// Returns the platform-wide daily analytics bucket for a given day.
    ///
    /// # Arguments
    /// * `day_timestamp` - Any timestamp within the target day.
    ///
    /// # Returns
    /// An `AnalyticsBucket` with aggregated daily metrics (payments, volume, refunds, failures).
    pub fn get_platform_analytics_daily(env: Env, day_timestamp: u64) -> AnalyticsBucket {
        let day_start = PaymentContract::day_bucket_start(day_timestamp);
        env.store()
            .get(&DataKey::Feature(FeatureKey::PlatformAnalyticsDaily(
                day_start,
            )))
            .unwrap_or(AnalyticsBucket {
                bucket_start: day_start,
                bucket_end: day_start + 86400,
                total_payments: 0,
                total_volume: 0,
                total_refunds: 0,
                failed_count: 0,
            })
    }

    /// Returns the daily settlement summary of a merchant for one UTC day (#765).
    ///
    /// The summary lets a merchant reconcile a single day against their books:
    /// how many payments were created, the gross volume, the platform fees
    /// collected, the refunds processed and the resulting net volume.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to report on.
    /// * `day_index` - The UTC day to report on. The canonical identifier is
    ///   the ordinal of the day (`days since the Unix epoch`); a day-start
    ///   timestamp is accepted as well.
    ///
    /// # Returns
    /// A `MerchantDailySettlement` record. Days without activity return a
    /// zero-valued record.
    pub fn get_merchant_daily_settlement(
        env: Env,
        merchant: Address,
        day_index: u64,
    ) -> MerchantDailySettlement {
        let day_index = PaymentContract::resolve_day_index(day_index);
        PaymentContract::daily_settlement_bucket(&env, &merchant, day_index)
    }

    /// Reads the stored settlement bucket of a merchant for an exact day.
    fn daily_settlement_bucket(
        env: &Env,
        merchant: &Address,
        day_index: u64,
    ) -> MerchantDailySettlement {
        let key = DataKey::Merchant(MerchantDataKey::DailySettlement(
            merchant.clone(),
            day_index,
        ));
        env.store()
            .get(&key)
            .unwrap_or_else(|| PaymentContract::empty_daily_settlement(merchant, day_index))
    }

    /// Returns the daily settlement summaries of a merchant for a range of days
    /// (#765).
    ///
    /// The range is half-open, `[from_day_index, to_day_index)`. Days without
    /// activity are reported as zero-valued entries so the result can be used
    /// as a report. At most `max_days` entries are returned, so a long range
    /// has to be requested in several calls.
    ///
    /// # Arguments
    /// * `merchant` - The merchant to report on.
    /// * `from_day_index` - First day of the range (inclusive).
    /// * `to_day_index` - Day after the last day of the range (exclusive).
    /// * `max_days` - Maximum number of days to return.
    ///
    /// # Returns
    /// A `Vec<MerchantDailySettlement>` ordered from the oldest day to the
    /// newest.
    pub fn get_merchant_settlement_range(
        env: Env,
        merchant: Address,
        from_day_index: u64,
        to_day_index: u64,
        max_days: u32,
    ) -> Vec<MerchantDailySettlement> {
        let from = PaymentContract::resolve_day_index(from_day_index);
        let to = PaymentContract::resolve_day_index(to_day_index);
        let mut out = Vec::new(&env);
        let mut day = from;
        let mut returned = 0u32;
        while day < to && returned < max_days {
            let bucket = PaymentContract::daily_settlement_bucket(&env, &merchant, day);
            out.push_back(bucket);
            day += 1;
            returned += 1;
        }
        out
    }

    /// Returns the top merchants across the platform by total volume.
    ///
    /// # Arguments
    /// * `limit` - Maximum number of merchants to return.
    ///
    /// # Returns
    /// A vector of `(Address, i128)` tuples representing (merchant, total_volume),
    /// sorted by descending volume.
    pub fn get_top_merchants_by_volume(env: Env, limit: u32) -> Vec<(Address, i128)> {
        let count: u64 = env
            .store()
            .get(&DataKey::Config(ConfigKey::GlobalMerchantCount))
            .unwrap_or(0);
        let mut pairs: Vec<(Address, i128)> = Vec::new(&env);
        for i in 0..count {
            if let Some(merchant) = env
                .store()
                .get::<Address>(&DataKey::Merchant(MerchantDataKey::GlobalList(i)))
            {
                let analytics =
                    PaymentContract::get_merchant_analytics(env.clone(), merchant.clone());
                pairs.push_back((merchant, analytics.total_volume));
            }
        }

        let result_len = core::cmp::min(pairs.len(), limit);
        let mut result: Vec<(Address, i128)> = Vec::new(&env);
        let mut selected: Vec<bool> = Vec::new(&env);
        for _ in 0..pairs.len() {
            selected.push_back(false);
        }
        for _ in 0..result_len {
            let mut best_idx: u32 = 0;
            let mut best_vol: i128 = i128::MIN;
            for j in 0..pairs.len() {
                if !selected.get(j).unwrap_or(true) {
                    let vol = pairs.get(j).map(|(_, v)| v).unwrap_or(0);
                    if vol > best_vol {
                        best_vol = vol;
                        best_idx = j;
                    }
                }
            }
            if best_vol != i128::MIN {
                result.push_back(pairs.get(best_idx).unwrap());
                selected.set(best_idx, true);
            }
        }
        result
    }

    fn hour_bucket_start(ts: u64) -> u64 {
        (ts / 3600) * 3600
    }

    fn day_bucket_start(ts: u64) -> u64 {
        (ts / 86400) * 86400
    }

    fn update_merchant_bucket(
        env: &Env,
        merchant: Address,
        ts: u64,
        payment_delta: u64,
        volume_delta: i128,
        refund_delta: i128,
        failed_delta: u64,
    ) {
        let bucket_start = PaymentContract::hour_bucket_start(ts);
        let mut bucket: AnalyticsBucket = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::AnalyticsBucket(
                merchant.clone(),
                bucket_start,
            )))
            .unwrap_or(AnalyticsBucket {
                bucket_start,
                bucket_end: bucket_start + 3600,
                total_payments: 0,
                total_volume: 0,
                total_refunds: 0,
                failed_count: 0,
            });
        bucket.total_payments += payment_delta;
        bucket.total_volume += volume_delta;
        bucket.total_refunds += refund_delta;
        bucket.failed_count += failed_delta;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::AnalyticsBucket(merchant, bucket_start)),
            &bucket,
        );
    }

    /// Ordinal of the UTC day a timestamp falls in (days since the Unix epoch).
    fn day_index(ts: u64) -> u64 {
        ts / SECONDS_PER_DAY
    }

    /// Resolves the day a caller is referring to.
    ///
    /// The canonical identifier of a day is its ordinal (`day_index`), but a
    /// day-start timestamp is accepted as well so that callers can pass either
    /// form. Values below one day are always treated as an ordinal.
    fn resolve_day_index(value: u64) -> u64 {
        if value >= SECONDS_PER_DAY {
            value / SECONDS_PER_DAY
        } else {
            value
        }
    }

    /// Builds an empty settlement bucket for a merchant and day (#765).
    fn empty_daily_settlement(merchant: &Address, day_index: u64) -> MerchantDailySettlement {
        MerchantDailySettlement {
            merchant: merchant.clone(),
            day_index,
            day_start: day_index * SECONDS_PER_DAY,
            day_end: day_index * SECONDS_PER_DAY + SECONDS_PER_DAY,
            payment_count: 0,
            gross_volume: 0,
            total_fees: 0,
            refund_volume: 0,
            net_volume: 0,
        }
    }

    /// Updates a merchant's settlement bucket for the UTC day of `ts` (#765).
    ///
    /// Buckets roll over at UTC day boundaries: the ledger timestamp decides
    /// which day a payment, fee or refund is booked on.
    fn update_merchant_daily_settlement(
        env: &Env,
        merchant: Address,
        ts: u64,
        count_delta: u64,
        gross_delta: i128,
        fee_delta: i128,
        refund_delta: i128,
    ) {
        let day_index = PaymentContract::day_index(ts);
        let key = DataKey::Merchant(MerchantDataKey::DailySettlement(
            merchant.clone(),
            day_index,
        ));
        let mut bucket: MerchantDailySettlement = env
            .store()
            .get(&key)
            .unwrap_or_else(|| PaymentContract::empty_daily_settlement(&merchant, day_index));

        bucket.payment_count += count_delta;
        bucket.gross_volume += gross_delta;
        bucket.total_fees += fee_delta;
        bucket.refund_volume += refund_delta;
        bucket.net_volume = bucket.gross_volume - bucket.total_fees - bucket.refund_volume;

        env.store().set(&key, &bucket);
    }

    fn update_platform_daily_bucket(
        env: &Env,
        ts: u64,
        volume_delta: i128,
        refund_delta: i128,
        failed_delta: u64,
    ) {
        let day_start = PaymentContract::day_bucket_start(ts);
        let mut bucket: AnalyticsBucket = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PlatformAnalyticsDaily(
                day_start,
            )))
            .unwrap_or(AnalyticsBucket {
                bucket_start: day_start,
                bucket_end: day_start + 86400,
                total_payments: 0,
                total_volume: 0,
                total_refunds: 0,
                failed_count: 0,
            });
        if volume_delta > 0 {
            bucket.total_payments += 1;
        }
        bucket.total_volume += volume_delta;
        bucket.total_refunds += refund_delta;
        bucket.failed_count += failed_delta;
        env.store().set(
            &DataKey::Feature(FeatureKey::PlatformAnalyticsDaily(day_start)),
            &bucket,
        );
    }

    fn default_customer_analytics() -> CustomerAnalytics {
        CustomerAnalytics {
            total_payments: 0,
            total_volume: 0,
            total_refunds: 0,
            avg_transaction_size: 0,
            peak_hour: 0,
            top_merchant: None,
            top_merchant_volume: 0,
            first_payment_at: 0,
            last_payment_at: 0,
        }
    }

    // ── PAUSE FUNCTIONS ────────────────────────────────────────────────────

    /// Pauses the entire contract, blocking all guarded functions.
    ///
    /// Only callable by a multi-sig admin. Records the pause event
    /// in the pause history for audit purposes.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `reason` - Human-readable reason for pausing.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an authorized admin.
    pub fn pause_contract(env: Env, admin: Address, reason: String) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let now = env.ledger().timestamp();
        let pause_state = if let Some(mut state) = env
            .store()
            .get::<PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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
        env.store()
            .set(&DataKey::Config(ConfigKey::PauseStateKey), &pause_state);
        let history_count: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::PauseHistoryCount))
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: String::from_str(&env, "global"),
            paused: true,
            changed_by: admin.clone(),
            changed_at: now,
            reason: reason.clone(),
        };
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryEntry(history_count)),
            &entry,
        );
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryCount),
            &(history_count + 1),
        );
        (ContractPausedEvent {
            paused_by: admin,
            reason,
            paused_at: now,
        })
        .publish(&env);
        Ok(())
    }

    /// Unpauses the entire contract, re-enabling all guarded functions.
    ///
    /// Only callable by a multi-sig admin. Records the unpause event
    /// in the pause history for audit purposes.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an authorized admin.
    pub fn unpause_contract(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if let Some(mut state) = env
            .store()
            .get::<PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
        {
            state.globally_paused = false;
            env.store()
                .set(&DataKey::Config(ConfigKey::PauseStateKey), &state);
        }
        let now = env.ledger().timestamp();
        let history_count: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::PauseHistoryCount))
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: String::from_str(&env, "global"),
            paused: false,
            changed_by: admin.clone(),
            changed_at: now,
            reason: String::from_str(&env, ""),
        };
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryEntry(history_count)),
            &entry,
        );
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryCount),
            &(history_count + 1),
        );
        (ContractUnpausedEvent {
            unpaused_by: admin,
            unpaused_at: now,
        })
        .publish(&env);
        Ok(())
    }

    /// Pauses a specific function, preventing it from being called.
    ///
    /// Only callable by a multi-sig admin. The operation is idempotent;
    /// pausing an already-paused function is a no-op.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `function_name` - The name of the function to pause.
    /// * `reason` - Human-readable reason for the pause.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an authorized admin.
    pub fn pause_function(
        env: Env,
        admin: Address,
        function_name: String,
        reason: String,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let now = env.ledger().timestamp();
        let mut pause_state = if let Some(state) = env
            .store()
            .get::<PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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
        // Idempotent: only add if not already in list
        if !pause_state.paused_functions.contains(&function_name) {
            pause_state
                .paused_functions
                .push_back(function_name.clone());
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::PauseStateKey), &pause_state);
        let history_count: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::PauseHistoryCount))
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: function_name.clone(),
            paused: true,
            changed_by: admin.clone(),
            changed_at: now,
            reason: reason.clone(),
        };
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryEntry(history_count)),
            &entry,
        );
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryCount),
            &(history_count + 1),
        );
        (FunctionPausedEvent {
            function_name,
            paused_by: admin,
            reason,
        })
        .publish(&env);
        Ok(())
    }

    /// Unpauses a specific function, allowing it to be called again.
    ///
    /// Only callable by a multi-sig admin. Records the unpause event
    /// in the pause history.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `function_name` - The name of the function to unpause.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an authorized admin.
    pub fn unpause_function(env: Env, admin: Address, function_name: String) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if let Some(mut state) = env
            .store()
            .get::<PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
        {
            let mut new_paused = Vec::new(&env);
            for fn_name in state.paused_functions.iter() {
                if fn_name != function_name {
                    new_paused.push_back(fn_name);
                }
            }
            state.paused_functions = new_paused;
            env.store()
                .set(&DataKey::Config(ConfigKey::PauseStateKey), &state);
        }
        let now = env.ledger().timestamp();
        let history_count: u64 = env
            .store()
            .get(&DataKey::State(StateDataKey::PauseHistoryCount))
            .unwrap_or(0);
        let entry = PauseHistory {
            index: history_count,
            function_name: function_name.clone(),
            paused: false,
            changed_by: admin.clone(),
            changed_at: now,
            reason: String::from_str(&env, ""),
        };
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryEntry(history_count)),
            &entry,
        );
        env.store().set(
            &DataKey::State(StateDataKey::PauseHistoryCount),
            &(history_count + 1),
        );
        (FunctionUnpausedEvent {
            function_name,
            unpaused_by: admin,
        })
        .publish(&env);
        Ok(())
    }

    /// Pause a merchant account, blocking all new subscriptions and recurring payments.
    pub fn pause_merchant(env: Env, admin: Address, merchant: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::MerchantPaused(merchant.clone())),
            &true,
        );
        Ok(())
    }

    /// Unpause a merchant account, allowing new subscriptions and recurring payments.
    pub fn unpause_merchant(env: Env, admin: Address, merchant: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .remove(&DataKey::Merchant(MerchantDataKey::MerchantPaused(
                merchant,
            )));
        Ok(())
    }

    /// Registers the caller as an onboarded merchant (#669).
    ///
    /// # Arguments
    /// * `merchant` - The merchant address being registered (must authorize)
    /// * `name` - Display name, 1 to `MAX_MERCHANT_NAME_LEN` bytes
    /// * `metadata_hash` - Hash of the off-chain profile document
    ///
    /// # Returns
    /// `Ok(())` on success, or `InvalidMerchantName` if the name is empty or too
    /// long, or `MerchantAlreadyRegistered` if a profile already exists (including
    /// a deactivated one, which only an admin can reactivate).
    pub fn register_merchant(
        env: Env,
        merchant: Address,
        name: String,
        metadata_hash: BytesN<32>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "register_merchant")?;
        merchant.require_auth();
        Self::validate_merchant_name(&name)?;

        let key = DataKey::Merchant(MerchantDataKey::Profile(merchant.clone()));
        if env.store().has(&key) {
            return Err(Error::Payment(PaymentError::MerchantAlreadyRegistered));
        }

        let now = env.ledger().timestamp();
        let profile = MerchantProfile {
            merchant: merchant.clone(),
            name: name.clone(),
            metadata_hash: metadata_hash.clone(),
            active: true,
            registered_at: now,
            updated_at: now,
        };
        env.store().set(&key, &profile);

        (MerchantRegistered {
            merchant,
            name,
            metadata_hash,
        })
        .publish(&env);
        Ok(())
    }

    /// Updates a registered merchant's name and metadata hash (#669).
    ///
    /// Deactivated merchants may still update their profile; this does not
    /// change their `active` status.
    ///
    /// # Arguments
    /// * `merchant` - The registered merchant (must authorize)
    /// * `name` - New display name, 1 to `MAX_MERCHANT_NAME_LEN` bytes
    /// * `metadata_hash` - New hash of the off-chain profile document
    ///
    /// # Returns
    /// `Ok(())` on success, or `InvalidMerchantName` / `MerchantNotRegistered`.
    pub fn update_merchant_profile(
        env: Env,
        merchant: Address,
        name: String,
        metadata_hash: BytesN<32>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "update_merchant_profile")?;
        merchant.require_auth();
        Self::validate_merchant_name(&name)?;

        let key = DataKey::Merchant(MerchantDataKey::Profile(merchant.clone()));
        let mut profile: MerchantProfile = env
            .store()
            .get(&key)
            .ok_or(Error::Payment(PaymentError::MerchantNotRegistered))?;
        profile.name = name.clone();
        profile.metadata_hash = metadata_hash.clone();
        profile.updated_at = env.ledger().timestamp();
        env.store().set(&key, &profile);

        (MerchantProfileUpdated {
            merchant,
            name,
            metadata_hash,
        })
        .publish(&env);
        Ok(())
    }

    /// Deactivates a registered merchant (#669).
    ///
    /// While `require_registered_merchants` is on, a deactivated merchant cannot
    /// receive new payments, subscriptions, payment requests or channels.
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize)
    /// * `merchant` - The merchant to deactivate
    ///
    /// # Returns
    /// `Ok(())` on success, or `Unauthorized`, `MerchantNotRegistered`, or
    /// `MerchantInactive` if the merchant is already deactivated.
    pub fn deactivate_merchant(env: Env, admin: Address, merchant: Address) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        Self::set_merchant_active(&env, &merchant, false)?;
        (MerchantDeactivated { merchant, admin }).publish(&env);
        Ok(())
    }

    /// Reactivates a previously deactivated merchant (#669).
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize)
    /// * `merchant` - The merchant to reactivate
    ///
    /// # Returns
    /// `Ok(())` on success, or `Unauthorized`, `MerchantNotRegistered`, or
    /// `InvalidStatus` if the merchant is already active.
    pub fn reactivate_merchant(env: Env, admin: Address, merchant: Address) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        Self::set_merchant_active(&env, &merchant, true)?;
        (MerchantReactivated { merchant, admin }).publish(&env);
        Ok(())
    }

    /// Returns the registry profile of `merchant`, or `None` if unregistered (#669).
    pub fn get_merchant(env: Env, merchant: Address) -> Option<MerchantProfile> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::Profile(merchant)))
    }

    /// Assigns a fee category to a registered merchant (#962).
    ///
    /// A merchant in a category with a rate set by `set_category_fee_bps` pays
    /// that rate instead of the platform base rate. Setting the category a
    /// merchant already has does nothing.
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize)
    /// * `merchant` - The registered merchant to categorise
    /// * `category` - The category identifier
    ///
    /// # Returns
    /// `Ok(())` on success, or `Unauthorized` / `MerchantNotRegistered`.
    pub fn set_merchant_category(
        env: Env,
        admin: Address,
        merchant: Address,
        category: u32,
    ) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        let profile_key = DataKey::Merchant(MerchantDataKey::Profile(merchant.clone()));
        if !env.store().has(&profile_key) {
            return Err(Error::Payment(PaymentError::MerchantNotRegistered));
        }

        let category_key = DataKey::Merchant(MerchantDataKey::Category(merchant.clone()));
        let previous: Option<u32> = env.store().get(&category_key);
        if previous == Some(category) {
            return Ok(());
        }
        if let Some(old) = previous {
            Self::remove_from_category_index(&env, &merchant, old);
        }
        Self::add_to_category_index(&env, &merchant, category);
        env.store().set(&category_key, &category);

        (MerchantCategorySet { merchant, category }).publish(&env);
        Ok(())
    }

    /// Returns the fee category of `merchant`, or `None` if it has none (#962).
    pub fn get_merchant_category(env: Env, merchant: Address) -> Option<u32> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::Category(merchant)))
    }

    /// Returns a page of the merchants assigned to `category` (#962).
    ///
    /// Order within a category is not guaranteed: a merchant moved out of a
    /// category is replaced by the category's last merchant.
    ///
    /// # Arguments
    /// * `category` - The category identifier
    /// * `offset` - The number of merchants to skip (for pagination)
    /// * `limit` - Maximum number of merchants to return
    ///
    /// # Returns
    /// A `Vec<Address>` containing the requested page; empty past the end.
    pub fn get_merchants_by_category(
        env: Env,
        category: u32,
        offset: u64,
        limit: u64,
    ) -> Vec<Address> {
        let total: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::CategoryCount(category)))
            .unwrap_or(0);
        let end = offset.saturating_add(limit).min(total);

        let mut merchants = Vec::new(&env);
        for i in offset..end {
            let key = DataKey::Merchant(MerchantDataKey::CategoryMerchant(category, i));
            if let Some(merchant) = env.store().get::<Address>(&key) {
                merchants.push_back(merchant);
            }
        }
        merchants
    }

    /// Sets the platform fee rate, in basis points, for a merchant category (#962).
    ///
    /// Applies to merchants assigned to `category` via `set_merchant_category`
    /// in place of the base rate from `set_fee_config`. Tier discounts and fee
    /// waivers still apply on top. `0` is a valid rate (no platform fee).
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize)
    /// * `category` - The category identifier
    /// * `fee_bps` - The fee rate in basis points, at most 10000
    ///
    /// # Returns
    /// `Ok(())` on success, or `Unauthorized` / `InvalidBps`.
    pub fn set_category_fee_bps(
        env: Env,
        admin: Address,
        category: u32,
        fee_bps: u32,
    ) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        if fee_bps > 10000 {
            return Err(Error::Basic(BasicError::InvalidBps));
        }
        env.store().set(
            &DataKey::Feature(FeatureKey::CategoryFeeBps(category)),
            &fee_bps,
        );
        Ok(())
    }

    /// Returns the fee rate set for a merchant category, or `None` if unset (#962).
    pub fn get_category_fee_bps(env: Env, category: u32) -> Option<u32> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::CategoryFeeBps(category)))
    }

    /// Turns enforcement of the merchant registry on or off (#669).
    ///
    /// When on, payments, payment requests, scheduled payments, subscriptions,
    /// payment channels and split payments to unregistered or deactivated
    /// merchants are rejected. Defaults to off, which leaves behaviour unchanged.
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize)
    /// * `required` - Whether a registered, active merchant is required
    ///
    /// # Returns
    /// `Ok(())` on success, or `Unauthorized` if `admin` is not an admin.
    pub fn set_require_registered_merchants(
        env: Env,
        admin: Address,
        required: bool,
    ) -> Result<(), Error> {
        Self::require_registry_admin(&env, &admin)?;
        env.store().set(
            &DataKey::Config(ConfigKey::RequireRegisteredMerchants),
            &required,
        );
        (RequireRegisteredMerchantsSet { required, admin }).publish(&env);
        Ok(())
    }

    /// Returns whether payments require a registered, active merchant (#669).
    pub fn get_require_registered_merchants(env: Env) -> bool {
        env.store()
            .get(&DataKey::Config(ConfigKey::RequireRegisteredMerchants))
            .unwrap_or(false)
    }

    /// Returns the current global pause state of the contract.
    ///
    /// # Returns
    /// A `PauseState` struct indicating whether the contract is globally paused,
    /// which individual functions are paused, and who/when it was paused.
    pub fn get_pause_state(env: Env) -> PauseState {
        env.store()
            .get(&DataKey::Config(ConfigKey::PauseStateKey))
            .unwrap_or(PauseState {
                globally_paused: false,
                paused_functions: Vec::new(&env),
                paused_at: 0,
                paused_by: env.current_contract_address(),
                pause_reason: String::from_str(&env, ""),
            })
    }

    /// Checks whether a specific function is currently paused.
    ///
    /// Returns `true` if the contract is globally paused or if the given
    /// function name is in the paused functions list.
    ///
    /// # Arguments
    /// * `function_name` - The name of the function to check.
    ///
    /// # Returns
    /// `true` if the function is paused, `false` otherwise.
    pub fn is_function_paused(env: Env, function_name: String) -> bool {
        if let Some(state) = env
            .store()
            .get::<PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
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

    /// Sets an automatic escrow rule for a merchant.
    ///
    /// When enabled, qualifying payments to this merchant will trigger
    /// automatic escrow creation via the configured escrow contract.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `merchant` - The merchant this rule applies to.
    /// * `escrow_bps` - Percentage of payment to escrow, in basis points.
    /// * `min_amount` - Minimum payment amount to trigger escrow.
    /// * `token` - Token address that the rule applies to.
    /// * `escrow_contract` - Address of the escrow contract to use.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the contract is paused or the caller is not an admin.
    pub fn set_auto_escrow_rule(
        env: Env,
        admin: Address,
        merchant: Address,
        escrow_bps: u32,
        min_amount: i128,
        token: Address,
        escrow_contract: Address,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_auto_escrow_rule")?;
        admin.require_auth();

        // Verify caller is admin
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let rule = AutoEscrowRule {
            merchant: merchant.clone(),
            escrow_bps,
            min_amount,
            token,
            active: true,
            escrow_contract,
        };

        env.store().set(
            &DataKey::State(StateDataKey::AutoEscrowRule(merchant)),
            &rule,
        );

        Ok(())
    }

    /// Retrieves the auto-escrow rule for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address.
    ///
    /// # Returns
    /// `Some(AutoEscrowRule)` if a rule exists, `None` otherwise.
    pub fn get_auto_escrow_rule(env: Env, merchant: Address) -> Option<AutoEscrowRule> {
        env.store()
            .get(&DataKey::State(StateDataKey::AutoEscrowRule(merchant)))
    }

    /// Removes the auto-escrow rule for a merchant.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `merchant` - The merchant whose escrow rule should be removed.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the contract is paused, caller is not an admin,
    /// or no escrow rule exists for the merchant.
    pub fn remove_auto_escrow_rule(
        env: Env,
        admin: Address,
        merchant: Address,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "remove_auto_escrow_rule")?;
        admin.require_auth();

        // Verify caller is admin
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if rule exists
        if !env
            .store()
            .has(&DataKey::State(StateDataKey::AutoEscrowRule(
                merchant.clone(),
            )))
        {
            return Err(Error::Feature(FeatureError::AutoEscrowRuleNotFound));
        }

        env.store()
            .remove(&DataKey::State(StateDataKey::AutoEscrowRule(merchant)));

        Ok(())
    }

    /// Triggers automatic escrow for a completed payment if an active rule exists.
    ///
    /// Calculates the escrow amount based on the merchant's escrow rule (basis points),
    /// creates an escrow via the escrow contract, and emits an event.
    /// This function can be called by anyone after a payment is completed.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment to create escrow for.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the payment is not found, escrow was already triggered,
    /// the rule is not found/inactive, or token/amount requirements are not met.
    /// Returns the amount that an active, matching, not-yet-triggered auto-escrow
    /// rule would carve out of `payment` for escrow, or 0 if no rule applies.
    fn get_auto_escrow_carveout(env: &Env, payment: &Payment) -> i128 {
        if env
            .store()
            .has(&DataKey::State(StateDataKey::AutoEscrowTriggered(
                payment.id,
            )))
        {
            return 0;
        }

        let rule =
            match env
                .store()
                .get::<AutoEscrowRule>(&DataKey::State(StateDataKey::AutoEscrowRule(
                    payment.merchant.clone(),
                ))) {
                Some(rule) => rule,
                None => return 0,
            };

        if !rule.active || payment.amount < rule.min_amount || payment.token != rule.token {
            return 0;
        }

        (payment.amount * (rule.escrow_bps as i128)) / 10000i128
    }

    pub fn trigger_auto_escrow(env: &Env, payment_id: u64) -> Result<(), Error> {
        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let payment = PaymentContract::get_payment(env, payment_id);

        // Check if auto-escrow already triggered for this payment
        if env
            .store()
            .has(&DataKey::State(StateDataKey::AutoEscrowTriggered(
                payment_id,
            )))
        {
            return Err(Error::Feature(FeatureError::AutoEscrowAlreadyTriggered));
        }

        // Get auto-escrow rule for merchant
        let rule = env
            .store()
            .get::<AutoEscrowRule>(&DataKey::State(StateDataKey::AutoEscrowRule(
                payment.merchant.clone(),
            )))
            .ok_or(Error::Feature(FeatureError::AutoEscrowRuleNotFound))?;

        // Rule must be active
        if !rule.active {
            return Err(Error::Feature(FeatureError::AutoEscrowRuleNotFound));
        }

        // Check if payment amount meets minimum
        if payment.amount < rule.min_amount {
            // Silently skip if below minimum (no error)
            return Ok(());
        }

        // Check token matches the rule
        if payment.token != rule.token {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        // Calculate escrow amount based on bps (basis points)
        // escrow_bps is in basis points, so divide by 10000
        let escrow_amount = PaymentContract::get_auto_escrow_carveout(env, &payment);
        if escrow_amount == 0 {
            return Ok(());
        }

        // Create escrow using the escrow contract
        let escrow_client = EscrowContractClient::new(env, &rule.escrow_contract);
        let release_timestamp = env.ledger().timestamp() + 86400 * 30; // 30 days
        let expiry_timestamp = release_timestamp + 86400 * 7;
        let escrow_id = escrow_client.create_escrow(
            &payment.customer,
            &payment.merchant,
            &escrow_amount,
            &payment.token,
            &release_timestamp,
            &0u64, // min_hold_period
            &expiry_timestamp,
            &true,
        );

        // Mark escrow as triggered for this payment
        env.store().set(
            &DataKey::State(StateDataKey::AutoEscrowTriggered(payment_id)),
            &escrow_id,
        );

        // Emit event
        (AutoEscrowTriggered {
            payment_id,
            merchant: payment.merchant,
            escrow_id,
            amount: payment.amount,
            escrow_amount,
        })
        .publish(env);

        Ok(())
    }

    fn require_merchant_not_paused(env: &Env, merchant: &Address) -> Result<(), Error> {
        let merchant_paused: bool = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::MerchantPaused(
                merchant.clone(),
            )))
            .unwrap_or(false);
        if merchant_paused {
            return Err(Error::Subscription(SubscriptionError::MerchantPaused));
        }
        Ok(())
    }

    /// Rejects `merchant` when `require_registered_merchants` is on and the
    /// merchant is unregistered or deactivated (#669). No-op when the flag is off.
    fn require_registered_merchant(env: &Env, merchant: &Address) -> Result<(), Error> {
        let required: bool = env
            .store()
            .get(&DataKey::Config(ConfigKey::RequireRegisteredMerchants))
            .unwrap_or(false);
        if !required {
            return Ok(());
        }
        let profile: MerchantProfile = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::Profile(
                merchant.clone(),
            )))
            .ok_or(Error::Payment(PaymentError::MerchantNotRegistered))?;
        if !profile.active {
            return Err(Error::Payment(PaymentError::MerchantInactive));
        }
        Ok(())
    }

    /// Returns the ids of `merchant`'s requests to `customer` that are still open:
    /// unpaid, uncancelled and unexpired (#903). Expired entries drop out here,
    /// which is how expiry frees a slot.
    fn live_open_requests(env: &Env, merchant: &Address, customer: &Address) -> Vec<u64> {
        let tracked: Vec<u64> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::OpenRequests(
                merchant.clone(),
                customer.clone(),
            )))
            .unwrap_or(Vec::new(env));
        let now = env.ledger().timestamp();
        let mut live = Vec::new(env);
        for id in tracked.iter() {
            let request: Option<PaymentRequest> =
                env.store().get(&DataKey::Payment(PaymentKey::Request(id)));
            if let Some(r) = request {
                let expired = r.expires_at != 0 && now >= r.expires_at;
                if r.status == PaymentRequestStatus::Open && !expired {
                    live.push_back(id);
                }
            }
        }
        live
    }

    /// Validates and stores `requests` as open payment requests of `merchant` (#662,
    /// #903, #970). Nothing is written until every entry and the per-customer open
    /// request cap have been checked, so a failing batch leaves no trace.
    fn store_payment_requests(
        env: &Env,
        merchant: Address,
        requests: Vec<PaymentRequestInput>,
    ) -> Result<Vec<u64>, Error> {
        Self::require_merchant_not_paused(env, &merchant)?;
        Self::require_registered_merchant(env, &merchant)?;
        merchant.require_auth();

        let now = env.ledger().timestamp();
        let max_open = Self::get_max_open_requests(env.clone());
        // Open requests per customer, counting entries earlier in this batch.
        let mut projected_open: Map<Address, u32> = Map::new(env);
        for input in requests.iter() {
            if input.amount <= 0 {
                return Err(Error::Basic(BasicError::InvalidAmount));
            }
            if !PaymentContract::is_token_allowed(env, &input.token) {
                return Err(Error::Payment(PaymentError::TokenNotAllowed));
            }
            if !PaymentContract::is_valid_currency(&input.currency) {
                return Err(Error::Basic(BasicError::InvalidCurrency));
            }
            if input.metadata.len() > MAX_METADATA_SIZE {
                return Err(Error::Basic(BasicError::MetadataTooLarge));
            }
            if input.expires_at != 0 && input.expires_at <= now {
                return Err(Error::Payment(PaymentError::RequestExpired));
            }

            // Issue #903: cap open requests per (merchant, customer).
            if let Some(c) = &input.customer {
                let open = match projected_open.get(c.clone()) {
                    Some(count) => count,
                    None => Self::live_open_requests(env, &merchant, c).len(),
                };
                if max_open > 0 && open >= max_open {
                    return Err(Error::FeatureExt(FeatureExtError::OpenRequestLimitReached));
                }
                projected_open.set(c.clone(), open + 1);
            }
        }

        let mut request_counter: u64 = env
            .store()
            .get::<u64>(&DataKey::Payment(PaymentKey::RequestCounter))
            .unwrap_or(0);
        let mut request_ids = Vec::new(env);
        for input in requests.iter() {
            request_counter += 1;
            let request_id = request_counter;
            let request = PaymentRequest {
                id: request_id,
                merchant: merchant.clone(),
                customer: input.customer.clone(),
                amount: input.amount,
                token: input.token.clone(),
                currency: input.currency.clone(),
                expires_at: input.expires_at,
                metadata: input.metadata.clone(),
                status: PaymentRequestStatus::Open,
                created_at: now,
                payment_id: None,
            };
            env.store()
                .set(&DataKey::Payment(PaymentKey::Request(request_id)), &request);
            env.store()
                .set(&DataKey::Payment(PaymentKey::RequestCounter), &request_id);
            if let Some(c) = &input.customer {
                let mut open_requests = Self::live_open_requests(env, &merchant, c);
                open_requests.push_back(request_id);
                env.store().set(
                    &DataKey::Payment(PaymentKey::OpenRequests(merchant.clone(), c.clone())),
                    &open_requests,
                );
            }

            (PaymentRequestCreated {
                request_id,
                merchant: merchant.clone(),
                customer: input.customer.clone(),
                amount: input.amount,
                token: input.token.clone(),
                expires_at: input.expires_at,
            })
            .publish(env);

            request_ids.push_back(request_id);
        }

        Ok(request_ids)
    }

    /// Removes a paid or cancelled request from its (merchant, customer) open
    /// request list, freeing its slot (#903).
    fn release_open_request(env: &Env, request: &PaymentRequest) {
        if let Some(customer) = &request.customer {
            let key = DataKey::Payment(PaymentKey::OpenRequests(
                request.merchant.clone(),
                customer.clone(),
            ));
            let tracked: Option<Vec<u64>> = env.store().get(&key);
            if let Some(mut ids) = tracked {
                if let Some(pos) = ids.first_index_of(request.id) {
                    ids.remove(pos);
                    env.store().set(&key, &ids);
                }
            }
        }
    }

    /// Appends `merchant` to the index of `category` (#962).
    fn add_to_category_index(env: &Env, merchant: &Address, category: u32) {
        let count_key = DataKey::Merchant(MerchantDataKey::CategoryCount(category));
        let position: u64 = env.store().get(&count_key).unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::CategoryMerchant(category, position)),
            merchant,
        );
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::CategoryPosition(merchant.clone())),
            &position,
        );
        env.store().set(&count_key, &(position + 1));
    }

    /// Removes `merchant` from the index of `category` (#962). The category's
    /// last merchant takes its slot so the indices stay contiguous.
    fn remove_from_category_index(env: &Env, merchant: &Address, category: u32) {
        let position_key = DataKey::Merchant(MerchantDataKey::CategoryPosition(merchant.clone()));
        let Some(position) = env.store().get::<u64>(&position_key) else {
            return;
        };
        let count_key = DataKey::Merchant(MerchantDataKey::CategoryCount(category));
        let last_index = env
            .store()
            .get::<u64>(&count_key)
            .unwrap_or(0)
            .saturating_sub(1);

        if position != last_index {
            let last_key =
                DataKey::Merchant(MerchantDataKey::CategoryMerchant(category, last_index));
            if let Some(last) = env.store().get::<Address>(&last_key) {
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::CategoryMerchant(category, position)),
                    &last,
                );
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::CategoryPosition(last)),
                    &position,
                );
            }
        }
        let last_slot = DataKey::Merchant(MerchantDataKey::CategoryMerchant(category, last_index));
        env.store().remove(&last_slot);
        env.store().remove(&position_key);
        env.store().set(&count_key, &last_index);
    }

    fn require_registry_admin(env: &Env, admin: &Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        Ok(())
    }

    fn set_merchant_active(env: &Env, merchant: &Address, active: bool) -> Result<(), Error> {
        let key = DataKey::Merchant(MerchantDataKey::Profile(merchant.clone()));
        let mut profile: MerchantProfile = env
            .store()
            .get(&key)
            .ok_or(Error::Payment(PaymentError::MerchantNotRegistered))?;
        if profile.active == active {
            return Err(if active {
                Error::Payment(PaymentError::InvalidStatus)
            } else {
                Error::Payment(PaymentError::MerchantInactive)
            });
        }
        profile.active = active;
        profile.updated_at = env.ledger().timestamp();
        env.store().set(&key, &profile);
        Ok(())
    }

    fn validate_merchant_name(name: &String) -> Result<(), Error> {
        if name.is_empty() || name.len() > MAX_MERCHANT_NAME_LEN {
            return Err(Error::Payment(PaymentError::InvalidMerchantName));
        }
        Ok(())
    }

    fn require_not_paused(env: &Env, function_name: &str) -> Result<(), Error> {
        if let Some(state) = env
            .store()
            .get::<PauseState>(&DataKey::Config(ConfigKey::PauseStateKey))
        {
            if state.globally_paused {
                return Err(Error::Basic(BasicError::ContractPaused));
            }
            let fn_str = String::from_str(env, function_name);
            for fn_name in state.paused_functions.iter() {
                if fn_name == fn_str {
                    return Err(Error::Basic(BasicError::FunctionPaused));
                }
            }
        }
        Ok(())
    }

    // ── LARGE PAYMENT MULTI-SIG FUNCTIONS ─────────────────────────────────────

    /// Sets the threshold amount above which payments require multi-sig approval.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `threshold` - The payment amount threshold. Setting to 0 disables multi-sig.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin.
    pub fn set_large_payment_threshold(
        env: Env,
        admin: Address,
        threshold: i128,
    ) -> Result<(), Error> {
        admin.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        env.store().set(
            &DataKey::Config(ConfigKey::LargePaymentThreshold),
            &threshold,
        );

        (LargePaymentThresholdUpdated {
            threshold,
            updated_by: admin,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns the current large payment threshold.
    ///
    /// # Returns
    /// The threshold amount as `i128`. A value of 0 means multi-sig is disabled.
    pub fn get_large_payment_threshold(env: Env) -> i128 {
        env.store()
            .get(&DataKey::Config(ConfigKey::LargePaymentThreshold))
            .unwrap_or(0) // Default threshold of 0 disables multi-sig requirement
    }

    /// Proposes a large payment for multi-sig approval.
    ///
    /// The payment amount must exceed the configured large payment threshold.
    /// The merchant who owns the payment becomes the initial approver.
    /// The proposal expires after `proposal_ttl` seconds from the multi-sig config.
    ///
    /// # Arguments
    /// * `merchant` - The merchant who owns the payment.
    /// * `payment_id` - The ID of the payment to propose.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not the payment merchant, the payment
    /// amount does not exceed the threshold, or a proposal already exists.
    pub fn propose_large_payment(
        env: Env,
        merchant: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        merchant.require_auth();

        // Verify payment exists and belongs to merchant
        let payment: Payment = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if payment amount exceeds threshold
        let threshold: i128 = PaymentContract::get_large_payment_threshold(env.clone());
        if threshold == 0 || payment.amount <= threshold {
            return Err(Error::Proposal(ProposalError::RequiresMultiSig));
        }

        // Check if proposal already exists
        if env
            .store()
            .get::<LargePaymentProposal>(&DataKey::State(StateDataKey::LargePaymentProposal(
                payment_id,
            )))
            .is_some()
        {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        let now = env.ledger().timestamp();
        let expires_at = now + config.proposal_ttl;

        let mut approvals = Vec::new(&env);
        approvals.push_back(merchant.clone());

        let proposal = LargePaymentProposal {
            payment_id,
            approvals,
            required: config.required_signatures,
            proposed_at: now,
            expires_at,
            executed: false,
        };

        env.store().set(
            &DataKey::State(StateDataKey::LargePaymentProposal(payment_id)),
            &proposal,
        );

        (LargePaymentProposed {
            payment_id,
            proposer: merchant,
            required_approvals: config.required_signatures,
            expires_at,
        })
        .publish(&env);

        Ok(())
    }

    /// Approves a large payment proposal as a multi-sig admin.
    ///
    /// Each admin can only approve once. The proposal expires after the configured TTL.
    /// Once the required number of approvals is reached, the payment can be executed.
    ///
    /// # Arguments
    /// * `approver` - Admin address (must be a multi-sig admin).
    /// * `payment_id` - The ID of the payment proposal to approve.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the approver is not an admin, the proposal is not found,
    /// already executed, expired, or the approver has already approved.
    pub fn approve_large_payment(
        env: Env,
        approver: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        approver.require_auth();

        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        if !config.admins.contains(&approver) {
            return Err(Error::Basic(BasicError::NotAnAdmin));
        }

        let mut proposal: LargePaymentProposal = env
            .store()
            .get(&DataKey::State(StateDataKey::LargePaymentProposal(
                payment_id,
            )))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        if proposal.executed {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        if env.ledger().timestamp() > proposal.expires_at {
            return Err(Error::Proposal(ProposalError::ProposalExpired));
        }

        if proposal.approvals.contains(&approver) {
            return Err(Error::Basic(BasicError::AlreadyApproved));
        }

        proposal.approvals.push_back(approver.clone());

        env.store().set(
            &DataKey::State(StateDataKey::LargePaymentProposal(payment_id)),
            &proposal,
        );

        (LargePaymentApproved {
            payment_id,
            approver,
            approval_count: proposal.approvals.len(),
        })
        .publish(&env);

        Ok(())
    }

    /// Executes an approved large payment proposal.
    ///
    /// Transfers funds from customer to merchant and marks both the payment
    /// and proposal as completed. Requires the proposal to have enough approvals
    /// and not be expired.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the large payment to execute.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the proposal is not found, expired, has insufficient
    /// approvals, or the payment is not in pending status.
    pub fn execute_large_payment(env: Env, payment_id: u64) -> Result<(), Error> {
        // Ensure multi-sig has been initialised.
        env.store()
            .get::<MultiSigConfig>(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;

        let mut proposal: LargePaymentProposal = env
            .store()
            .get(&DataKey::State(StateDataKey::LargePaymentProposal(
                payment_id,
            )))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        if proposal.executed {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        if env.ledger().timestamp() > proposal.expires_at {
            return Err(Error::Proposal(ProposalError::ProposalExpired));
        }

        if proposal.approvals.len() < proposal.required {
            return Err(Error::Proposal(ProposalError::InsufficientApprovals));
        }

        let payment: Payment = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Run the same completion path as a normal payment: platform fee
        // deduction (incl. risk surcharge), finality-delay hold, payment
        // forwarding, loyalty/rebate accrual, auto-escrow and analytics.
        // Permissionless execution: the contract itself is the recorded actor.
        PaymentContract::do_complete_payment(&env, payment_id, env.current_contract_address())?;

        proposal.executed = true;
        env.store().set(
            &DataKey::State(StateDataKey::LargePaymentProposal(payment_id)),
            &proposal,
        );

        (LargePaymentExecuted { payment_id }).publish(&env);

        Ok(())
    }

    /// Returns the large payment proposal for a given payment ID.
    ///
    /// # Arguments
    /// * `payment_id` - The ID of the payment.
    ///
    /// # Returns
    /// The `LargePaymentProposal` record.
    ///
    /// # Panics
    /// Panics if no proposal exists for the given payment ID.
    pub fn get_large_payment_proposal(env: Env, payment_id: u64) -> LargePaymentProposal {
        env.store()
            .get(&DataKey::State(StateDataKey::LargePaymentProposal(
                payment_id,
            )))
            .expect("Large payment proposal not found")
    }

    /// Set payment metadata with encrypted content reference
    /// Only payment customer, merchant, or admin can set metadata
    /// Content hash is immutable after first set
    pub fn set_payment_metadata(
        env: Env,
        caller: Address,
        payment_id: u64,
        content_ref: String,
        content_hash: BytesN<32>,
        encrypted: bool,
    ) -> Result<(), Error> {
        caller.require_auth();

        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let payment = PaymentContract::get_payment(&env, payment_id);

        // Verify caller is customer, merchant, or admin
        let admin: Address = env.store().get(&DataKey::Config(ConfigKey::Admin)).unwrap();
        if caller != payment.customer && caller != payment.merchant && caller != admin {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if metadata already exists
        let existing_metadata: Option<PaymentMetadata> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Metadata(payment_id)));

        if let Some(existing) = existing_metadata {
            // Metadata already set - emit update event with new version
            let new_version = existing.version + 1;
            let updated_metadata = PaymentMetadata {
                payment_id,
                content_ref: content_ref.clone(),
                content_hash: existing.content_hash, // Keep original hash immutable
                encrypted,
                updated_at: env.ledger().timestamp(),
                version: new_version,
            };

            env.store().set(
                &DataKey::Payment(PaymentKey::Metadata(payment_id)),
                &updated_metadata,
            );

            PaymentMetadataUpdated {
                payment_id,
                content_ref,
                updated_by: caller,
                version: new_version,
            }
            .publish(&env);
        } else {
            // First time setting metadata
            let metadata = PaymentMetadata {
                payment_id,
                content_ref: content_ref.clone(),
                content_hash,
                encrypted,
                updated_at: env.ledger().timestamp(),
                version: 1,
            };

            env.store().set(
                &DataKey::Payment(PaymentKey::Metadata(payment_id)),
                &metadata,
            );

            PaymentMetadataSet {
                payment_id,
                content_ref,
                encrypted,
                set_by: caller,
            }
            .publish(&env);
        }

        Ok(())
    }

    /// Get payment metadata
    pub fn get_payment_metadata(env: Env, payment_id: u64) -> Option<PaymentMetadata> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::Metadata(payment_id)))
    }

    /// Verify metadata integrity by comparing provided hash against stored hash
    /// Returns true if hashes match, false otherwise
    pub fn verify_metadata_integrity(
        env: Env,
        payment_id: u64,
        plaintext_hash: BytesN<32>,
    ) -> bool {
        let metadata: Option<PaymentMetadata> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Metadata(payment_id)));

        match metadata {
            Some(meta) => meta.content_hash == plaintext_hash,
            None => false,
        }
    }

    /// Set structured payment memo with hash-verified reference field
    /// Memo hash is immutable after first set to ensure integrity
    pub fn set_payment_memo(
        env: Env,
        caller: Address,
        payment_id: u64,
        memo_ref: String,
        memo_hash: BytesN<32>,
    ) -> Result<(), Error> {
        caller.require_auth();

        // Check if payment exists
        if !env
            .store()
            .has(&DataKey::Payment(PaymentKey::Data(payment_id)))
        {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        let payment = PaymentContract::get_payment(&env, payment_id);

        // Verify caller is customer, merchant, or admin
        let admin: Address = env.store().get(&DataKey::Config(ConfigKey::Admin)).unwrap();
        if caller != payment.customer && caller != payment.merchant && caller != admin {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if memo already exists
        let existing_memo: Option<PaymentMemo> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Memo(payment_id)));

        let current_time = env.ledger().timestamp();

        if let Some(existing) = existing_memo {
            // Archive current version into sliding-window history (capped at MAX_MEMO_VERSIONS)
            let mut history: Vec<PaymentMemo> = env
                .store()
                .get(&DataKey::Payment(PaymentKey::MemoVersion(payment_id)))
                .unwrap_or_else(|| Vec::new(&env));
            if history.len() >= MAX_MEMO_VERSIONS {
                // Drop oldest entry by rebuilding without index 0
                let mut trimmed = Vec::new(&env);
                for i in 1..history.len() {
                    trimmed.push_back(history.get(i).unwrap());
                }
                history = trimmed;
            }
            history.push_back(existing.clone());
            env.store().set(
                &DataKey::Payment(PaymentKey::MemoVersion(payment_id)),
                &history,
            );

            // Memo already set - emit update event with new version
            let new_version = existing.version + 1;

            // Create reference hash linking memo to payment for integrity verification
            let mut ref_bytes = Bytes::new(&env);
            ref_bytes.extend_from_array(&payment_id.to_be_bytes());
            ref_bytes.push_back(b':');
            ref_bytes.append(&existing.memo_hash.clone().into());
            let reference_hash = env.crypto().sha256(&ref_bytes);

            let updated_memo = PaymentMemo {
                payment_id,
                memo_ref: memo_ref.clone(),
                memo_hash: existing.memo_hash, // Keep original hash immutable
                reference_hash: reference_hash.into(),
                created_at: existing.created_at,
                updated_at: current_time,
                version: new_version,
                created_by: existing.created_by,
            };

            env.store().set(
                &DataKey::Payment(PaymentKey::Memo(payment_id)),
                &updated_memo,
            );

            PaymentMemoUpdated {
                payment_id,
                memo_ref,
                updated_by: caller,
                version: new_version,
            }
            .publish(&env);
        } else {
            // First time setting memo
            // Create reference hash linking memo to payment for integrity verification
            let mut ref_bytes = Bytes::new(&env);
            ref_bytes.extend_from_array(&payment_id.to_be_bytes());
            ref_bytes.push_back(b':');
            ref_bytes.append(&memo_hash.clone().into());
            let reference_hash = env.crypto().sha256(&ref_bytes);

            let memo = PaymentMemo {
                payment_id,
                memo_ref: memo_ref.clone(),
                memo_hash,
                reference_hash: reference_hash.into(),
                created_at: current_time,
                updated_at: current_time,
                version: 1,
                created_by: caller.clone(),
            };

            env.store()
                .set(&DataKey::Payment(PaymentKey::Memo(payment_id)), &memo);

            PaymentMemoSet {
                payment_id,
                memo_ref,
                set_by: caller,
            }
            .publish(&env);
        }

        Ok(())
    }

    /// Get payment memo
    pub fn get_payment_memo(env: Env, payment_id: u64) -> Option<PaymentMemo> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::Memo(payment_id)))
    }

    /// Verify memo integrity by comparing provided hash against stored memo hash
    /// Returns true if hashes match, false otherwise
    pub fn verify_memo_integrity(env: Env, payment_id: u64, plaintext_hash: BytesN<32>) -> bool {
        let memo: Option<PaymentMemo> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Memo(payment_id)));

        match memo {
            Some(m) => m.memo_hash == plaintext_hash,
            None => false,
        }
    }

    /// Verify memo reference integrity using the reference hash
    /// Returns true if the reference hash matches the stored reference hash
    pub fn verify_memo_reference(
        env: Env,
        payment_id: u64,
        expected_reference_hash: BytesN<32>,
    ) -> bool {
        let memo: Option<PaymentMemo> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Memo(payment_id)));

        match memo {
            Some(m) => m.reference_hash == expected_reference_hash,
            None => false,
        }
    }

    /// Calculates a risk score for a payment based on amount, customer history, and currency.
    ///
    /// Higher scores indicate higher risk. Used by `get_effective_fee_for_payment`
    /// to determine the dynamic fee surcharge.
    ///
    /// # Arguments
    /// * `customer` - The customer address.
    /// * `merchant` - The merchant address.
    /// * `amount` - The payment amount.
    /// * `currency` - The currency of the payment.
    ///
    /// # Returns
    /// Risk score as basis points (0 = no additional risk).
    pub fn calculate_risk_score(
        env: Env,
        customer: Address,
        _merchant: Address,
        amount: i128,
        currency: Currency,
    ) -> u32 {
        let config: RiskFeeConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::RiskFeeConfig))
            .unwrap_or(RiskFeeConfig {
                base_fee_bps: 100,                 // 1%
                large_amount_threshold: 1000000,   // 10,000 USDC/USDT
                large_amount_surcharge_bps: 50,    // 0.5%
                new_customer_surcharge_bps: 100,   // 1%
                high_risk_currency_surcharge: 200, // 2%
            });

        let mut risk_score = 0;

        // Large amount risk
        if amount > config.large_amount_threshold {
            risk_score += config.large_amount_surcharge_bps;
        }

        // New customer risk (simplified - in production would check payment history)
        let customer_payment_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(customer)))
            .unwrap_or(0);
        if customer_payment_count < 3 {
            risk_score += config.new_customer_surcharge_bps;
        }

        // High risk currency
        match currency {
            Currency::BTC | Currency::ETH => {
                risk_score += config.high_risk_currency_surcharge;
            }
            _ => {}
        }

        risk_score
    }

    /// Calculates the total effective fee for a payment including risk-based surcharges.
    ///
    /// Combines the base fee with the risk score from `calculate_risk_score`.
    /// The total fee is capped at 1000 basis points (10%).
    ///
    /// # Arguments
    /// * `customer` - The customer address.
    /// * `merchant` - The merchant address.
    /// * `amount` - The payment amount.
    /// * `currency` - The currency of the payment.
    ///
    /// # Returns
    /// Total effective fee in basis points.
    pub fn get_effective_fee_for_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        currency: Currency,
    ) -> u32 {
        let risk_config: RiskFeeConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::RiskFeeConfig))
            .unwrap_or(RiskFeeConfig {
                base_fee_bps: 100, // 1%
                large_amount_threshold: 1000000,
                large_amount_surcharge_bps: 50,
                new_customer_surcharge_bps: 100,
                high_risk_currency_surcharge: 200,
            });
        let fee_config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        let base_fee_bps = fee_config.map_or(risk_config.base_fee_bps, |cfg| cfg.fee_bps);

        let risk_surcharge = Self::calculate_risk_score(env, customer, merchant, amount, currency);
        let total_fee = base_fee_bps as u64 + risk_surcharge as u64;

        // Fee cap at 1000 bps (10%)
        if total_fee > 1000 {
            1000
        } else {
            total_fee as u32
        }
    }

    /// Updates the risk-based fee configuration for dynamic fee calculation.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be the contract admin).
    /// * `config` - The new `RiskFeeConfig` to apply.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not the admin, `base_fee_bps` exceeds 1000,
    /// or `large_amount_threshold` is not positive.
    pub fn set_risk_fee_config(
        env: Env,
        admin: Address,
        config: RiskFeeConfig,
    ) -> Result<(), Error> {
        admin.require_auth();

        // Verify admin is the contract admin
        let stored_admin = env
            .store()
            .get(&DataKey::Config(ConfigKey::Admin))
            .expect("Admin not set");
        if admin != stored_admin {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Validate configuration
        if config.base_fee_bps > 1000 {
            return Err(Error::Feature(FeatureError::InvalidFeeConfig));
        }
        if config.large_amount_threshold <= 0 {
            return Err(Error::Feature(FeatureError::InvalidFeeConfig));
        }

        env.store()
            .set(&DataKey::Config(ConfigKey::RiskFeeConfig), &config);
        Ok(())
    }

    /// Toggle proration for a subscription. Only the customer can change this.
    pub fn set_subscription_proration(
        env: Env,
        customer: Address,
        subscription_id: u64,
        enabled: bool,
    ) -> Result<(), Error> {
        customer.require_auth();

        if !env
            .store()
            .has(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
        {
            return Err(Error::Subscription(SubscriptionError::NotFound));
        }

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .unwrap();

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        sub.pause_data.proration_enabled = enabled;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        Ok(())
    }

    // ── SEAT-BASED SUBSCRIPTIONS (#753) ─────────────────────────────────────

    /// Get a subscription's seat count and per-seat price.
    ///
    /// Subscriptions that never had their quantity changed (including every
    /// subscription created before seats existed) report `quantity = 1` and
    /// `unit_amount = amount`.
    pub fn get_subscription_seats(env: Env, subscription_id: u64) -> SubscriptionSeats {
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .expect("Subscription not found");
        Self::load_subscription_seats(&env, &sub)
    }

    /// Get the unused proration credit from seat decreases. It is deducted
    /// from the subscription's next recurring charges.
    pub fn get_subscription_seat_credit(env: Env, subscription_id: u64) -> i128 {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::SeatCredit(
                subscription_id,
            )))
            .unwrap_or(0)
    }

    /// Change the number of seats on a subscription mid-cycle.
    ///
    /// The billed amount becomes `unit_amount * new_quantity` from the next
    /// billing date. If proration is enabled for the subscription (see
    /// `set_subscription_proration`), the difference for the rest of the
    /// current cycle is settled now:
    /// `(new_amount - old_amount) * (next_payment_at - now) / interval`.
    /// A positive difference is charged to the customer immediately; a
    /// negative one is stored as a credit and deducted from the next
    /// recurring charges. No proration is applied while proration is disabled
    /// or during a trial. Emits `SubscriptionQuantityChanged`.
    ///
    /// # Arguments
    /// * `customer` - The subscription's customer (must be authorized).
    /// * `subscription_id` - The subscription to change.
    /// * `new_quantity` - The new number of seats; must be at least 1.
    ///
    /// # Errors
    /// Returns `NotFound` if the subscription does not exist.
    /// Returns `Unauthorized` if the caller is not the subscription's customer.
    /// Returns `InvalidQuantity` if `new_quantity` is 0.
    /// Returns `NotActive` if the subscription is not `Active`.
    /// Returns `BillingOverflow` if `unit_amount * new_quantity` overflows.
    /// Returns `MerchantPaused`, `SpendLimitExceeded` or `TransferFailed` if a
    /// prorated charge cannot be collected.
    pub fn update_subscription_quantity(
        env: Env,
        customer: Address,
        subscription_id: u64,
        new_quantity: u32,
    ) -> Result<(), Error> {
        customer.require_auth();

        let mut sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if new_quantity == 0 {
            return Err(Error::Subscription(SubscriptionError::InvalidQuantity));
        }
        if sub.status != SubscriptionStatus::Active {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }
        Self::check_seat_bounds(&env, subscription_id, new_quantity)?;

        let mut seats = Self::load_subscription_seats(&env, &sub);
        let old_quantity = seats.quantity;

        if proration_amount > 0 {
            let merchant_paused: bool = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::MerchantPaused(
                    sub.merchant.clone(),
                )))
                .unwrap_or(false);
            if merchant_paused {
                return Err(Error::Subscription(SubscriptionError::MerchantPaused));
            }

            if PaymentContract::check_and_update_spend_limit(&env, &sub.customer, proration_amount)
                .is_err()
            {
                return Err(Error::Feature(FeatureError::SpendLimitExceeded));
            }

            let token_client = token::Client::new(&env, &sub.token);
            let contract_address = env.current_contract_address();
            let transfer_ok = token_client
                .try_transfer_from(
                    &contract_address,
                    &sub.customer,
                    &sub.merchant,
                    &proration_amount,
                )
                .is_ok();
            if !transfer_ok {
                return Err(Error::Payment(PaymentError::TransferFailed));
            }
        } else if proration_amount < 0 {
            let credit = Self::get_subscription_seat_credit(env.clone(), subscription_id);
            Self::set_subscription_seat_credit(
                &env,
                subscription_id,
                credit.saturating_sub(proration_amount),
            );
        }

        seats.quantity = new_quantity;
        sub.amount = new_amount;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Seats(subscription_id)),
            &seats,
        );
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Data(subscription_id)),
            &sub,
        );
        Self::sync_subscription_mrr(&env, subscription_id, &sub);

        (SubscriptionQuantityChanged {
            subscription_id,
            old_quantity,
            new_quantity,
            unit_amount: seats.unit_amount,
            new_amount,
            proration_amount,
        })
        .publish(&env);

        Ok(())
    }

    /// Schedule a seat-count change for the next successful renewal (#973).
    ///
    /// Nothing is charged or credited now. When the next recurring charge
    /// succeeds, that charge and every later one use `unit_amount * new_quantity`.
    /// Only one change can be pending per subscription: cancel it with
    /// `cancel_scheduled_quantity_change` before scheduling another. An immediate
    /// `update_subscription_quantity` discards a pending change. Emits
    /// `QuantityChangeScheduled`.
    ///
    /// # Arguments
    /// * `customer` - The subscription's customer (must be authorized).
    /// * `subscription_id` - The subscription to change.
    /// * `new_quantity` - The seat count to apply at renewal; must be at least 1.
    ///
    /// # Errors
    /// Returns `NotFound` if the subscription does not exist.
    /// Returns `Unauthorized` if the caller is not the subscription's customer.
    /// Returns `InvalidQuantity` if `new_quantity` is 0.
    /// Returns `NotActive` if the subscription is not `Active`.
    /// Returns `SeatsOutOfBounds` if `new_quantity` is outside the seat bounds.
    /// Returns `QuantityChangeAlreadyScheduled` if a change is already pending.
    /// Returns `BillingOverflow` if `unit_amount * new_quantity` overflows.
    pub fn schedule_quantity_change(
        env: Env,
        customer: Address,
        subscription_id: u64,
        new_quantity: u32,
    ) -> Result<(), Error> {
        customer.require_auth();

        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if new_quantity == 0 {
            return Err(Error::Subscription(SubscriptionError::InvalidQuantity));
        }
        if sub.status != SubscriptionStatus::Active {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }
        Self::check_seat_bounds(&env, subscription_id, new_quantity)?;

        let key = DataKey::Subscription(SubscriptionKey::ScheduledQuantity(subscription_id));
        if env.store().has(&key) {
            return Err(Error::Subscription(
                SubscriptionError::QuantityChangeAlreadyScheduled,
            ));
        }

        let seats = Self::load_subscription_seats(&env, &sub);
        seats
            .unit_amount
            .checked_mul(new_quantity as i128)
            .ok_or(Error::Payment(PaymentError::BillingOverflow))?;

        env.store().set(&key, &new_quantity);

        (QuantityChangeScheduled {
            subscription_id,
            current_quantity: seats.quantity,
            new_quantity,
            effective_at: sub.next_payment_at,
        })
        .publish(&env);

        Ok(())
    }

    /// Cancel the seat change scheduled for the next renewal (#973).
    ///
    /// # Errors
    /// Returns `NotFound` if the subscription does not exist.
    /// Returns `Unauthorized` if the caller is not the subscription's customer.
    /// Returns `NoQuantityChangeScheduled` if no change is pending.
    pub fn cancel_scheduled_quantity_change(
        env: Env,
        customer: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let key = DataKey::Subscription(SubscriptionKey::ScheduledQuantity(subscription_id));
        if !env.store().has(&key) {
            return Err(Error::Subscription(
                SubscriptionError::NoQuantityChangeScheduled,
            ));
        }
        env.store().remove(&key);
        Ok(())
    }

    /// Amount a successful renewal of `sub` would bill (#973): the scheduled
    /// seat count times the unit price if a change is pending, otherwise the
    /// current `amount`.
    fn renewal_amount(env: &Env, sub: &Subscription) -> Result<i128, Error> {
        let key = DataKey::Subscription(SubscriptionKey::ScheduledQuantity(sub.id));
        match env.store().get::<u32>(&key) {
            Some(new_quantity) => Self::load_subscription_seats(env, sub)
                .unit_amount
                .checked_mul(new_quantity as i128)
                .ok_or(Error::Payment(PaymentError::BillingOverflow)),
            None => Ok(sub.amount),
        }
    }

    /// Applies a pending seat change after a renewal has been charged (#973).
    /// Called only once the transfer succeeded, so a failed renewal leaves the
    /// change pending. Emits `QuantityChangeApplied`.
    fn apply_scheduled_quantity(env: &Env, sub: &mut Subscription) {
        let key = DataKey::Subscription(SubscriptionKey::ScheduledQuantity(sub.id));
        let Some(new_quantity) = env.store().get::<u32>(&key) else {
            return;
        };
        env.store().remove(&key);

        let mut seats = Self::load_subscription_seats(env, sub);
        let old_quantity = seats.quantity;
        seats.quantity = new_quantity;
        sub.amount = seats.unit_amount.saturating_mul(new_quantity as i128);
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Seats(sub.id)),
            &seats,
        );

        (QuantityChangeApplied {
            subscription_id: sub.id,
            old_quantity,
            new_quantity,
            new_amount: sub.amount,
        })
        .publish(env);
    }

    /// Enforces the merchant's seat bounds for a subscription, if any (#902).
    fn check_seat_bounds(env: &Env, subscription_id: u64, new_quantity: u32) -> Result<(), Error> {
        if let Some(bounds) = Self::get_subscription_seat_bounds(env.clone(), subscription_id) {
            let below = bounds.min_seats.is_some_and(|min| new_quantity < min);
            let above = bounds.max_seats.is_some_and(|max| new_quantity > max);
            if below || above {
                return Err(Error::Subscription(SubscriptionError::SeatsOutOfBounds));
            }
        }
        Ok(())
    }

    /// Set or update the min/max seat bounds on a seat-based subscription (#902).
    ///
    /// Called by the subscription's merchant, typically right after the
    /// subscription is created, and again whenever the plan changes. Passing
    /// `None` for both bounds clears them. Bounds only constrain later
    /// `update_subscription_quantity` calls; the current quantity is unchanged.
    ///
    /// # Errors
    /// `NotFound` if the subscription does not exist, `Unauthorized` if the
    /// caller is not its merchant, `InvalidSeatBounds` if a bound is 0 or
    /// `min_seats > max_seats`.
    pub fn set_subscription_seat_bounds(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        min_seats: Option<u32>,
        max_seats: Option<u32>,
    ) -> Result<(), Error> {
        merchant.require_auth();
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if min_seats == Some(0) || max_seats == Some(0) {
            return Err(Error::Subscription(SubscriptionError::InvalidSeatBounds));
        }
        if let (Some(min), Some(max)) = (min_seats, max_seats) {
            if min > max {
                return Err(Error::Subscription(SubscriptionError::InvalidSeatBounds));
            }
        }
        let key = DataKey::Subscription(SubscriptionKey::SeatBounds(subscription_id));
        if min_seats.is_none() && max_seats.is_none() {
            env.store().remove(&key);
        } else {
            env.store().set(
                &key,
                &SeatBounds {
                    min_seats,
                    max_seats,
                },
            );
        }
        (SubscriptionSeatBoundsSet {
            subscription_id,
            merchant,
            min_seats,
            max_seats,
        })
        .publish(&env);
        Ok(())
    }

    /// Grant a service credit on a subscription (#975), e.g. after an outage.
    ///
    /// Credits accumulate and are deducted from the subscription's next
    /// renewal charges (after seat credit and any group discount) until used
    /// up. No funds move at grant time. Emits `SubscriptionCreditGranted`.
    ///
    /// # Arguments
    /// * `merchant` - The subscription's merchant (must authorize).
    /// * `subscription_id` - The subscription to credit.
    /// * `amount` - Credit to add; must be positive.
    /// * `reason_code` - Short code recording why the credit was granted.
    ///
    /// # Errors
    /// `NotFound` if the subscription does not exist, `Unauthorized` if the
    /// caller is not its merchant, `NotActive` if it is cancelled or expired,
    /// `InvalidAmount` if `amount <= 0`, `BillingOverflow` if the balance overflows.
    pub fn grant_subscription_credit(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        amount: i128,
        reason_code: Symbol,
    ) -> Result<(), Error> {
        merchant.require_auth();
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if matches!(
            sub.status,
            SubscriptionStatus::Cancelled | SubscriptionStatus::Expired
        ) {
            return Err(Error::Subscription(SubscriptionError::NotActive));
        }
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        let balance = Self::get_subscription_credit(env.clone(), subscription_id)
            .checked_add(amount)
            .ok_or(Error::Payment(PaymentError::BillingOverflow))?;
        let key = DataKey::Subscription(SubscriptionKey::MerchantCredit(subscription_id));
        env.store().set(&key, &balance);
        (SubscriptionCreditGranted {
            subscription_id,
            merchant,
            amount,
            reason_code,
            balance,
        })
        .publish(&env);
        Ok(())
    }

    /// Unused merchant-issued service credit on a subscription (#975), or `0`
    /// if none. It is deducted from the subscription's next renewal charges.
    pub fn get_subscription_credit(env: Env, subscription_id: u64) -> i128 {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::MerchantCredit(
                subscription_id,
            )))
            .unwrap_or(0)
    }

    /// Seat bounds on a subscription, or `None` if unbounded (#902).
    pub fn get_subscription_seat_bounds(env: Env, subscription_id: u64) -> Option<SeatBounds> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::SeatBounds(
                subscription_id,
            )))
    }

    /// Set or replace the graduated seat price tiers on a subscription (#952).
    ///
    /// Each tier is `(up_to, unit_price)`: seats above the previous tier's
    /// `up_to` and up to this tier's `up_to` are priced at `unit_price`. For
    /// example `[(10, 10), (50, 8)]` prices 20 seats at `10 * 10 + 10 * 8 = 180`.
    /// Tiers are applied by `update_subscription_quantity`; the current charge
    /// is unchanged until the next quantity update. Passing an empty list
    /// removes the tiers, returning the subscription to flat per-seat pricing.
    ///
    /// # Errors
    /// `NotFound` if the subscription does not exist, `Unauthorized` if the
    /// caller is not its merchant, `InvalidSeatTiers` if the tiers are not
    /// strictly ascending by `up_to` (starting above 0) or a price is not positive.
    pub fn set_seat_price_tiers(
        env: Env,
        merchant: Address,
        subscription_id: u64,
        tiers: Vec<(u32, i128)>,
    ) -> Result<(), Error> {
        merchant.require_auth();
        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;
        if sub.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let mut prev_up_to: u32 = 0;
        for (up_to, unit_price) in tiers.iter() {
            if up_to <= prev_up_to || unit_price <= 0 {
                return Err(Error::Subscription(SubscriptionError::InvalidSeatTiers));
            }
            prev_up_to = up_to;
        }
        let key = DataKey::Subscription(SubscriptionKey::SeatTiers(subscription_id));
        if tiers.is_empty() {
            env.store().remove(&key);
        } else {
            env.store().set(&key, &tiers);
        }
        (SubscriptionSeatTiersSet {
            subscription_id,
            merchant,
            tiers,
        })
        .publish(&env);
        Ok(())
    }

    /// Graduated seat price tiers on a subscription, or `None` if it uses flat
    /// per-seat pricing (#952).
    pub fn get_seat_price_tiers(env: Env, subscription_id: u64) -> Option<Vec<(u32, i128)>> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::SeatTiers(
                subscription_id,
            )))
    }

    /// Total price for `quantity` seats under graduated `tiers` (#952).
    ///
    /// Errors with `SeatsOutOfBounds` if `quantity` is above the last tier's
    /// `up_to`, since no tier prices those seats.
    fn graduated_seat_amount(tiers: &Vec<(u32, i128)>, quantity: u32) -> Result<i128, Error> {
        let mut total: i128 = 0;
        let mut floor: u32 = 0;
        for (up_to, unit_price) in tiers.iter() {
            let seats_in_tier = quantity.min(up_to).saturating_sub(floor);
            let amount = (seats_in_tier as i128)
                .checked_mul(unit_price)
                .and_then(|a| total.checked_add(a))
                .ok_or(Error::Payment(PaymentError::BillingOverflow))?;
            total = amount;
            floor = up_to;
        }
        if quantity > floor {
            return Err(Error::Subscription(SubscriptionError::SeatsOutOfBounds));
        }
        Ok(total)
    }

    /// Seat record for a subscription, defaulting to one seat at the full
    /// amount for subscriptions that predate seats.
    fn load_subscription_seats(env: &Env, sub: &Subscription) -> SubscriptionSeats {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::Seats(sub.id)))
            .unwrap_or(SubscriptionSeats {
                quantity: 1,
                unit_amount: sub.amount,
            })
    }

    fn set_subscription_seat_credit(env: &Env, subscription_id: u64, credit: i128) {
        let key = DataKey::Subscription(SubscriptionKey::SeatCredit(subscription_id));
        if credit > 0 {
            env.store().set(&key, &credit);
        } else {
            env.store().remove(&key);
        }
    }

    /// Deduct `used` from a subscription's merchant-issued credit after a
    /// successful renewal charge (#975). Emits `SubscriptionCreditApplied`.
    fn consume_subscription_credit(env: &Env, subscription_id: u64, used: i128) {
        if used <= 0 {
            return;
        }
        let remaining = Self::get_subscription_credit(env.clone(), subscription_id) - used;
        let key = DataKey::Subscription(SubscriptionKey::MerchantCredit(subscription_id));
        if remaining > 0 {
            env.store().set(&key, &remaining);
        } else {
            env.store().remove(&key);
        }
        (SubscriptionCreditApplied {
            subscription_id,
            amount: used,
            remaining,
        })
        .publish(env);
    }

    // ── PAYMENT CHANNEL METHODS (#125) ──────────────────────────────────────

    /// Opens a payment channel by depositing tokens from the customer.
    ///
    /// Creates a unidirectional payment channel for micropayments. The customer
    /// deposits tokens upfront and signs off-chain updates. The merchant settles
    /// the channel on-chain with a signed settlement transaction.
    ///
    /// # Arguments
    /// * `customer` - The customer opening the channel (must authorize).
    /// * `merchant` - The merchant who will receive settlement.
    /// * `token` - The token address for the channel.
    /// * `amount` - Amount to deposit into the channel.
    /// * `expires_at` - Ledger timestamp when the channel expires (0 for no expiry).
    /// * `customer_pk` - Customer's Ed25519 public key for signature verification.
    ///
    /// # Returns
    /// The channel ID on success.
    ///
    /// # Errors
    /// Returns an error if the amount is non-positive, the merchant is the zero address,
    /// or the token transfer fails.
    pub fn open_channel(
        env: Env,
        customer: Address,
        merchant: Address,
        token: Address,
        amount: i128,
        expires_at: u64,
        customer_pk: BytesN<32>,
        challenge_window_seconds: u64,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "open_channel")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        Self::require_registered_merchant(&env, &merchant)?;
        customer.require_auth();
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        // Validate counterparty address is not zero address
        if Self::is_zero_address(&env, &merchant) {
            return Err(Error::Feature(FeatureError::InvalidCounterparty));
        }

        let token_client = token::Client::new(&env, &token);
        let contract_address = env.current_contract_address();
        token_client.transfer(&customer, &contract_address, &amount);

        let counter: u64 = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannelCounter))
            .unwrap_or(0);
        let channel_id = counter + 1;

        let channel = PaymentChannel {
            channel_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            token,
            deposited: amount,
            settled: 0,
            settled_nonce: 0,
            open: true,
            expires_at,
            customer_pk,
            challenge_window_seconds,
        };

        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannel(channel_id)),
            &channel,
        );
        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannelCounter),
            &channel_id,
        );

        (ChannelOpened {
            channel_id,
            customer,
            merchant,
            amount,
        })
        .publish(&env);

        Ok(channel_id)
    }

    /// Tops up an existing open payment channel with additional deposit.
    ///
    /// Allows a customer to add funds to a channel that has been drawn down,
    /// avoiding the need to close and reopen a new channel for continued
    /// micropayments.
    ///
    /// # Arguments
    /// * `customer` - The channel's customer (must authorize).
    /// * `channel_id` - The ID of the channel to top up.
    /// * `amount` - Amount to add to the channel's deposit.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the amount is non-positive, the channel is not found,
    /// the caller is not the channel's customer, the channel is closed, or the
    /// channel has expired.
    pub fn top_up_channel(
        env: Env,
        customer: Address,
        channel_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "top_up_channel")?;
        customer.require_auth();
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        let mut channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        if channel.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if !channel.open {
            return Err(Error::Feature(FeatureError::ChannelClosed));
        }

        if channel.expires_at > 0 && env.ledger().timestamp() > channel.expires_at {
            return Err(Error::Feature(FeatureError::ChannelExpired));
        }

        let token_client = token::Client::new(&env, &channel.token);
        let contract_address = env.current_contract_address();
        token_client.transfer(&customer, &contract_address, &amount);

        channel.deposited += amount;

        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannel(channel_id)),
            &channel,
        );

        (ChannelToppedUp {
            channel_id,
            amount,
            new_deposited: channel.deposited,
        })
        .publish(&env);

        Ok(())
    }

    /// Initiates settlement of a payment channel with a signed off-chain state update.
    ///
    /// Issue #678: Starts a challenge window during which either party may submit a
    /// higher-nonce signed state. Call `finalize_settlement` after the window closes
    /// to actually move funds.
    ///
    /// # Arguments
    /// * `channel_id` - The ID of the channel to settle.
    /// * `merchant_amount` - Amount to send to the merchant.
    /// * `nonce` - Strictly increasing nonce to prevent replay attacks.
    /// * `signature` - Ed25519 signature from the customer.
    ///
    /// # Returns
    /// `Ok(())` on success.
    pub fn initiate_settlement(
        env: Env,
        channel_id: u64,
        merchant_amount: i128,
        nonce: u64,
        signature: BytesN<64>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "initiate_settlement")?;

        let channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        Self::require_merchant_not_paused(&env, &channel.merchant)?;

        if !channel.open {
            return Err(Error::Feature(FeatureError::ChannelClosed));
        }

        if channel.expires_at > 0 && env.ledger().timestamp() > channel.expires_at {
            return Err(Error::Feature(FeatureError::ChannelExpired));
        }

        if nonce <= channel.settled_nonce {
            return Err(Error::Feature(FeatureError::InvalidNonce));
        }

        if merchant_amount < 0 || merchant_amount > channel.deposited {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        // Verify signature over (channel_id, merchant_amount, nonce)
        let mut msg = Bytes::new(&env);
        msg.append(&channel_id.to_xdr(&env));
        msg.append(&merchant_amount.to_xdr(&env));
        msg.append(&nonce.to_xdr(&env));
        env.crypto()
            .ed25519_verify(&channel.customer_pk, &msg, &signature);

        let now = env.ledger().timestamp();
        let window_ends_at = now + channel.challenge_window_seconds;

        // Check if there is already a pending settlement with a higher nonce
        if let Some(existing) = env
            .store()
            .get::<PendingChannelSettlement>(&DataKey::Feature(
                FeatureKey::PendingChannelSettlement(channel_id),
            ))
        {
            if nonce <= existing.nonce {
                return Err(Error::Feature(FeatureError::InvalidNonce));
            }
        }

        let pending = PendingChannelSettlement {
            channel_id,
            merchant_amount,
            nonce,
            window_ends_at,
        };

        env.store().set(
            &DataKey::Feature(FeatureKey::PendingChannelSettlement(channel_id)),
            &pending,
        );

        (SettlementInitiated {
            channel_id,
            merchant_amount,
            nonce,
            window_ends_at,
        })
        .publish(&env);

        Ok(())
    }

    /// Challenges a pending settlement with a higher-nonce signed state.
    ///
    /// Issue #678: During the challenge window either party may submit a higher-nonce
    /// signed state to replace the pending one.
    ///
    /// # Arguments
    /// * `channel_id` - The ID of the channel being challenged.
    /// * `merchant_amount` - The new (higher-nonce) amount for the merchant.
    /// * `nonce` - Must be strictly greater than the pending settlement's nonce.
    /// * `signature` - Ed25519 signature from the customer.
    pub fn challenge_settlement(
        env: Env,
        channel_id: u64,
        merchant_amount: i128,
        nonce: u64,
        signature: BytesN<64>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "challenge_settlement")?;

        let channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        let pending: PendingChannelSettlement = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PendingChannelSettlement(
                channel_id,
            )))
            .ok_or(Error::Feature(FeatureError::NoPendingSettlement))?;

        let now = env.ledger().timestamp();
        if now >= pending.window_ends_at {
            return Err(Error::Feature(FeatureError::ChallengeWindowClosed));
        }

        if nonce <= pending.nonce {
            return Err(Error::Feature(FeatureError::InvalidNonce));
        }

        if merchant_amount < 0 || merchant_amount > channel.deposited {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        // Verify signature over (channel_id, merchant_amount, nonce)
        let mut msg = Bytes::new(&env);
        msg.append(&channel_id.to_xdr(&env));
        msg.append(&merchant_amount.to_xdr(&env));
        msg.append(&nonce.to_xdr(&env));
        env.crypto()
            .ed25519_verify(&channel.customer_pk, &msg, &signature);

        // Extend the window from now (reset the challenge clock)
        let new_window_ends_at = now + channel.challenge_window_seconds;

        let new_pending = PendingChannelSettlement {
            channel_id,
            merchant_amount,
            nonce,
            window_ends_at: new_window_ends_at,
        };

        env.store().set(
            &DataKey::Feature(FeatureKey::PendingChannelSettlement(channel_id)),
            &new_pending,
        );

        (SettlementChallenged {
            channel_id,
            new_nonce: nonce,
            new_merchant_amount: merchant_amount,
        })
        .publish(&env);

        Ok(())
    }

    /// Finalizes a pending channel settlement after the challenge window has elapsed.
    ///
    /// Issue #678: Funds are only transferred when the challenge window has closed
    /// without a successful challenge.
    ///
    /// # Arguments
    /// * `channel_id` - The ID of the channel to finalize.
    pub fn finalize_settlement(env: Env, channel_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "finalize_settlement")?;

        let mut channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        Self::require_merchant_not_paused(&env, &channel.merchant)?;

        if !channel.open {
            return Err(Error::Feature(FeatureError::ChannelClosed));
        }

        let pending: PendingChannelSettlement = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PendingChannelSettlement(
                channel_id,
            )))
            .ok_or(Error::Feature(FeatureError::NoPendingSettlement))?;

        let now = env.ledger().timestamp();
        if now < pending.window_ends_at {
            return Err(Error::Feature(FeatureError::ChallengeWindowOpen));
        }

        let merchant_amount = pending.merchant_amount;
        let customer_refund = channel.deposited - merchant_amount;

        // Conservation check
        if merchant_amount
            .checked_add(customer_refund)
            .ok_or(Error::Feature(FeatureError::BalanceSumMismatch))?
            != channel.deposited
        {
            return Err(Error::Feature(FeatureError::BalanceSumMismatch));
        }

        let token_client = token::Client::new(&env, &channel.token);
        let contract_address = env.current_contract_address();

        if merchant_amount > 0 {
            token_client.transfer(&contract_address, &channel.merchant, &merchant_amount);
        }
        if customer_refund > 0 {
            token_client.transfer(&contract_address, &channel.customer, &customer_refund);
        }

        channel.settled = merchant_amount;
        channel.settled_nonce = pending.nonce;
        channel.open = false;

        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannel(channel_id)),
            &channel,
        );
        env.store()
            .remove(&DataKey::Feature(FeatureKey::PendingChannelSettlement(
                channel_id,
            )));

        (ChannelSettled {
            channel_id,
            merchant_amount,
            customer_refund,
        })
        .publish(&env);

        Ok(())
    }

    /// Closes a payment channel cooperatively, without waiting out the challenge
    /// window (#766).
    ///
    /// When both parties agree on the final balance there is no reason to wait
    /// for the dispute window to elapse: this entry point settles the channel
    /// immediately. It requires an authorization from **both** the channel's
    /// customer and its merchant.
    ///
    /// Any pending unilateral settlement (`initiate_settlement`) is cancelled:
    /// the cooperative close supersedes it.
    ///
    /// # Arguments
    /// * `channel_id` - The ID of the channel to close.
    /// * `customer_amount` - Amount returned to the customer.
    /// * `merchant_amount` - Amount paid out to the merchant.
    /// * `nonce` - Strictly increasing nonce; must be greater than the channel's
    ///   `settled_nonce`.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns `FeatureError::ChannelNotFound` if the channel does not exist,
    /// `FeatureError::ChannelClosed` if it is already closed,
    /// `FeatureError::InvalidNonce` if the nonce is not strictly greater than
    /// the settled nonce, `BasicError::InvalidAmount` if either amount is
    /// negative and `FeatureError::BalanceSumMismatch` if the two amounts do
    /// not add up to `deposited - settled`.
    pub fn close_channel_cooperative(
        env: Env,
        channel_id: u64,
        customer_amount: i128,
        merchant_amount: i128,
        nonce: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "close_channel_cooperative")?;

        let mut channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        // Both parties must agree on the final balance (#766).
        channel.customer.require_auth();
        channel.merchant.require_auth();

        Self::require_merchant_not_paused(&env, &channel.merchant)?;

        if !channel.open {
            return Err(Error::Feature(FeatureError::ChannelClosed));
        }

        // Enforce strictly increasing nonce to prevent stale state replay.
        if nonce <= channel.settled_nonce {
            return Err(Error::Feature(FeatureError::InvalidNonce));
        }

        if customer_amount < 0 || merchant_amount < 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        // The two amounts must add up to the balance that is still in the
        // channel (#766).
        let remaining = channel.deposited - channel.settled;
        if customer_amount
            .checked_add(merchant_amount)
            .ok_or(Error::Feature(FeatureError::BalanceSumMismatch))?
            != remaining
        {
            return Err(Error::Feature(FeatureError::BalanceSumMismatch));
        }

        // A cooperative close cancels any pending unilateral settlement.
        env.store()
            .remove(&DataKey::Feature(FeatureKey::PendingChannelSettlement(
                channel_id,
            )));

        let token_client = token::Client::new(&env, &channel.token);
        let contract_address = env.current_contract_address();

        if merchant_amount > 0 {
            token_client.transfer(&contract_address, &channel.merchant, &merchant_amount);
        }
        if customer_amount > 0 {
            token_client.transfer(&contract_address, &channel.customer, &customer_amount);
        }

        channel.settled += merchant_amount;
        channel.settled_nonce = nonce;
        channel.open = false;

        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannel(channel_id)),
            &channel,
        );

        (ChannelClosedCooperatively {
            channel_id,
            merchant_amount,
            customer_refund: customer_amount,
            nonce,
        })
        .publish(&env);

        Ok(())
    }

    /// Legacy direct settlement (no challenge window) — kept for backward compatibility.
    ///
    /// Verifies the customer's signature over (channel_id, merchant_amount, nonce),
    /// transfers funds to the merchant and refunds the remainder to the customer,
    /// then closes the channel immediately.
    pub fn settle_channel(
        env: Env,
        channel_id: u64,
        merchant_amount: i128,
        nonce: u64,
        signature: BytesN<64>,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "settle_channel")?;

        let mut channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        Self::require_merchant_not_paused(&env, &channel.merchant)?;

        if !channel.open {
            return Err(Error::Feature(FeatureError::ChannelClosed));
        }

        if channel.expires_at > 0 && env.ledger().timestamp() > channel.expires_at {
            return Err(Error::Feature(FeatureError::ChannelExpired));
        }

        // Enforce strictly increasing nonce to prevent stale off-chain state replay
        if nonce <= channel.settled_nonce {
            return Err(Error::Feature(FeatureError::InvalidNonce));
        }

        if merchant_amount < 0 || merchant_amount > channel.deposited {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        // Verify signature over (channel_id, merchant_amount, nonce)
        let mut msg = Bytes::new(&env);
        msg.append(&channel_id.to_xdr(&env));
        msg.append(&merchant_amount.to_xdr(&env));
        msg.append(&nonce.to_xdr(&env));

        env.crypto()
            .ed25519_verify(&channel.customer_pk, &msg, &signature);

        let customer_refund = channel.deposited - merchant_amount;

        // Issue #385: assert the claimed settlement conserves the original deposit —
        // the merchant's claim plus the customer's derived refund must sum exactly
        // to what was deposited, never more.
        if merchant_amount
            .checked_add(customer_refund)
            .ok_or(Error::Feature(FeatureError::BalanceSumMismatch))?
            != channel.deposited
        {
            return Err(Error::Feature(FeatureError::BalanceSumMismatch));
        }
        let token_client = token::Client::new(&env, &channel.token);
        let contract_address = env.current_contract_address();

        if merchant_amount > 0 {
            token_client.transfer(&contract_address, &channel.merchant, &merchant_amount);
        }
        if customer_refund > 0 {
            token_client.transfer(&contract_address, &channel.customer, &customer_refund);
        }

        channel.settled = merchant_amount;
        channel.settled_nonce = nonce;
        channel.open = false;

        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannel(channel_id)),
            &channel,
        );

        (ChannelSettled {
            channel_id,
            merchant_amount,
            customer_refund,
        })
        .publish(&env);

        Ok(())
    }

    /// Closes an expired payment channel and refunds the full deposit to the customer.
    ///
    /// Only the customer or merchant can call this. The channel must be open
    /// and past its expiration timestamp.
    ///
    /// # Arguments
    /// * `caller` - The address initiating the close (must be customer or merchant).
    /// * `channel_id` - The ID of the expired channel.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not a channel participant, the channel
    /// is not found, already closed, or not yet expired.
    pub fn close_channel_expired(env: Env, caller: Address, channel_id: u64) -> Result<(), Error> {
        Self::require_not_paused(&env, "close_channel_expired")?;
        caller.require_auth();

        let mut channel: PaymentChannel = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))?;

        if caller != channel.customer && caller != channel.merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if !channel.open {
            return Err(Error::Feature(FeatureError::ChannelClosed));
        }

        if channel.expires_at == 0 || env.ledger().timestamp() <= channel.expires_at {
            return Err(Error::Feature(FeatureError::ChannelNotExpired));
        }

        let refund_amount = channel.deposited;
        let token_client = token::Client::new(&env, &channel.token);
        let contract_address = env.current_contract_address();

        if refund_amount > 0 {
            token_client.transfer(&contract_address, &channel.customer, &refund_amount);
        }

        channel.open = false;
        env.store().set(
            &DataKey::Feature(FeatureKey::PaymentChannel(channel_id)),
            &channel,
        );

        (ChannelExpiredClosed {
            channel_id,
            refunded_to: channel.customer.clone(),
        })
        .publish(&env);

        Ok(())
    }

    /// Retrieves a payment channel by its ID.
    ///
    /// # Arguments
    /// * `channel_id` - The channel ID.
    ///
    /// # Returns
    /// The `PaymentChannel` record.
    ///
    /// # Errors
    /// Returns an error if the channel is not found.
    pub fn get_channel(env: Env, channel_id: u64) -> Result<PaymentChannel, Error> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::PaymentChannel(channel_id)))
            .ok_or(Error::Feature(FeatureError::ChannelNotFound))
    }

    /// Retrieves the pending settlement for a channel (if any).
    pub fn get_pending_settlement(env: Env, channel_id: u64) -> Option<PendingChannelSettlement> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::PendingChannelSettlement(
                channel_id,
            )))
    }

    // ── SUBSCRIPTION: UPCOMING RENEWAL ANNOUNCEMENTS (Issue #679) ────────────

    /// Emits `SubscriptionRenewalUpcoming` for each subscription due within `window_seconds`.
    ///
    /// Stores the last announced billing cycle per subscription to avoid duplicates.
    /// Subscriptions not due within the window, or already announced for the current
    /// cycle, emit nothing.
    ///
    /// # Arguments
    /// * `ids` - Subscription IDs to check.
    /// * `window_seconds` - How far ahead (in seconds from now) to look.
    pub fn announce_upcoming_renewals(
        env: Env,
        ids: Vec<u64>,
        window_seconds: u64,
    ) -> Result<(), Error> {
        let now = env.ledger().timestamp();
        let window_end = now + window_seconds;

        for subscription_id in ids.iter() {
            let sub: Subscription =
                match env
                    .store()
                    .get(&DataKey::Subscription(SubscriptionKey::Data(
                        subscription_id,
                    ))) {
                    Some(s) => s,
                    None => continue,
                };

            if sub.status != SubscriptionStatus::Active {
                continue;
            }

            if sub.next_payment_at > window_end {
                continue;
            }

            // Use the payment_count as the cycle identifier — it increments on each
            // successful execution, so it uniquely identifies the upcoming cycle.
            let upcoming_cycle = sub.payment_count + 1;

            let last_announced: u64 = env
                .store()
                .get(&DataKey::Feature(
                    FeatureKey::SubscriptionLastAnnouncedCycle(subscription_id),
                ))
                .unwrap_or(0);

            if last_announced >= upcoming_cycle {
                // Already announced for this cycle
                continue;
            }

            env.store().set(
                &DataKey::Feature(FeatureKey::SubscriptionLastAnnouncedCycle(subscription_id)),
                &upcoming_cycle,
            );

            (SubscriptionRenewalUpcoming {
                subscription_id,
                next_payment_at: sub.next_payment_at,
                cycle: upcoming_cycle,
            })
            .publish(&env);
        }

        Ok(())
    }

    // ── SUBSCRIPTION: CHANGE PAYMENT TOKEN (Issue #680) ─────────────────────

    /// Allows a customer to change the payment token for a subscription.
    ///
    /// The new token must be in the merchant's per-merchant allowed-token list
    /// (or the global allowed list if no per-merchant list is configured).
    /// The change takes effect at the next billing cycle.
    ///
    /// # Arguments
    /// * `customer` - The subscriber (must authorize).
    /// * `subscription_id` - The subscription to update.
    /// * `new_token` - The new token address.
    pub fn change_subscription_token(
        env: Env,
        customer: Address,
        subscription_id: u64,
        new_token: Address,
    ) -> Result<(), Error> {
        customer.require_auth();

        let sub: Subscription = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Data(
                subscription_id,
            )))
            .ok_or(Error::Subscription(SubscriptionError::NotFound))?;

        if sub.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        if sub.status == SubscriptionStatus::Cancelled || sub.status == SubscriptionStatus::Expired
        {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        // Check merchant's per-merchant allowed tokens; fall back to global list
        let merchant_tokens: Vec<Address> = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::MerchantAllowedTokens(
                sub.merchant.clone(),
            )))
            .unwrap_or_else(|| Vec::new(&env));

        let token_ok = if merchant_tokens.is_empty() {
            // No per-merchant list: fall back to global allowed-token list
            Self::is_token_allowed(&env, &new_token)
        } else {
            merchant_tokens.contains(&new_token)
        };

        if !token_ok {
            return Err(Error::Feature(FeatureError::TokenNotAllowedForMerchant));
        }

        // Store the pending token change — applied at next billing cycle
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::NextToken(subscription_id)),
            &new_token,
        );

        (SubscriptionTokenChanged {
            subscription_id,
            new_token,
        })
        .publish(&env);

        Ok(())
    }

    /// Sets the per-merchant allowed token list.
    ///
    /// Only the merchant themselves may call this.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address (must authorize).
    /// * `tokens` - The list of accepted token addresses.
    pub fn set_merchant_allowed_tokens(
        env: Env,
        merchant: Address,
        tokens: Vec<Address>,
    ) -> Result<(), Error> {
        merchant.require_auth();
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::MerchantAllowedTokens(merchant)),
            &tokens,
        );
        Ok(())
    }

    /// Sets the `refund_unused_on_cancel` flag for a merchant.
    ///
    /// Issue #681: When `true`, customers receive a prorated refund on mid-cycle
    /// cancellation. Only the merchant may set this flag.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address (must authorize).
    /// * `enabled` - `true` to enable prorated refunds, `false` to disable.
    pub fn set_refund_unused_on_cancel(
        env: Env,
        merchant: Address,
        enabled: bool,
    ) -> Result<(), Error> {
        merchant.require_auth();
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::RefundUnusedOnCancel(merchant)),
            &enabled,
        );
        Ok(())
    }

    fn is_zero_address(env: &Env, address: &Address) -> bool {
        let xdr = address.to_xdr(env);
        // Check if it's a Contract address with all-zero bytes
        // Contract address type is 0x00 in the XDR
        if xdr.get(0).unwrap() == 0 && xdr.get(4).unwrap() == 0 {
            // Check if all 32 bytes are zero
            for i in 0..32 {
                if xdr.get(12 + (i as u32)).unwrap() != 0 {
                    return false;
                }
            }
            return true;
        }
        false
    }

    /// Creates a split payment that distributes funds to multiple recipients.
    ///
    /// Each recipient receives either a fixed amount (`fixed_amount: Some(..)`, `share_bps` 0)
    /// or a share in basis points (`fixed_amount: None`). Fixed amounts are carved out of
    /// `amount` first; bps shares are applied to the remainder. bps shares must total 10000.
    /// Up to 10 recipients are allowed. The payment is created in `Pending` status.
    ///
    /// # Arguments
    /// * `customer` - The customer initiating the payment (must authorize).
    /// * `merchant` - The primary merchant for the payment.
    /// * `amount` - Total payment amount in base token units.
    /// * `token` - Address of the token contract.
    /// * `recipients` - Vector of `SplitRecipient` with addresses, share_bps and fixed_amount.
    ///
    /// # Returns
    /// The payment ID on success.
    ///
    /// # Errors
    /// Returns an error if there are too many recipients, bps shares don't sum to 10000,
    /// a fixed amount is non-positive or combined with a bps share, the fixed amounts
    /// exceed `amount`, the customer is a recipient, a recipient share is below the minimum,
    /// or the customer's spend limit is exceeded.
    pub fn create_split_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        amount: i128,
        token: Address,
        recipients: Vec<SplitRecipient>,
    ) -> Result<u64, Error> {
        Self::require_merchant_not_paused(&env, &merchant)?;
        Self::require_registered_merchant(&env, &merchant)?;
        customer.require_auth();

        if recipients.len() > 10 {
            return Err(Error::Feature(FeatureError::TooManyRecipients));
        }

        let total_bps: u32 = recipients.iter().map(|r| r.share_bps).sum();
        if total_bps != 10000 {
            return Err(Error::Feature(FeatureError::InvalidSplitShares));
        }

        let mut total_fixed: i128 = 0;
        for r in recipients.iter() {
            if let Some(fixed) = r.fixed_amount {
                if fixed <= 0 || r.share_bps != 0 {
                    return Err(Error::FeatureExt(FeatureExtError::InvalidFixedAmount));
                }
                if fixed > amount - total_fixed {
                    return Err(Error::FeatureExt(FeatureExtError::FixedAmountsExceedTotal));
                }
                total_fixed += fixed;
            }
        }
        let remainder = amount - total_fixed;

        for r in recipients.iter() {
            if r.address == customer {
                return Err(Error::Feature(FeatureError::SenderIsRecipient));
            }
        }

        let min_split: Option<i128> = env.store().get(&DataKey::Config(ConfigKey::MinSplitAmount));
        if let Some(min_amount) = min_split {
            for r in recipients.iter() {
                let share = r
                    .fixed_amount
                    .unwrap_or((remainder * r.share_bps as i128) / 10000);
                if share < min_amount {
                    return Err(Error::Feature(FeatureError::BelowMinSplitAmount));
                }
            }
        }

        // Check customer spend limit (#282)
        PaymentContract::check_and_update_spend_limit(&env, &customer, amount)?;

        let counter: u64 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Counter))
            .unwrap_or(0);
        let payment_id = counter + 1;

        let token_client = token::Client::new(&env, &token);
        let contract_address = env.current_contract_address();
        token_client.transfer(&customer, &contract_address, &amount);

        let current_timestamp = env.ledger().timestamp();
        let payment = Payment {
            id: payment_id,
            customer: customer.clone(),
            payer: customer.clone(),
            merchant: merchant.clone(),
            amount,
            token,
            currency: Currency::USDC,
            status: PaymentStatus::Pending,
            created_at: current_timestamp,
            expires_at: 0,
            metadata: String::from_str(&env, ""),
            notes: String::from_str(&env, ""),
            refunded_amount: 0,
        };

        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        env.store()
            .set(&DataKey::Payment(PaymentKey::Counter), &payment_id);
        PaymentContract::record_status_change(
            &env,
            payment_id,
            PaymentStatus::Pending,
            customer.clone(),
        );

        // Index by customer
        let customer_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(
                customer.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Payments(customer.clone(), customer_count)),
            &payment_id,
        );
        env.store().set(
            &DataKey::Customer(CustomerDataKey::PaymentCount(customer.clone())),
            &(customer_count + 1),
        );

        // Index by merchant
        let merchant_count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::PaymentCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Payments(merchant.clone(), merchant_count)),
            &payment_id,
        );
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::PaymentCount(merchant.clone())),
            &(merchant_count + 1),
        );

        // Paged merchant payment index (100 entries per page)
        {
            const PAGE_SIZE: u64 = 100;
            let page_num = merchant_count / PAGE_SIZE;
            let mut page: Vec<u64> = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(
                    merchant.clone(),
                    page_num,
                )))
                .unwrap_or_else(|| Vec::new(&env));
            page.push_back(payment_id);
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::MerchantPaymentsPage(
                    merchant.clone(),
                    page_num,
                )),
                &page,
            );
        }

        // Update global analytics
        let mut analytics: PaymentAnalytics = env
            .store()
            .get(&DataKey::Feature(FeatureKey::PaymentAnalytics))
            .unwrap_or(PaymentAnalytics {
                total_payments_created: 0,
                total_payments_completed: 0,
                total_payments_cancelled: 0,
                total_payments_refunded: 0,
                total_volume: 0,
                total_refunded_volume: 0,
                unique_customers: 0,
                unique_merchants: 0,
            });
        analytics.total_payments_created += 1;
        analytics.total_volume += amount;
        if customer_count == 0 {
            analytics.unique_customers += 1;
        }
        if merchant_count == 0 {
            analytics.unique_merchants += 1;
            let global_count: u64 = env
                .store()
                .get(&DataKey::Config(ConfigKey::GlobalMerchantCount))
                .unwrap_or(0);
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::GlobalList(global_count)),
                &merchant,
            );
            env.store().set(
                &DataKey::Config(ConfigKey::GlobalMerchantCount),
                &(global_count + 1),
            );
        }
        env.store()
            .set(&DataKey::Feature(FeatureKey::PaymentAnalytics), &analytics);

        // Update merchant analytics (per-merchant total volume)
        let mut m_analytics: MerchantAnalytics = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::Analytics(
                merchant.clone(),
            )))
            .unwrap_or(MerchantAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_completed: 0,
                total_cancelled: 0,
                total_refunded: 0,
                total_refunded_volume: 0,
            });
        m_analytics.total_payments += 1;
        m_analytics.total_volume += amount;
        env.store().set(
            &DataKey::Merchant(MerchantDataKey::Analytics(merchant.clone())),
            &m_analytics,
        );

        // Update customer analytics
        let mut c_analytics: CustomerAnalytics = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::Analytics(
                customer.clone(),
            )))
            .unwrap_or(CustomerAnalytics {
                total_payments: 0,
                total_volume: 0,
                total_refunds: 0,
                avg_transaction_size: 0,
                peak_hour: 0,
                top_merchant: None,
                top_merchant_volume: 0,
                first_payment_at: 0,
                last_payment_at: 0,
            });
        c_analytics.total_payments += 1;
        c_analytics.total_volume += amount;
        c_analytics.avg_transaction_size =
            c_analytics.total_volume / (c_analytics.total_payments as i128);
        if c_analytics.first_payment_at == 0 {
            c_analytics.first_payment_at = current_timestamp;
        }
        c_analytics.last_payment_at = current_timestamp;

        // Track per-merchant volume
        let prev_merchant_vol: i128 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::MerchantVolume(
                customer.clone(),
                merchant.clone(),
            )))
            .unwrap_or(0);
        let new_merchant_vol = prev_merchant_vol + amount;
        env.store().set(
            &DataKey::Customer(CustomerDataKey::MerchantVolume(
                customer.clone(),
                merchant.clone(),
            )),
            &new_merchant_vol,
        );
        if prev_merchant_vol == 0 {
            let m_count: u64 = env
                .store()
                .get(&DataKey::Customer(CustomerDataKey::MerchantCount(
                    customer.clone(),
                )))
                .unwrap_or(0);
            env.store().set(
                &DataKey::Customer(CustomerDataKey::MerchantList(customer.clone(), m_count)),
                &merchant,
            );
            env.store().set(
                &DataKey::Customer(CustomerDataKey::MerchantCount(customer.clone())),
                &(m_count + 1),
            );
        }
        if new_merchant_vol > c_analytics.top_merchant_volume {
            c_analytics.top_merchant_volume = new_merchant_vol;
            c_analytics.top_merchant = Some(merchant.clone());
        }
        env.store().set(
            &DataKey::Customer(CustomerDataKey::Analytics(customer.clone())),
            &c_analytics,
        );

        let config = PaymentSplitConfig {
            payment_id,
            recipients,
            executed: false,
        };
        env.store().set(
            &DataKey::Feature(FeatureKey::SplitConfig(payment_id)),
            &config,
        );

        (PaymentCreated {
            payment_id,
            payer: customer.clone(),
            customer,
            merchant,
            amount,
        })
        .publish(&env);

        Ok(payment_id)
    }

    /// Executes the settlement of a split payment, distributing funds to recipients.
    ///
    /// Only callable by an admin. Each fixed-amount recipient receives its `fixed_amount`;
    /// each bps recipient receives its pro-rata share of the remainder (`amount` minus all
    /// fixed amounts). The split config is marked as executed.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must authorize).
    /// * `payment_id` - The ID of the split payment to settle.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the split config is not found, already executed,
    /// or the payment is not found.
    pub fn execute_split_settlement(
        env: Env,
        admin: Address,
        payment_id: u64,
    ) -> Result<(), Error> {
        admin.require_auth();

        let mut config: PaymentSplitConfig = env
            .store()
            .get(&DataKey::Feature(FeatureKey::SplitConfig(payment_id)))
            .ok_or(Error::Feature(FeatureError::SplitConfigNotFound))?;

        if config.executed {
            return Err(Error::Feature(FeatureError::SplitAlreadyExecuted));
        }

        let mut payment: Payment = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Data(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        // Prevent double-spending: ensure payment is still Pending
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        let token_client = token::Client::new(&env, &payment.token);
        let contract_address = env.current_contract_address();

        let fixed_total: i128 = config
            .recipients
            .iter()
            .filter_map(|r| r.fixed_amount)
            .sum();
        let remainder = payment.amount - fixed_total;
        for recipient in config.recipients.iter() {
            let share = recipient
                .fixed_amount
                .unwrap_or((remainder * recipient.share_bps as i128) / 10000);
            token_client.transfer(&contract_address, &recipient.address, &share);
        }

        config.executed = true;
        env.store().set(
            &DataKey::Feature(FeatureKey::SplitConfig(payment_id)),
            &config,
        );

        // Mark payment as Completed to prevent subsequent complete_payment calls
        payment.status = PaymentStatus::Completed;
        env.store()
            .set(&DataKey::Payment(PaymentKey::Data(payment_id)), &payment);
        PaymentContract::record_status_change(&env, payment_id, PaymentStatus::Completed, admin);

        Ok(())
    }

    /// Returns the split configuration for a payment.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID.
    ///
    /// # Returns
    /// `Some(PaymentSplitConfig)` if a split was configured, `None` otherwise.
    pub fn get_split_config(env: Env, payment_id: u64) -> Option<PaymentSplitConfig> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::SplitConfig(payment_id)))
    }

    /// Sets the minimum amount per split recipient for split payments.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `min_amount` - Minimum amount each recipient must receive.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin.
    pub fn set_min_split_amount(env: Env, admin: Address, min_amount: i128) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::MinSplitAmount), &min_amount);
        Ok(())
    }

    /// Returns the minimum amount configured for split payments.
    ///
    /// # Returns
    /// `Some(i128)` if configured, `None` if no minimum is set.
    pub fn get_min_split_amount(env: Env) -> Option<i128> {
        env.store().get(&DataKey::Config(ConfigKey::MinSplitAmount))
    }

    // ── FEE SWEEP (#216) ─────────────────────────────────────────────────────

    /// Sets the recipient address for platform fee sweeps.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `recipient` - The address that will receive swept fees.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin.
    pub fn set_sweep_recipient(env: Env, admin: Address, recipient: Address) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .set(&DataKey::Feature(FeatureKey::SweepRecipient), &recipient);
        Ok(())
    }

    /// Sweeps all accumulated platform fees to the configured recipient.
    ///
    /// Transfers the full accumulated fee balance, resets the counter,
    /// and records the sweep in history.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    ///
    /// # Returns
    /// The amount swept as `i128`.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin, the sweep recipient
    /// is not set, the fee config is missing, or there are no fees to sweep.
    pub fn sweep_platform_fees(env: Env, admin: Address) -> Result<i128, Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let recipient: Address = env
            .store()
            .get(&DataKey::Feature(FeatureKey::SweepRecipient))
            .ok_or(Error::Feature(FeatureError::SweepRecipientNotSet))?;
        let accumulated: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0);
        if accumulated <= 0 {
            return Err(Error::Feature(FeatureError::NothingToSweep));
        }
        let fee_config: FeeConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::FeeConfig))
            .ok_or(Error::Feature(FeatureError::FeeConfigNotFound))?;
        let token_client = token::Client::new(&env, &fee_config.fee_token);
        token_client.transfer(&env.current_contract_address(), &recipient, &accumulated);
        env.store()
            .set(&DataKey::Payment(PaymentKey::AccumulatedFees), &0i128);
        let sweep_id: u64 = env
            .store()
            .get(&DataKey::Feature(FeatureKey::SweepCounter))
            .unwrap_or(0)
            + 1;
        env.store()
            .set(&DataKey::Feature(FeatureKey::SweepCounter), &sweep_id);
        let record = FeeSweepRecord {
            sweep_id,
            amount: accumulated,
            token: fee_config.fee_token,
            recipient,
            swept_at: env.ledger().timestamp(),
        };
        env.store().set(
            &DataKey::Feature(FeatureKey::SweepHistory(sweep_id)),
            &record,
        );
        Ok(accumulated)
    }

    /// Returns the most recent fee sweep records, up to the specified limit.
    ///
    /// # Arguments
    /// * `limit` - Maximum number of sweep records to return.
    ///
    /// # Returns
    /// A vector of `FeeSweepRecord`, ordered from oldest to newest within the limit.
    pub fn get_sweep_history(env: Env, limit: u32) -> Vec<FeeSweepRecord> {
        let total: u64 = env
            .store()
            .get(&DataKey::Feature(FeatureKey::SweepCounter))
            .unwrap_or(0);
        let mut result = Vec::new(&env);
        let start = if total > limit as u64 {
            total - limit as u64 + 1
        } else {
            1
        };
        for i in start..=total {
            if let Some(record) = env
                .store()
                .get(&DataKey::Feature(FeatureKey::SweepHistory(i)))
            {
                result.push_back(record);
            }
        }
        result
    }

    /// Returns the total accumulated platform fees available for sweeping.
    ///
    /// # Returns
    /// Accumulated fees as `i128`.
    pub fn get_sweepable_balance(env: Env) -> i128 {
        env.store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0)
    }

    // ── CUSTOMER SPEND LIMITS (#217) ─────────────────────────────────────────

    /// Sets a spending limit for a customer over a rolling time period.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `customer` - The customer to set the limit for.
    /// * `limit` - Maximum spending amount within the period.
    /// * `period_seconds` - Duration of the rolling period in seconds.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin.
    pub fn set_customer_spend_limit(
        env: Env,
        admin: Address,
        customer: Address,
        limit: i128,
        period_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let now = env.ledger().timestamp();
        let spend_limit = CustomerSpendLimit {
            customer: customer.clone(),
            limit_amount: limit,
            period_seconds,
            used: 0,
            period_start: now,
        };
        env.store().set(
            &DataKey::Feature(FeatureKey::CustomerSpendLimit(customer)),
            &spend_limit,
        );
        Ok(())
    }

    /// Returns the current spend limit configuration for a customer.
    ///
    /// # Arguments
    /// * `customer` - The customer address.
    ///
    /// # Returns
    /// `Some(CustomerSpendLimit)` if a limit is configured, `None` otherwise.
    pub fn get_spend_limit(env: Env, customer: Address) -> Option<CustomerSpendLimit> {
        env.store()
            .get(&DataKey::Feature(FeatureKey::CustomerSpendLimit(customer)))
    }

    /// Removes the spending limit for a customer.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `customer` - The customer whose limit should be removed.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin.
    pub fn remove_customer_spend_limit(
        env: Env,
        admin: Address,
        customer: Address,
    ) -> Result<(), Error> {
        admin.require_auth();
        let config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .remove(&DataKey::Feature(FeatureKey::CustomerSpendLimit(customer)));
        Ok(())
    }

    /// Checks whether a customer can spend the given amount without exceeding their limit.
    ///
    /// Returns `true` if no limit is configured or if the amount fits within the
    /// remaining allowance for the current period.
    ///
    /// # Arguments
    /// * `customer` - The customer address.
    /// * `amount` - The amount to check.
    ///
    /// # Returns
    /// `true` if the spend is allowed, `false` if it would exceed the limit.
    pub fn check_spend_allowance(env: Env, customer: Address, amount: i128) -> bool {
        let limit: Option<CustomerSpendLimit> = env
            .store()
            .get(&DataKey::Feature(FeatureKey::CustomerSpendLimit(customer)));
        match limit {
            None => true,
            Some(l) => {
                let now = env.ledger().timestamp();
                let used = if now > l.period_start + l.period_seconds {
                    0
                } else {
                    l.used
                };
                used + amount <= l.limit_amount
            }
        }
    }

    fn check_and_update_spend_limit(
        env: &Env,
        customer: &Address,
        amount: i128,
    ) -> Result<(), Error> {
        let limit: Option<CustomerSpendLimit> =
            env.store()
                .get(&DataKey::Feature(FeatureKey::CustomerSpendLimit(
                    customer.clone(),
                )));
        let mut limit = match limit {
            None => return Ok(()),
            Some(l) => l,
        };
        let now = env.ledger().timestamp();
        if now > limit.period_start + limit.period_seconds {
            limit.used = 0;
            limit.period_start = now;
        }
        if limit.used + amount > limit.limit_amount {
            return Err(Error::Feature(FeatureError::SpendLimitExceeded));
        }
        limit.used += amount;
        env.store().set(
            &DataKey::Feature(FeatureKey::CustomerSpendLimit(customer.clone())),
            &limit,
        );
        Ok(())
    }

    /// Returns spend-limit allowance consumed by a payment that never settled
    /// (cancelled, expired or refunded while Pending). Only usage from the
    /// current period is restored, and `used` never drops below zero.
    fn restore_spend_limit(env: &Env, payment: &Payment) {
        // #771: the spend limit is consumed by the address that funds the
        // payment, so the allowance is restored for the payer.
        let key = DataKey::Feature(FeatureKey::CustomerSpendLimit(payment.payer.clone()));
        let mut limit: CustomerSpendLimit = match env.store().get(&key) {
            Some(l) => l,
            None => return,
        };
        if payment.created_at < limit.period_start {
            return;
        }
        limit.used = limit.used.saturating_sub(payment.amount).max(0);
        env.store().set(&key, &limit);
    }

    /// Appends a `(status, timestamp, actor)` entry to a payment's status
    /// history (#682), dropping the oldest entry once `MAX_STATUS_HISTORY` is
    /// reached. No extra event is emitted: each transition already publishes
    /// its own lifecycle event (`PaymentCompleted`, `PaymentRefunded`, ...).
    fn record_status_change(env: &Env, payment_id: u64, status: PaymentStatus, actor: Address) {
        let key = DataKey::Payment(PaymentKey::StatusHistory(payment_id));
        let mut history: Vec<PaymentStatusEntry> =
            env.store().get(&key).unwrap_or_else(|| Vec::new(env));
        if history.len() >= MAX_STATUS_HISTORY {
            history.pop_front();
        }
        history.push_back(PaymentStatusEntry {
            status,
            timestamp: env.ledger().timestamp(),
            actor,
        });
        env.store().set(&key, &history);
    }

    fn get_tip(env: &Env, payment_id: u64) -> i128 {
        env.store()
            .get(&DataKey::Payment(PaymentKey::Tip(payment_id)))
            .unwrap_or(0)
    }

    /// Returns a pending payment's escrowed tip to the payer (#675, #771). The tip
    /// record is kept so `get_payment_tip` still reports what was tipped.
    fn return_tip(env: &Env, payment: &Payment) {
        let tip = PaymentContract::get_tip(env, payment.id);
        if tip <= 0 {
            return;
        }
        let token_client = token::Client::new(env, &payment.token);
        token_client.transfer(&env.current_contract_address(), &payment.payer, &tip);
        (PaymentTipReturned {
            payment_id: payment.id,
            customer: payment.payer.clone(),
            tip_amount: tip,
        })
        .publish(env);
    }

    // ── SUBSCRIPTION GROUPS (#218) ────────────────────────────────────────────

    /// Creates a new subscription group with a discount.
    ///
    /// # Arguments
    /// * `owner` - The owner of the group (must authorize).
    /// * `discount_bps` - Discount applied to group subscriptions, in basis points.
    ///
    /// # Returns
    /// The group ID on success.
    pub fn create_subscription_group(
        env: Env,
        owner: Address,
        discount_bps: u32,
    ) -> Result<u64, Error> {
        owner.require_auth();
        let group_id: u64 = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::GroupCounter))
            .unwrap_or(0)
            + 1;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::GroupCounter),
            &group_id,
        );
        let group = SubscriptionGroup {
            group_id,
            owner,
            subscription_ids: Vec::new(&env),
            discount_bps,
            active: true,
        };
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Group(group_id)),
            &group,
        );
        Ok(group_id)
    }

    /// Adds a subscription to a group.
    ///
    /// Maximum 20 subscriptions per group. A subscription cannot belong
    /// to multiple groups simultaneously.
    ///
    /// # Arguments
    /// * `owner` - The group owner (must authorize).
    /// * `group_id` - The group to add the subscription to.
    /// * `subscription_id` - The subscription to add.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the group is not found, caller is not the owner,
    /// the group is full, or the subscription is already in a group.
    pub fn add_to_group(
        env: Env,
        owner: Address,
        group_id: u64,
        subscription_id: u64,
    ) -> Result<(), Error> {
        owner.require_auth();
        let mut group: SubscriptionGroup = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Group(group_id)))
            .ok_or(Error::Subscription(SubscriptionError::GroupNotFound))?;
        if group.owner != owner {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if group.subscription_ids.len() >= 20 {
            return Err(Error::Subscription(
                SubscriptionError::GroupSizeLimitExceeded,
            ));
        }
        if env
            .store()
            .get::<u64>(&DataKey::Subscription(SubscriptionKey::GroupMembership(
                subscription_id,
            )))
            .is_some()
        {
            return Err(Error::Subscription(SubscriptionError::AlreadyInGroup));
        }
        group.subscription_ids.push_back(subscription_id);
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Group(group_id)),
            &group,
        );
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::GroupMembership(subscription_id)),
            &group_id,
        );
        Ok(())
    }

    /// Removes a subscription from a group.
    ///
    /// # Arguments
    /// * `owner` - The group owner (must authorize).
    /// * `group_id` - The group to remove the subscription from.
    /// * `subscription_id` - The subscription to remove.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the group is not found or the caller is not the owner.
    pub fn remove_from_group(
        env: Env,
        owner: Address,
        group_id: u64,
        subscription_id: u64,
    ) -> Result<(), Error> {
        owner.require_auth();
        let mut group: SubscriptionGroup = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Group(group_id)))
            .ok_or(Error::Subscription(SubscriptionError::GroupNotFound))?;
        if group.owner != owner {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let mut new_ids = Vec::new(&env);
        for id in group.subscription_ids.iter() {
            if id != subscription_id {
                new_ids.push_back(id);
            }
        }
        group.subscription_ids = new_ids;
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Group(group_id)),
            &group,
        );
        env.store()
            .remove(&DataKey::Subscription(SubscriptionKey::GroupMembership(
                subscription_id,
            )));
        Ok(())
    }

    /// Returns the subscription group record for a given group ID.
    ///
    /// # Arguments
    /// * `group_id` - The group ID.
    ///
    /// # Returns
    /// `Some(SubscriptionGroup)` if the group exists, `None` otherwise.
    pub fn get_subscription_group(env: Env, group_id: u64) -> Option<SubscriptionGroup> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::Group(group_id)))
    }

    /// Returns the earliest next billing timestamp across all subscriptions in a group.
    ///
    /// # Arguments
    /// * `group_id` - The group ID.
    ///
    /// # Returns
    /// The earliest `next_payment_at` timestamp, or 0 if the group has no subscriptions.
    pub fn get_group_next_billing(env: Env, group_id: u64) -> u64 {
        let group: Option<SubscriptionGroup> = env
            .store()
            .get(&DataKey::Subscription(SubscriptionKey::Group(group_id)));
        let group = match group {
            None => return 0,
            Some(g) => g,
        };
        let mut earliest: u64 = u64::MAX;
        for sub_id in group.subscription_ids.iter() {
            if let Some(sub) = env
                .store()
                .get::<Subscription>(&DataKey::Subscription(SubscriptionKey::Data(sub_id)))
            {
                if sub.next_payment_at < earliest {
                    earliest = sub.next_payment_at;
                }
            }
        }
        if earliest == u64::MAX {
            0
        } else {
            earliest
        }
    }

    // ── FINALITY DELAY (#219) ─────────────────────────────────────────────────

    /// Configures the finality delay settings for pending settlements.
    ///
    /// # Arguments
    /// * `admin` - Admin address (must be a multi-sig admin).
    /// * `config` - The `FinalityConfig` to apply.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not an admin.
    pub fn configure_finality_delay(
        env: Env,
        admin: Address,
        config: FinalityConfig,
    ) -> Result<(), Error> {
        admin.require_auth();
        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        env.store()
            .set(&DataKey::Config(ConfigKey::FinalityConfig), &config);
        Ok(())
    }

    /// Returns the current finality delay configuration.
    ///
    /// # Returns
    /// `Some(FinalityConfig)` if configured, `None` otherwise.
    pub fn get_finality_config(env: Env) -> Option<FinalityConfig> {
        env.store().get(&DataKey::Config(ConfigKey::FinalityConfig))
    }

    /// Finalizes a pending settlement by transferring funds to the merchant.
    ///
    /// The settlement's release time must have passed. After finalization,
    /// the settlement is marked as finalized and cannot be finalized again.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID of the pending settlement.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the settlement is already finalized, not found,
    /// or the release time has not yet passed.
    pub fn finalize_pending_settlement(env: Env, payment_id: u64) -> Result<(), Error> {
        if env
            .store()
            .has(&DataKey::State(StateDataKey::SettlementFinalized(
                payment_id,
            )))
        {
            return Err(Error::Feature(FeatureError::SettlementAlreadyFinalized));
        }
        let settlement: PendingSettlement = env
            .store()
            .get(&DataKey::Payment(PaymentKey::PendingSettlement(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;
        let now = env.ledger().timestamp();
        if now < settlement.release_at {
            return Err(Error::Feature(FeatureError::SettlementNotReady));
        }
        // Issue #901: the rolling reserve applies when held funds are paid out.
        let held = Self::withhold_rolling_reserve(
            &env,
            &settlement.merchant,
            &settlement.token,
            settlement.amount,
        );
        let token_client = token::Client::new(&env, &settlement.token);
        token_client.transfer(
            &env.current_contract_address(),
            &settlement.merchant,
            &(settlement.amount - held),
        );
        env.store().set(
            &DataKey::State(StateDataKey::SettlementFinalized(payment_id)),
            &true,
        );
        Ok(())
    }

    // ── Issue #901: Rolling reserve on merchant payouts ──────────────────

    /// Maximum number of held slices `release_rolling_reserve` releases per call.
    pub const MAX_RESERVE_RELEASE_SLICES: u32 = 50;

    /// Configures a rolling reserve on a merchant's settlements.
    ///
    /// While configured, `bps` of every settlement paid to the merchant is
    /// withheld in the contract as a slice that `release_rolling_reserve` pays
    /// out `hold_seconds` after it was withheld. Passing `bps == 0` disables
    /// the reserve for future settlements; slices already held keep their
    /// original release time and are never released early. Changing the
    /// reserve only affects settlements made afterwards.
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize).
    /// * `merchant` - The merchant whose settlements are held back.
    /// * `bps` - Share withheld, in basis points (`0` disables, max `10_000`).
    /// * `hold_seconds` - How long each slice is held; must be positive when `bps > 0`.
    ///
    /// # Errors
    /// * `MultiSigNotInitialized` / `Unauthorized` - caller is not an admin.
    /// * `InvalidRollingReserve` - `bps > 10_000`, or `bps > 0` with `hold_seconds == 0`.
    ///
    /// # Events
    /// Emits `RollingReserveSet`.
    pub fn set_rolling_reserve(
        env: Env,
        admin: Address,
        merchant: Address,
        bps: u32,
        hold_seconds: u64,
    ) -> Result<(), Error> {
        admin.require_auth();
        let ms_config: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !ms_config.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if bps > 10_000 || (bps > 0 && hold_seconds == 0) {
            return Err(Error::FeatureExt(FeatureExtError::InvalidRollingReserve));
        }

        let key = DataKey::Merchant(MerchantDataKey::RollingReserveConfig(merchant.clone()));
        if bps == 0 {
            env.store().remove(&key);
        } else {
            env.store()
                .set(&key, &RollingReserveConfig { bps, hold_seconds });
        }

        (RollingReserveSet {
            merchant,
            bps,
            hold_seconds,
        })
        .publish(&env);
        Ok(())
    }

    /// Returns a merchant's rolling reserve configuration, or `None` if disabled.
    pub fn get_rolling_reserve(env: Env, merchant: Address) -> Option<RollingReserveConfig> {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::RollingReserveConfig(
                merchant,
            )))
    }

    /// Returns the total amount of `token` currently held in the merchant's
    /// rolling reserve (withheld and not yet released).
    pub fn get_rolling_reserve_held(env: Env, merchant: Address, token: Address) -> i128 {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::RollingReserveHeld(
                merchant, token,
            )))
            .unwrap_or(0)
    }

    /// Adds `delta` (negative to subtract) to the all-merchant rolling reserve
    /// total for `token`, never letting it drop below zero.
    fn adjust_rolling_reserve_total(env: &Env, token: &Address, delta: i128) {
        let key = DataKey::Merchant(MerchantDataKey::RollingReserveHeldTotal(token.clone()));
        let total: i128 = env.store().get(&key).unwrap_or(0);
        let updated = total.saturating_add(delta).max(0);
        if updated > 0 {
            env.store().set(&key, &updated);
        } else {
            env.store().remove(&key);
        }
    }

    /// Returns the amount of `token` this contract has recorded as owed to
    /// others: rolling reserve held for all merchants in `token`, plus the
    /// accumulated platform fees when `token` is the configured fee token.
    ///
    /// Used by the admin coordinator's `check_solvency`. Read-only.
    ///
    /// Note: rolling reserve withheld before this total existed is not
    /// included until it is released.
    pub fn get_token_liabilities(env: Env, token: Address) -> i128 {
        let reserve: i128 = env
            .store()
            .get(&DataKey::Merchant(
                MerchantDataKey::RollingReserveHeldTotal(token.clone()),
            ))
            .unwrap_or(0);
        let fees: i128 = match env
            .store()
            .get::<FeeConfig>(&DataKey::Config(ConfigKey::FeeConfig))
        {
            Some(config) if config.fee_token == token => env
                .store()
                .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
                .unwrap_or(0),
            _ => 0,
        };
        reserve.saturating_add(fees)
    }

    /// Admin withdraws every accumulated platform fee held in `token` to `to`.
    ///
    /// Unlike `withdraw_fees`, the destination is chosen by the caller, which
    /// lets the admin coordinator sweep fees to a treasury of its choosing.
    ///
    /// # Arguments
    /// * `admin` - A multisig admin (must authorize).
    /// * `token` - The token to withdraw; only the configured fee token holds fees.
    /// * `to` - The address that receives the fees.
    ///
    /// # Returns
    /// The amount transferred; `0` when `token` is not the fee token or no
    /// fees have accumulated.
    ///
    /// # Errors
    /// * `MultiSigNotInitialized` / `Unauthorized` - caller is not an admin.
    /// * `FeeConfigNotFound` - no fee configuration has been set.
    ///
    /// # Events
    /// Emits `FeesWithdrawn` when an amount is transferred.
    pub fn withdraw_fees_to(
        env: Env,
        admin: Address,
        token: Address,
        to: Address,
    ) -> Result<i128, Error> {
        admin.require_auth();
        let multisig: MultiSigConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::MultiSigConfig))
            .ok_or(Error::Basic(BasicError::MultiSigNotInitialized))?;
        if !multisig.admins.contains(&admin) {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        let fee_config: FeeConfig = env
            .store()
            .get(&DataKey::Config(ConfigKey::FeeConfig))
            .ok_or(Error::Feature(FeatureError::FeeConfigNotFound))?;
        if fee_config.fee_token != token {
            return Ok(0);
        }
        let accumulated: i128 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::AccumulatedFees))
            .unwrap_or(0);
        if accumulated <= 0 {
            return Ok(0);
        }
        env.store()
            .set(&DataKey::Payment(PaymentKey::AccumulatedFees), &0i128);
        token::Client::new(&env, &token).transfer(
            &env.current_contract_address(),
            &to,
            &accumulated,
        );
        (FeesWithdrawn {
            amount: accumulated,
            treasury: to,
        })
        .publish(&env);
        Ok(accumulated)
    }

    /// Returns the merchant's unreleased rolling reserve slices, oldest first,
    /// up to `MAX_RESERVE_RELEASE_SLICES` entries.
    pub fn get_rolling_reserve_slices(env: Env, merchant: Address) -> Vec<RollingReserveSlice> {
        let head: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::RollingReserveHead(
                merchant.clone(),
            )))
            .unwrap_or(0);
        let count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::RollingReserveCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        let mut slices = Vec::new(&env);
        let mut index = head;
        while index < count && slices.len() < Self::MAX_RESERVE_RELEASE_SLICES {
            if let Some(slice) = env.store().get::<RollingReserveSlice>(&DataKey::Merchant(
                MerchantDataKey::RollingReserveSlice(merchant.clone(), index),
            )) {
                slices.push_back(slice);
            }
            index += 1;
        }
        slices
    }

    /// Pays out the merchant's rolling reserve slices whose hold has elapsed.
    ///
    /// Slices are released oldest first and release stops at the first slice
    /// still on hold, so no slice is ever released before its `release_at`.
    /// At most `MAX_RESERVE_RELEASE_SLICES` slices are released per call; call
    /// again to release more. Anyone may call this; funds always go to the
    /// merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant whose held funds are released.
    ///
    /// # Returns
    /// The number of slices released.
    ///
    /// # Errors
    /// * `ContractPaused` / `FunctionPaused` - the contract or function is paused.
    /// * `NoReleasableReserve` - no held slice has reached its release time.
    /// * `PayoutsHeld` - the merchant's payouts are held (#963); slices stay in place.
    ///
    /// # Events
    /// Emits one `RollingReserveReleased` per token released.
    pub fn release_rolling_reserve(env: Env, merchant: Address) -> Result<u32, Error> {
        Self::require_not_paused(&env, "release_rolling_reserve")?;
        if Self::payouts_held(&env, &merchant) {
            return Err(Error::FeatureExt(FeatureExtError::PayoutsHeld));
        }
        let head_key = DataKey::Merchant(MerchantDataKey::RollingReserveHead(merchant.clone()));
        let head: u64 = env.store().get(&head_key).unwrap_or(0);
        let count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::RollingReserveCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        let now = env.ledger().timestamp();

        let mut totals: Map<Address, i128> = Map::new(&env);
        let mut released: u32 = 0;
        let mut index = head;
        while index < count && released < Self::MAX_RESERVE_RELEASE_SLICES {
            let slice_key = DataKey::Merchant(MerchantDataKey::RollingReserveSlice(
                merchant.clone(),
                index,
            ));
            if let Some(slice) = env.store().get::<RollingReserveSlice>(&slice_key) {
                if slice.release_at > now {
                    break;
                }
                let sum = totals.get(slice.token.clone()).unwrap_or(0) + slice.amount;
                totals.set(slice.token, sum);
                env.store().remove(&slice_key);
                released += 1;
            }
            index += 1;
        }
        if released == 0 {
            return Err(Error::FeatureExt(FeatureExtError::NoReleasableReserve));
        }
        env.store().set(&head_key, &index);

        for (token, amount) in totals.iter() {
            let held_key = DataKey::Merchant(MerchantDataKey::RollingReserveHeld(
                merchant.clone(),
                token.clone(),
            ));
            let held: i128 = env.store().get(&held_key).unwrap_or(0);
            let remaining = held - amount;
            if remaining > 0 {
                env.store().set(&held_key, &remaining);
            } else {
                env.store().remove(&held_key);
            }
            Self::adjust_rolling_reserve_total(&env, &token, -amount);
            Self::transfer_merchant_payout(&env, &merchant, &token, amount);
            (RollingReserveReleased {
                merchant: merchant.clone(),
                token,
                amount,
            })
            .publish(&env);
        }
        Ok(released)
    }

    /// Returns all pending (non-finalized) settlements for a merchant.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address.
    ///
    /// # Returns
    /// A vector of `PendingSettlement` records that have not yet been finalized.
    pub fn get_pending_settlements(env: Env, merchant: Address) -> Vec<PendingSettlement> {
        let count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::PendingSettlementCount(
                merchant.clone(),
            )))
            .unwrap_or(0);
        let mut result = Vec::new(&env);
        for i in 0..count {
            if let Some(payment_id) =
                env.store()
                    .get::<u64>(&DataKey::Merchant(MerchantDataKey::PendingSettlementIndex(
                        merchant.clone(),
                        i,
                    )))
            {
                if !env
                    .store()
                    .has(&DataKey::State(StateDataKey::SettlementFinalized(
                        payment_id,
                    )))
                {
                    if let Some(s) = env
                        .store()
                        .get(&DataKey::Payment(PaymentKey::PendingSettlement(payment_id)))
                    {
                        result.push_back(s);
                    }
                }
            }
        }
        result
    }

    // ── Issue #127: Dunning automation aliases ────────────────────────────

    /// Alias for resolve_dunning — resets retry count and transitions back to Active.
    pub fn manually_resolve_dunning(
        env: Env,
        admin: Address,
        subscription_id: u64,
    ) -> Result<(), Error> {
        PaymentContract::resolve_dunning(env, admin, subscription_id)
    }

    /// Alias for set_dunning_config — updates the global DunningConfig.
    pub fn update_dunning_config(
        env: Env,
        admin: Address,
        config: DunningConfig,
    ) -> Result<(), Error> {
        PaymentContract::set_dunning_config(env, admin, config)
    }

    // ── Issue #118: Payment routing optimization ──────────────────────────

    /// Returns up to 3 candidate routes sorted by effective_cost (ascending).
    /// Routes are derived from stored conversion rates for the given token pair.
    pub fn get_optimal_route(
        env: Env,
        input_token: Address,
        output_token: Address,
        amount: i128,
    ) -> Vec<RouteOption> {
        let mut routes: Vec<RouteOption> = Vec::new(&env);

        // Direct route: input → output at 1:1 with no fee
        let direct = RouteOption {
            input_token: input_token.clone(),
            output_token: output_token.clone(),
            input_amount: amount,
            output_amount: amount,
            fee_bps: 0,
            effective_cost: 0,
        };
        routes.push_back(direct);

        // Fee-bearing route using configured fee (if any)
        let fee_config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        if let Some(fc) = fee_config {
            if fc.active && fc.fee_bps > 0 {
                let fee = (amount * fc.fee_bps as i128) / 10000;
                let route_with_fee = RouteOption {
                    input_token: input_token.clone(),
                    output_token: output_token.clone(),
                    input_amount: amount,
                    output_amount: amount - fee,
                    fee_bps: fc.fee_bps,
                    effective_cost: fee,
                };
                routes.push_back(route_with_fee);
            }
        }

        // Sort by effective_cost ascending (bubble sort, max 3 elements)
        let len = routes.len();
        for i in 0..len {
            for j in 0..(len.saturating_sub(i + 1)) {
                let a = routes.get(j).unwrap();
                let b = routes.get(j + 1).unwrap();
                if a.effective_cost > b.effective_cost {
                    routes.set(j, b);
                    routes.set(j + 1, a);
                }
            }
        }

        // Cap at 3
        let mut result: Vec<RouteOption> = Vec::new(&env);
        let cap = core::cmp::min(routes.len(), 3u32);
        for i in 0..cap {
            result.push_back(routes.get(i).unwrap());
        }
        result
    }

    /// Executes a payment using the provided route.
    /// Validates the route is still valid (fee_bps matches current config) before executing.
    pub fn execute_routed_payment(
        env: Env,
        customer: Address,
        merchant: Address,
        route: RouteOption,
        payment_id: u64,
    ) -> Result<(), Error> {
        customer.require_auth();

        // Validate route is still valid at execution time
        let fee_config: Option<FeeConfig> = env.store().get(&DataKey::Config(ConfigKey::FeeConfig));
        let current_fee_bps = fee_config
            .filter(|fc| fc.active)
            .map(|fc| fc.fee_bps)
            .unwrap_or(0);

        if route.fee_bps != current_fee_bps {
            return Err(Error::Feature(FeatureError::InvalidFeeConfig));
        }

        // Verify payment exists and belongs to customer
        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }
        if payment.amount != route.input_amount {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        // Execute the transfer
        let token_client = token::Client::new(&env, &route.input_token);
        let contract_address = env.current_contract_address();
        token_client.transfer_from(
            &contract_address,
            &customer,
            &merchant,
            &route.output_amount,
        );

        Ok(())
    }

    /// Tags a payment with up to 10 arbitrary tag hashes.
    ///
    /// Tags can be used for categorization, filtering, or accounting.
    /// Once set, tags cannot be overwritten; use `remove_payment_tag` first.
    ///
    /// # Arguments
    /// * `merchant` - The merchant who owns the payment (must authorize).
    /// * `payment_id` - The payment to tag.
    /// * `tags` - A vector of `BytesN<32>` tag hashes (max 10).
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not the merchant, too many tags,
    /// or tags have already been set on this payment.
    pub fn tag_payment(
        env: Env,
        merchant: Address,
        payment_id: u64,
        tags: Vec<BytesN<32>>,
    ) -> Result<(), Error> {
        merchant.require_auth();

        // Check if payment exists and merchant is authorized
        let payment = Self::get_payment(&env, payment_id);
        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Validate tag count (max 10)
        if tags.len() > 10 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }

        if env
            .store()
            .has(&DataKey::Payment(PaymentKey::Tag(payment_id)))
        {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        env.store()
            .set(&DataKey::Payment(PaymentKey::Tag(payment_id)), &tags);

        Ok(())
    }

    /// Returns all tags associated with a payment.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID.
    ///
    /// # Returns
    /// A vector of `BytesN<32>` tag hashes. Returns an empty vector if no tags exist.
    pub fn get_payment_tags(env: Env, payment_id: u64) -> Vec<BytesN<32>> {
        match env
            .store()
            .get::<Vec<BytesN<32>>>(&DataKey::Payment(PaymentKey::Tag(payment_id)))
        {
            Some(tags) => tags,
            None => Vec::new(&env),
        }
    }

    /// Removes a specific tag from a payment.
    ///
    /// # Arguments
    /// * `merchant` - The merchant who owns the payment (must authorize).
    /// * `payment_id` - The payment ID.
    /// * `tag` - The tag hash to remove.
    ///
    /// # Returns
    /// `Ok(())` on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not the merchant, no tags exist,
    /// or the specified tag is not found.
    pub fn remove_payment_tag(
        env: Env,
        merchant: Address,
        payment_id: u64,
        tag: BytesN<32>,
    ) -> Result<(), Error> {
        merchant.require_auth();

        // Check if payment exists and merchant is authorized
        let payment = Self::get_payment(&env, payment_id);
        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        let tags: Vec<BytesN<32>> = env
            .store()
            .get(&DataKey::Payment(PaymentKey::Tag(payment_id)))
            .ok_or(Error::Payment(PaymentError::NotFound))?;

        // Find and remove the tag
        let mut found = false;
        let mut new_tags = Vec::new(&env);
        for existing_tag in tags.iter() {
            if existing_tag != tag {
                new_tags.push_back(existing_tag);
            } else {
                found = true;
            }
        }

        if !found {
            return Err(Error::Payment(PaymentError::NotFound));
        }

        env.store()
            .set(&DataKey::Payment(PaymentKey::Tag(payment_id)), &new_tags);

        Ok(())
    }

    /// Attaches an invoice with line items to a payment.
    ///
    /// Validates that the sum of line item amounts plus tax equals the payment amount.
    /// Each payment can only have one invoice attached.
    ///
    /// # Arguments
    /// * `merchant` - The merchant who owns the payment (must authorize).
    /// * `payment_id` - The payment to attach the invoice to.
    /// * `items` - Vector of `LineItem` with description, quantity, unit_price, and amount.
    /// * `tax` - Total tax amount.
    ///
    /// # Returns
    /// The invoice ID on success.
    ///
    /// # Errors
    /// Returns an error if the caller is not the merchant, an invoice already exists,
    /// line items are invalid, or the total does not match the payment amount.
    pub fn attach_invoice(
        env: Env,
        merchant: Address,
        payment_id: u64,
        items: Vec<LineItem>,
        tax: i128,
    ) -> Result<u64, Error> {
        merchant.require_auth();

        // Check if payment exists and merchant is authorized
        let payment = Self::get_payment(&env, payment_id);
        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }

        // Check if invoice already attached
        if env
            .store()
            .has(&DataKey::Payment(PaymentKey::Invoice(payment_id)))
        {
            return Err(Error::Payment(PaymentError::AlreadyProcessed));
        }

        // Validate line items and calculate subtotal
        let mut subtotal: i128 = 0;
        for item in items.iter() {
            if item.quantity == 0 || item.unit_price <= 0 || item.amount <= 0 {
                return Err(Error::Payment(PaymentError::InvalidLineItem));
            }
            subtotal = subtotal
                .checked_add(item.amount)
                .ok_or(Error::Basic(BasicError::InvalidAmount))?;
        }

        // Verify total
        let total = subtotal
            .checked_add(tax)
            .ok_or(Error::Basic(BasicError::InvalidAmount))?;
        if total != payment.amount {
            return Err(Error::Payment(PaymentError::RefundExceedsPayment));
        }

        // Get next invoice ID
        let invoice_id: u64 = env
            .store()
            .get::<u64>(&DataKey::Payment(PaymentKey::InvoiceCounter))
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(Error::Basic(BasicError::InvalidAmount))?;

        // Create and store invoice
        let invoice = PaymentInvoice {
            invoice_id,
            payment_id,
            items,
            subtotal,
            tax,
            total,
            issued_at: env.ledger().timestamp(),
        };

        env.store()
            .set(&DataKey::Payment(PaymentKey::Invoice(payment_id)), &invoice);
        env.store()
            .set(&DataKey::Payment(PaymentKey::InvoiceCounter), &invoice_id);
        env.store().set(
            &DataKey::Payment(PaymentKey::InvoicePaymentId(invoice_id)),
            &payment_id,
        );

        Ok(invoice_id)
    }

    /// Returns an invoice by its invoice ID.
    ///
    /// # Arguments
    /// * `invoice_id` - The invoice ID.
    ///
    /// # Returns
    /// `Some(PaymentInvoice)` if the invoice exists, `None` otherwise.
    pub fn get_invoice(env: Env, invoice_id: u64) -> Option<PaymentInvoice> {
        let payment_id: u64 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::InvoicePaymentId(invoice_id)))?;
        env.store()
            .get(&DataKey::Payment(PaymentKey::Invoice(payment_id)))
    }

    /// Returns the invoice attached to a specific payment.
    ///
    /// # Arguments
    /// * `payment_id` - The payment ID.
    ///
    /// # Returns
    /// `Some(PaymentInvoice)` if an invoice is attached, `None` otherwise.
    pub fn get_payment_invoice(env: Env, payment_id: u64) -> Option<PaymentInvoice> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::Invoice(payment_id)))
    }

    /// Verifies that an invoice's stored total matches a recalculation of its line items.
    ///
    /// Useful for detecting tampering or data corruption.
    ///
    /// # Arguments
    /// * `invoice_id` - The invoice ID.
    ///
    /// # Returns
    /// `true` if the recalculation matches the stored total, `false` if
    /// the invoice is not found or the totals do not match.
    pub fn verify_invoice_total(env: Env, invoice_id: u64) -> bool {
        if let Some(invoice) = Self::get_invoice(env, invoice_id) {
            let mut calculated_subtotal: i128 = 0;
            for item in invoice.items.iter() {
                calculated_subtotal = calculated_subtotal.saturating_add(item.amount);
            }
            let calculated_total = calculated_subtotal.saturating_add(invoice.tax);
            calculated_total == invoice.total
        } else {
            false
        }
    }

    fn validate_bps(bps: u32) -> Result<(), Error> {
        if !(1..=10000).contains(&bps) {
            return Err(Error::Basic(BasicError::InvalidBps));
        };

        Ok(())
    }

    // ── Issue #671: Query payments by status with pagination ──────────────

    const STATUS_QUERY_LIMIT_CAP: u64 = 100;

    /// Returns a paginated list of payments made by a customer, filtered by status.
    ///
    /// Scans the customer's payment list in creation order and collects only entries
    /// whose status matches `status`. `offset` skips that many matching results;
    /// `limit` is capped at 100.
    ///
    /// # Arguments
    /// * `customer` - The customer address to query
    /// * `status` - The desired payment status
    /// * `limit` - Maximum results to return (capped at 100)
    /// * `offset` - Number of matching results to skip
    pub fn get_customer_payments_by_status(
        env: Env,
        customer: Address,
        status: PaymentStatus,
        limit: u64,
        offset: u64,
    ) -> Vec<Payment> {
        let effective_limit = limit.min(Self::STATUS_QUERY_LIMIT_CAP);
        let total_count: u64 = env
            .store()
            .get(&DataKey::Customer(CustomerDataKey::PaymentCount(
                customer.clone(),
            )))
            .unwrap_or(0);

        let mut results = Vec::new(&env);
        let mut matched: u64 = 0;

        for i in 0..total_count {
            if results.len() as u64 >= effective_limit {
                break;
            }
            if let Some(payment_id) =
                env.store()
                    .get::<u64>(&DataKey::Customer(CustomerDataKey::Payments(
                        customer.clone(),
                        i,
                    )))
            {
                if let Some(payment) = env
                    .store()
                    .get::<Payment>(&DataKey::Payment(PaymentKey::Data(payment_id)))
                {
                    if payment.status == status {
                        if matched >= offset {
                            results.push_back(payment);
                        }
                        matched += 1;
                    }
                }
            }
        }

        results
    }

    /// Returns a paginated list of payments received by a merchant, filtered by status.
    ///
    /// Scans the merchant's payment list in creation order. `limit` is capped at 100.
    ///
    /// # Arguments
    /// * `merchant` - The merchant address to query
    /// * `status` - The desired payment status
    /// * `limit` - Maximum results to return (capped at 100)
    /// * `offset` - Number of matching results to skip
    pub fn get_merchant_payments_by_status(
        env: Env,
        merchant: Address,
        status: PaymentStatus,
        limit: u64,
        offset: u64,
    ) -> Vec<Payment> {
        let effective_limit = limit.min(Self::STATUS_QUERY_LIMIT_CAP);
        let total_count: u64 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::PaymentCount(
                merchant.clone(),
            )))
            .unwrap_or(0);

        let mut results = Vec::new(&env);
        let mut matched: u64 = 0;

        for i in 0..total_count {
            if results.len() as u64 >= effective_limit {
                break;
            }
            if let Some(payment_id) =
                env.store()
                    .get::<u64>(&DataKey::Merchant(MerchantDataKey::Payments(
                        merchant.clone(),
                        i,
                    )))
            {
                if let Some(payment) = env
                    .store()
                    .get::<Payment>(&DataKey::Payment(PaymentKey::Data(payment_id)))
                {
                    if payment.status == status {
                        if matched >= offset {
                            results.push_back(payment);
                        }
                        matched += 1;
                    }
                }
            }
        }

        results
    }

    // ── Issue #672: Per-merchant default payment expiry ───────────────────

    /// Set the default expiry duration (in seconds) for a merchant's payments.
    ///
    /// When `create_payment` is called with `expiration_duration == 0`, the merchant's
    /// default (if set) is applied automatically.
    ///
    /// # Arguments
    /// * `merchant` - The merchant setting the default (must authorize)
    /// * `seconds` - Default expiry in seconds; 0 clears the default
    pub fn set_default_payment_expiry(
        env: Env,
        merchant: Address,
        seconds: u64,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_default_payment_expiry")?;
        merchant.require_auth();

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::DefaultPaymentExpiry(merchant.clone())),
            &seconds,
        );

        (MerchantDefaultExpirySet { merchant, seconds }).publish(&env);

        Ok(())
    }

    /// Returns the configured default expiry (in seconds) for a merchant, or 0 if none.
    pub fn get_default_payment_expiry(env: Env, merchant: Address) -> u64 {
        env.store()
            .get(&DataKey::Merchant(MerchantDataKey::DefaultPaymentExpiry(
                merchant,
            )))
            .unwrap_or(0)
    }

    // ── Issue #673: Installment due dates and late fees ───────────────────

    /// Attach an installment schedule to an existing Pending payment.
    ///
    /// The sum of all `entry.amount` values must equal `payment.amount`. Each entry carries
    /// a `due_at` Unix timestamp. Only the payment's merchant may call this, and only while
    /// the payment is Pending and no schedule has been set yet.
    ///
    /// # Arguments
    /// * `merchant` - The merchant that created the payment (must authorize)
    /// * `payment_id` - ID of the target payment
    /// * `entries` - Ordered list of `(due_at, amount)` installment entries
    /// * `late_fee_flat` - Flat late fee in token base units (0 = none)
    /// * `late_fee_bps` - Late fee as basis points of installment amount (0 = none)
    pub fn set_installment_schedule(
        env: Env,
        merchant: Address,
        payment_id: u64,
        entries: Vec<InstallmentEntry>,
        late_fee_flat: i128,
        late_fee_bps: u32,
    ) -> Result<(), Error> {
        Self::require_not_paused(&env, "set_installment_schedule")?;
        merchant.require_auth();

        let payment = PaymentContract::get_payment(&env, payment_id);
        if payment.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if payment.status != PaymentStatus::Pending {
            return Err(Error::Payment(PaymentError::InvalidStatus));
        }

        if env
            .store()
            .has(&DataKey::Payment(PaymentKey::InstallmentSchedule(
                payment_id,
            )))
        {
            return Err(Error::Payment(PaymentError::InstallmentScheduleAlreadySet));
        }

        // Validate total matches payment amount
        let mut total: i128 = 0;
        for entry in entries.iter() {
            total = total.saturating_add(entry.amount);
        }
        if total != payment.amount {
            return Err(Error::Payment(
                PaymentError::InstallmentScheduleTotalMismatch,
            ));
        }

        let installment_count = entries.len();
        let schedule = InstallmentScheduleData {
            payment_id,
            entries,
            late_fee_flat,
            late_fee_bps,
        };

        env.store().set(
            &DataKey::Payment(PaymentKey::InstallmentSchedule(payment_id)),
            &schedule,
        );

        (InstallmentScheduleSet {
            payment_id,
            installment_count,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns the installment schedule attached to a payment, or None if none is set.
    pub fn get_installment_schedule(env: Env, payment_id: u64) -> Option<InstallmentScheduleData> {
        env.store()
            .get(&DataKey::Payment(PaymentKey::InstallmentSchedule(
                payment_id,
            )))
    }

    /// Check whether any installment in the schedule is overdue and emit `InstallmentOverdue`
    /// for each one that is past its due date and not yet paid.
    ///
    /// This is a pure-read function that does not mutate state; callers drive it to discover
    /// which installments need attention. Late fees are calculated for reporting but not
    /// deducted here — they are applied on the next `pay_installment` call (off-chain
    /// integration should pass the extra amount).
    ///
    /// # Arguments
    /// * `payment_id` - The payment to check
    ///
    /// # Returns
    /// The number of overdue installments detected.
    pub fn check_installment_overdue(env: Env, payment_id: u64) -> u32 {
        let schedule: InstallmentScheduleData =
            match env
                .store()
                .get(&DataKey::Payment(PaymentKey::InstallmentSchedule(
                    payment_id,
                ))) {
                Some(s) => s,
                None => return 0,
            };

        let now = env.ledger().timestamp();
        let mut count: u32 = 0;

        for (idx, entry) in schedule.entries.iter().enumerate() {
            if !entry.paid && now > entry.due_at {
                let late_fee = if schedule.late_fee_bps > 0 {
                    (entry.amount * schedule.late_fee_bps as i128) / 10_000
                } else {
                    schedule.late_fee_flat
                };

                (InstallmentOverdue {
                    payment_id,
                    installment_index: idx as u32,
                    due_at: entry.due_at,
                    amount: entry.amount,
                    late_fee,
                    checked_at: now,
                })
                .publish(&env);

                count += 1;
            }
        }

        count
    }

    // ── Issue #674: Notification hooks for payment lifecycle events ───────

    const MAX_PAYMENT_HOOKS_PER_EVENT: u32 = 10;

    fn validate_payment_hook_subscriber(env: &Env, subscriber: &Address) -> Result<(), Error> {
        match env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
            subscriber,
            &Symbol::new(env, "ping"),
            ().into_val(env),
        ) {
            Ok(Ok(_)) => Ok(()),
            _ => Err(Error::Payment(PaymentError::InvalidHookAddress)),
        }
    }

    /// Register a notification hook for specific payment lifecycle events.
    ///
    /// The subscriber contract must expose a `ping()` function (reachability check) and
    /// an `on_payment_event(event_type: PaymentEventType, payment_id: u64)` entry point.
    /// A panicking subscriber never reverts the payment transaction.
    ///
    /// # Arguments
    /// * `subscriber` - The contract to notify (must authorize)
    /// * `events` - List of `PaymentEventType` values to subscribe to
    ///
    /// # Returns
    /// The new hook ID.
    pub fn register_payment_hook(
        env: Env,
        subscriber: Address,
        events: Vec<PaymentEventType>,
    ) -> Result<u64, Error> {
        subscriber.require_auth();

        if events.is_empty() {
            return Err(Error::Payment(PaymentError::NoEventsSpecified));
        }

        Self::validate_payment_hook_subscriber(&env, &subscriber)?;

        // Enforce per-event cap
        for event_type in events.iter() {
            let count: u32 = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::HooksByEventCount(
                    event_type.clone(),
                )))
                .unwrap_or(0);

            if count >= Self::MAX_PAYMENT_HOOKS_PER_EVENT {
                return Err(Error::Payment(PaymentError::MaxHooksPerEventReached));
            }
        }

        let hook_id: u64 = env
            .store()
            .get(&DataKey::Payment(PaymentKey::NotificationHookCounter))
            .unwrap_or(0)
            + 1;

        env.store().set(
            &DataKey::Payment(PaymentKey::NotificationHookCounter),
            &hook_id,
        );

        let hook = PaymentNotificationHook {
            hook_id,
            subscriber: subscriber.clone(),
            events: events.clone(),
            active: true,
        };

        env.store().set(
            &DataKey::Payment(PaymentKey::NotificationHook(hook_id)),
            &hook,
        );

        // Index by event type
        for event_type in events.iter() {
            let count: u32 = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::HooksByEventCount(
                    event_type.clone(),
                )))
                .unwrap_or(0);

            env.store().set(
                &DataKey::Merchant(MerchantDataKey::HooksByEvent(
                    event_type.clone(),
                    count as u64,
                )),
                &hook_id,
            );

            env.store().set(
                &DataKey::Merchant(MerchantDataKey::HooksByEventCount(event_type.clone())),
                &(count + 1),
            );
        }

        // Index by subscriber
        let sub_count: u32 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::SubscriberHookCount(
                subscriber.clone(),
            )))
            .unwrap_or(0);

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::SubscriberHooks(
                subscriber.clone(),
                sub_count as u64,
            )),
            &hook_id,
        );

        env.store().set(
            &DataKey::Merchant(MerchantDataKey::SubscriberHookCount(subscriber.clone())),
            &(sub_count + 1),
        );

        (PaymentHookRegistered {
            hook_id,
            subscriber,
            event_count: events.len(),
        })
        .publish(&env);

        Ok(hook_id)
    }

    /// Deregister a previously registered payment hook.
    ///
    /// Only the original subscriber may deregister their hook.
    pub fn deregister_payment_hook(
        env: Env,
        subscriber: Address,
        hook_id: u64,
    ) -> Result<(), Error> {
        subscriber.require_auth();

        let hook: PaymentNotificationHook = env
            .store()
            .get(&DataKey::Payment(PaymentKey::NotificationHook(hook_id)))
            .ok_or(Error::Payment(PaymentError::HookNotFound))?;

        if hook.subscriber != subscriber {
            return Err(Error::Payment(PaymentError::HookNotOwnedBySubscriber));
        }

        let mut updated = hook.clone();
        updated.active = false;

        env.store().set(
            &DataKey::Payment(PaymentKey::NotificationHook(hook_id)),
            &updated,
        );

        // Decrement per-event counters
        for event_type in hook.events.iter() {
            let count: u32 = env
                .store()
                .get(&DataKey::Merchant(MerchantDataKey::HooksByEventCount(
                    event_type.clone(),
                )))
                .unwrap_or(0);
            if count > 0 {
                env.store().set(
                    &DataKey::Merchant(MerchantDataKey::HooksByEventCount(event_type.clone())),
                    &(count - 1),
                );
            }
        }

        // Decrement subscriber counter
        let sub_count: u32 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::SubscriberHookCount(
                subscriber.clone(),
            )))
            .unwrap_or(0);
        if sub_count > 0 {
            env.store().set(
                &DataKey::Merchant(MerchantDataKey::SubscriberHookCount(subscriber.clone())),
                &(sub_count - 1),
            );
        }

        (PaymentHookDeregistered {
            hook_id,
            subscriber,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns all active hooks registered for a specific payment event type.
    pub fn get_payment_hooks(
        env: Env,
        event_type: PaymentEventType,
    ) -> Vec<PaymentNotificationHook> {
        let mut hooks = Vec::new(&env);

        let count: u32 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::HooksByEventCount(
                event_type.clone(),
            )))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) =
                env.store()
                    .get::<u64>(&DataKey::Merchant(MerchantDataKey::HooksByEvent(
                        event_type.clone(),
                        i as u64,
                    )))
            {
                if let Some(hook) = env
                    .store()
                    .get::<PaymentNotificationHook>(&DataKey::Payment(
                        PaymentKey::NotificationHook(hook_id),
                    ))
                {
                    if hook.active {
                        hooks.push_back(hook);
                    }
                }
            }
        }

        hooks
    }

    fn invoke_payment_hooks(env: &Env, event_type: PaymentEventType, payment_id: u64) {
        let count: u32 = env
            .store()
            .get(&DataKey::Merchant(MerchantDataKey::HooksByEventCount(
                event_type.clone(),
            )))
            .unwrap_or(0);

        for i in 0..count {
            if let Some(hook_id) =
                env.store()
                    .get::<u64>(&DataKey::Merchant(MerchantDataKey::HooksByEvent(
                        event_type.clone(),
                        i as u64,
                    )))
            {
                if let Some(hook) = env
                    .store()
                    .get::<PaymentNotificationHook>(&DataKey::Payment(
                        PaymentKey::NotificationHook(hook_id),
                    ))
                {
                    if hook.active && hook.events.contains(&event_type) {
                        let result = env.try_invoke_contract::<(), soroban_sdk::InvokeError>(
                            &hook.subscriber,
                            &Symbol::new(env, "on_payment_event"),
                            (event_type.clone(), payment_id).into_val(env),
                        );

                        if result.is_err() {
                            (PaymentHookInvocationFailed {
                                hook_id: hook.hook_id,
                                subscriber: hook.subscriber.clone(),
                                event_type: event_type.clone(),
                                payment_id,
                            })
                            .publish(env);
                        }
                    }
                }
            }
        }
    }

    // ── Issue #756: Pull-payment mandates ────────────────────────────────

    /// Creates a mandate that lets `merchant` pull variable amounts from
    /// `customer` without a signature per charge.
    ///
    /// Charges are pulled with `transfer_from`, so the customer must also
    /// `approve` this contract on `token` for at least the amount the merchant
    /// will charge. Periods are aligned to the mandate's creation time.
    ///
    /// # Arguments
    /// * `customer` - The payer (must authorize)
    /// * `merchant` - The merchant allowed to charge the mandate
    /// * `token` - The token charges are made in
    /// * `max_per_charge` - Upper bound on a single charge (`> 0`)
    /// * `max_total` - Upper bound on the sum of all charges (`> 0`)
    /// * `period_seconds` - Length of a billing period (`> 0`)
    /// * `max_per_period` - Upper bound on the sum of charges in one period (`> 0`)
    /// * `expires_at` - Ledger timestamp from which the mandate can no longer be charged
    ///
    /// # Returns
    /// `Ok(mandate_id)` on success.
    ///
    /// # Errors
    /// - `SubscriptionError::InvalidMandate` if a cap or `period_seconds` is not
    ///   positive, `expires_at` is not in the future, or `customer == merchant`.
    /// - `PaymentError::TokenNotAllowed` if `token` is not on the allowlist.
    /// - The usual pause and merchant registry errors.
    pub fn create_mandate(
        env: Env,
        customer: Address,
        merchant: Address,
        token: Address,
        max_per_charge: i128,
        max_total: i128,
        period_seconds: u64,
        max_per_period: i128,
        expires_at: u64,
    ) -> Result<u64, Error> {
        Self::require_not_paused(&env, "create_mandate")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        Self::require_registered_merchant(&env, &merchant)?;
        customer.require_auth();

        let now = env.ledger().timestamp();
        if max_per_charge <= 0
            || max_total <= 0
            || max_per_period <= 0
            || period_seconds == 0
            || expires_at <= now
            || customer == merchant
        {
            return Err(Error::Subscription(SubscriptionError::InvalidMandate));
        }
        if !PaymentContract::is_token_allowed(&env, &token) {
            return Err(Error::Payment(PaymentError::TokenNotAllowed));
        }

        let counter_key = DataKey::Subscription(SubscriptionKey::MandateCounter);
        let mandate_id: u64 = env.store().get(&counter_key).unwrap_or(0) + 1;
        env.store().set(&counter_key, &mandate_id);

        let mandate = Mandate {
            mandate_id,
            customer: customer.clone(),
            merchant: merchant.clone(),
            token: token.clone(),
            max_per_charge,
            max_total,
            period_seconds,
            max_per_period,
            expires_at,
            created_at: now,
            total_charged: 0,
            period_start: now,
            period_charged: 0,
            charge_count: 0,
            revoked: false,
        };
        env.store().set(
            &DataKey::Subscription(SubscriptionKey::Mandate(mandate_id)),
            &mandate,
        );

        (MandateCreated {
            mandate_id,
            customer,
            merchant,
            token,
            max_per_charge,
            max_total,
            period_seconds,
            max_per_period,
            expires_at,
        })
        .publish(&env);

        Ok(mandate_id)
    }

    /// Charges `amount` against a mandate, pulling it from the customer to the
    /// merchant. Every cap is checked before any funds move.
    ///
    /// When the ledger time has passed the end of the current period, the
    /// period counter resets and the period start advances to the latest
    /// period boundary (aligned to the mandate's creation time).
    ///
    /// # Arguments
    /// * `merchant` - The mandate's merchant (must authorize)
    /// * `mandate_id` - The mandate to charge
    /// * `amount` - The amount to charge (`> 0`)
    /// * `memo` - A description of the charge, at most `MAX_MANDATE_MEMO_SIZE` bytes
    ///
    /// # Returns
    /// `Ok(total_charged)`: the mandate's lifetime total after this charge.
    ///
    /// # Errors
    /// - `SubscriptionError::MandateNotFound` if the mandate does not exist.
    /// - `BasicError::Unauthorized` if `merchant` is not the mandate's merchant.
    /// - `SubscriptionError::MandateRevoked` / `MandateExpired` if it can no longer be charged.
    /// - `BasicError::InvalidAmount` if `amount` is not positive.
    /// - `BasicError::NotesTooLarge` if `memo` is longer than `MAX_MANDATE_MEMO_SIZE`.
    /// - `SubscriptionError::MandatePerChargeExceeded`, `MandateTotalExceeded` or
    ///   `MandatePeriodCapExceeded` if the charge breaks a cap.
    /// - `FeatureError::SpendLimitExceeded` if it breaks the customer's spend limit.
    /// - `PaymentError::TransferFailed` if the pull fails (e.g. insufficient allowance or balance).
    pub fn charge_mandate(
        env: Env,
        merchant: Address,
        mandate_id: u64,
        amount: i128,
        memo: String,
    ) -> Result<i128, Error> {
        Self::require_not_paused(&env, "charge_mandate")?;
        Self::require_merchant_not_paused(&env, &merchant)?;
        merchant.require_auth();

        let key = DataKey::Subscription(SubscriptionKey::Mandate(mandate_id));
        let mut mandate: Mandate = env
            .store()
            .get(&key)
            .ok_or(Error::Subscription(SubscriptionError::MandateNotFound))?;
        if mandate.merchant != merchant {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if mandate.revoked {
            return Err(Error::Subscription(SubscriptionError::MandateRevoked));
        }
        let now = env.ledger().timestamp();
        if now >= mandate.expires_at {
            return Err(Error::Subscription(SubscriptionError::MandateExpired));
        }
        if amount <= 0 {
            return Err(Error::Basic(BasicError::InvalidAmount));
        }
        if memo.len() > MAX_MANDATE_MEMO_SIZE {
            return Err(Error::Basic(BasicError::NotesTooLarge));
        }
        if amount > mandate.max_per_charge {
            return Err(Error::Subscription(
                SubscriptionError::MandatePerChargeExceeded,
            ));
        }
        let total_charged = mandate
            .total_charged
            .checked_add(amount)
            .filter(|total| *total <= mandate.max_total)
            .ok_or(Error::Subscription(SubscriptionError::MandateTotalExceeded))?;

        let elapsed = now - mandate.period_start;
        if elapsed >= mandate.period_seconds {
            mandate.period_start += elapsed - elapsed % mandate.period_seconds;
            mandate.period_charged = 0;
        }
        let period_charged = mandate
            .period_charged
            .checked_add(amount)
            .filter(|charged| *charged <= mandate.max_per_period)
            .ok_or(Error::Subscription(
                SubscriptionError::MandatePeriodCapExceeded,
            ))?;

        if PaymentContract::check_and_update_spend_limit(&env, &mandate.customer, amount).is_err() {
            return Err(Error::Feature(FeatureError::SpendLimitExceeded));
        }

        let transferred = token::Client::new(&env, &mandate.token).try_transfer_from(
            &env.current_contract_address(),
            &mandate.customer,
            &merchant,
            &amount,
        );
        if !matches!(transferred, Ok(Ok(()))) {
            return Err(Error::Payment(PaymentError::TransferFailed));
        }

        mandate.total_charged = total_charged;
        mandate.period_charged = period_charged;
        mandate.charge_count += 1;
        env.store().set(&key, &mandate);

        (MandateCharged {
            mandate_id,
            customer: mandate.customer,
            merchant,
            amount,
            memo,
            total_charged,
            period_charged,
        })
        .publish(&env);

        Ok(total_charged)
    }

    /// Revokes a mandate so it can no longer be charged. Charges already made
    /// are not affected.
    ///
    /// # Arguments
    /// * `customer` - The mandate's customer (must authorize)
    /// * `mandate_id` - The mandate to revoke
    ///
    /// # Errors
    /// - `SubscriptionError::MandateNotFound` if the mandate does not exist.
    /// - `BasicError::Unauthorized` if `customer` is not the mandate's customer.
    /// - `SubscriptionError::MandateRevoked` if it is already revoked.
    pub fn revoke_mandate(env: Env, customer: Address, mandate_id: u64) -> Result<(), Error> {
        customer.require_auth();

        let key = DataKey::Subscription(SubscriptionKey::Mandate(mandate_id));
        let mut mandate: Mandate = env
            .store()
            .get(&key)
            .ok_or(Error::Subscription(SubscriptionError::MandateNotFound))?;
        if mandate.customer != customer {
            return Err(Error::Basic(BasicError::Unauthorized));
        }
        if mandate.revoked {
            return Err(Error::Subscription(SubscriptionError::MandateRevoked));
        }

        mandate.revoked = true;
        env.store().set(&key, &mandate);

        (MandateRevoked {
            mandate_id,
            customer,
            merchant: mandate.merchant,
        })
        .publish(&env);

        Ok(())
    }

    /// Returns a mandate by ID, or `None` if it does not exist.
    pub fn get_mandate(env: Env, mandate_id: u64) -> Option<Mandate> {
        env.store()
            .get(&DataKey::Subscription(SubscriptionKey::Mandate(mandate_id)))
    }
}

mod test;

#[cfg(test)]
mod test_analytics;

#[cfg(test)]
mod test_issues_904_905_906;

#[cfg(test)]
mod test_payment_link_tokens;

#[cfg(test)]
mod test_issues_678_679_680_681;

#[cfg(test)]
mod test_trial;

mod test_issue_113_115_119_120;
#[cfg(test)]
mod test_metadata;

#[cfg(test)]
mod test_payment_channel;

#[cfg(test)]
mod test_cross_contract_escrow_verification;

#[cfg(test)]
mod test_metered_billing;

#[cfg(test)]
mod test_installment_refund;

#[cfg(test)]
mod test_installment_schedule;

mod test_fee_sweep;
#[cfg(test)]
mod test_split_payment;

#[cfg(test)]
mod test_spend_limits;

#[cfg(test)]
mod test_subscription_groups;

#[cfg(test)]
mod test_subscriptions_due;

#[cfg(test)]
mod test_subscription_spend;

#[cfg(test)]
mod test_finality_delay;

#[cfg(test)]
mod test_fee_rebate;

#[cfg(test)]
mod test_payment_forward;

#[cfg(test)]
mod test_referral_commission;

#[cfg(test)]
mod test_merchant_fee_override;

#[cfg(test)]
mod test_token_fee_bps;

#[cfg(test)]
mod test_scheduled_payment;

#[cfg(test)]
mod schema_version_test;

#[cfg(test)]
mod test_glossary;

#[cfg(test)]
mod test_routed_payment;

#[cfg(test)]
mod test_skip_tip_status_history;

#[cfg(test)]
mod test_storage_tiers;

#[cfg(test)]
mod test_payment_request;

#[cfg(test)]
mod test_partial_payment_request;

#[cfg(test)]
mod test_seat_bounds;
#[cfg(test)]
mod test_subscription_credit;

#[cfg(test)]
mod test_scheduled_quantity;

#[cfg(test)]
mod test_payment_series;

#[cfg(test)]
mod test_quantity_quote;

#[cfg(test)]
mod test_seat_tiers;

#[cfg(test)]
mod test_merchant_registry;

#[cfg(test)]
mod test_loyalty_tiers;

#[cfg(test)]
mod test_merchant_payout_hold;

#[cfg(test)]
mod test_merchant_payout_split;

#[cfg(test)]
mod test_merchant_payout_threshold;

#[cfg(test)]
mod test_mandates;

#[cfg(test)]
mod test_refund_sync;

#[cfg(test)]
mod test_dunning;

#[cfg(test)]
mod test_renewal_ceiling;

#[cfg(test)]
mod test_merchant_mrr;
