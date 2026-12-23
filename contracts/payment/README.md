# Payment Contract

Part of the [FacilPay smart contracts](../../README.md) suite on Stellar/Soroban.

## Purpose

The payment contract is the core of the FacilPay platform. It handles the full lifecycle of a payment: creation, completion, refunding, expiry, and cancellation. It also provides a rich set of optional features that can be composed on top of basic payments:

- **Escrowed payments** — funds held in an external escrow contract until released or disputed
- **Scheduled payments** — payments deferred to a future ledger timestamp
- **Installment (partial) payments** — split a single payment into multiple installments
- **Conditional payments** — payments that execute only when an on-chain condition is met
- **Subscriptions** — fixed-interval recurring payments with dunning, trials, pause/resume, and proration
- **Metered billing** — usage-based subscriptions billed per reported unit
- **Payment channels** — off-chain micro-payments settled on-chain in a single transaction
- **Split payments** — distribute a payment to multiple recipients by share percentage
- **Payment forwarding** — automatically forward a portion of a payment to a third address
- **Referral commissions** — pay a referrer a share of the merchant's proceeds for customers they bring in
- **Batch payments** — create or complete many payments in one call
- **Multi-sig governance** — require multiple admin approvals for large or sensitive actions
- **Fee management** — tiered fees, fee waivers, rebate programmes, and platform fee sweeping
- **Analytics** — per-merchant, per-customer, and platform-wide payment analytics
- **Rate limiting & fraud controls** — address flagging, spend limits, and volume caps
- **Loyalty points** — accumulate and redeem customer loyalty balances

---

## Public Functions

### Lifecycle

| Function                                | Description                                                                             |
| --------------------------------------- | --------------------------------------------------------------------------------------- |
| `initialize(admin)`                     | Deploy and configure the contract with an initial admin and default multi-sig settings. |
| `get_schema_version()`                  | Return the current storage schema version number.                                       |
| `migrate_schema(admin, target_version)` | Migrate contract storage to a newer schema version.                                     |

New deployments start at schema version `2` (see [Storage Layout](#storage-layout-issue-648)); deployments that predate schema tracking report `1`.

### Storage Layout (Issue #648)

Instance storage is a single ledger entry that is loaded in full on every call and has a hard size limit, so the payment contract keeps only small, bounded, contract-global state there. Everything that grows with usage lives in persistent storage, one ledger entry per key.

| Tier | Keys |
| --- | --- |
| Instance | All `ConfigKey` values (admin, multi-sig config, fee config, pause state, allowed tokens, schema version, …); global counters (`PaymentKey::Counter`, `RequestCounter`, `NotificationHookCounter`, `LargePaymentCounter`, `AccumulatedFees`, `SubscriptionKey::Counter` / `MeteredCounter` / `GroupCounter`, `FeatureKey::PaymentChannelCounter` / `SweepCounter`, `StateDataKey::PauseHistoryCount` / `ScheduledPaymentCounter` / `PaymentSeriesCounter`); platform `PaymentAnalytics`; `SweepRecipient`; per-currency `ConversionRate` / `OracleRateConfig`; per-level `VerificationTierLimit`; per-event-type `HooksByEventCount` |
| Persistent | Every other key: payment, subscription, request, channel, split, proposal and schedule records; all per-customer and per-merchant data and indexes; tags, invoices and `InvoiceCounter` |

`DataKey::is_instance()` in [src/lib.rs](src/lib.rs) is the single source of truth. All contract code goes through the `env.store()` accessor, which routes each key to its tier, so call sites never name the storage type.

**TTL.** Persistent entries are extended whenever they are read (if present) or written: once an entry's TTL falls below `PERSISTENT_TTL_THRESHOLD` (30 days of ledgers) it is extended to `PERSISTENT_TTL_EXTEND_TO` (90 days of ledgers). Records that are not touched for longer than that are archived by the network and must be restored before use.

**Migration.** Schema v2 ships before mainnet, so there is no deployed v1 data to move. A v1 deployment that already holds records in instance storage is **not** migrated automatically: after upgrading its code, those records would no longer be found. Such a deployment must be redeployed rather than upgraded in place.

### Core Payments

| Function                                                                                     | Description                                                                                                                                                  |
| -------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `create_payment(customer, merchant, amount, token, currency, expiration_duration, metadata)` | Customer initiates a payment; tokens are transferred from the customer to the contract and the payment is stored as `Pending`. Returns the new `payment_id`. When `expiration_duration == 0` and the merchant has set a default expiry via `set_default_payment_expiry`, that default is used automatically. |
| `create_payment_for(payer, beneficiary, merchant, amount, token, currency, expiration_duration, metadata)` | **(Issue #771)** A third party pays on behalf of a customer. Only the `payer` authorizes the call; the payment is attributed to the `beneficiary` in analytics and every refund or expiry return is sent back to the `payer`. Returns the new `payment_id`. |
| `complete_payment(admin, payment_id)`                                                        | Admin releases a `Pending` payment to the merchant. For amounts above the configured large-payment threshold a multi-sig proposal is auto-created instead.   |
| `refund_payment(admin, payment_id)`                                                          | Admin refunds a `Pending` payment, marking it `Refunded` and returning any installments already collected via `pay_installment` to the customer.             |
| `partial_refund(admin, payment_id, refund_amount)`                                           | Admin issues a partial refund on a `Completed` payment, returning only `refund_amount` to the customer.                                                      |
| `cancel_payment(caller, payment_id)`                                                         | Customer or merchant cancels a `Pending` payment, marking it `Cancelled` and returning any installments already collected via `pay_installment`.             |
| `get_payment(payment_id)`                                                                    | Retrieve the full `Payment` record by ID. Panics if not found.                                                                                               |
| `check_payment_customer(payment_id, customer)`                                               | Returns `true` if the payment exists, belongs to `customer`, and is `Completed` (used for cross-contract verification).                                      |
| `expire_payment(payment_id)`                                                                 | Anyone can call this once a payment is past its expiration timestamp; tokens are returned to the customer.                                                   |
| `is_payment_expired(payment_id)`                                                             | Returns `true` if the payment's expiration timestamp has passed.                                                                                             |
| `update_payment_notes(admin, payment_id, notes)`                                             | Admin updates free-text notes on a payment.                                                                                                                  |

### Third-Party Payer (Issue #771)

Parents, employers or sponsors can pay for another customer's purchase. `create_payment_for`
separates the two roles:

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `create_payment_for` | `payer: Address`, `beneficiary: Address`, `merchant: Address`, `amount: i128`, `token: Address`, `currency: Currency`, `expiration_duration: u64`, `metadata: String` | `Result<u64, Error>` — the new `payment_id` | `payer` (the beneficiary never has to sign) |

- **Attribution.** The payment's `customer` is the `beneficiary`. Every customer-facing index and
  analytic — payment history, volume, loyalty points, top merchants — is attributed to the
  beneficiary, so the merchant's books still show the purchase as the customer's.
- **Funding.** The payment's `payer` is the address whose funds are used: the merchant's proceeds
  and the platform fee are drawn from the payer when the payment settles.
- **Refunds.** `refund_payment`, `partial_refund`, `refund_completed_payment`, `cancel_payment` and
  `expire_payment` all send the money back to the **payer**, not to the beneficiary. The same
  applies to an escrowed tip.
- **Limits.** Rate limits and spend limits are applied to the payer, because the payer is the
  address that spends the funds. The spent allowance is restored for the payer when the payment
  never settles.
- **Cancellation.** `cancel_payment` accepts the payer as well as the customer and the merchant.
- **Errors.** `create_payment_for` can return any error `create_payment` returns
  (`BasicError::AddressFlagged`, `BasicError::RateLimitExceeded`, `BasicError::SpendLimitExceeded`,
  `PaymentError::TokenNotAllowed`, `BasicError::InvalidCurrency`, `BasicError::MetadataTooLarge`,
  `BasicError::InvalidAmount`, `BasicError::ContractPaused` / `FunctionPaused`, …).

The `Payment` record gained a `payer` field. For payments created with `create_payment` it is
equal to `customer`, so existing flows are unchanged.

### Payment Requests (Issue #662)

Merchants can issue a payable request (an invoice link) that a customer accepts later. Paying a request creates a normal `Payment` on the request's terms, which then follows the usual lifecycle (`complete_payment`, `cancel_payment`, refunds, expiry, …).

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `create_payment_request` | `merchant: Address`, `amount: i128`, `token: Address`, `currency: Currency`, `expires_at: u64`, `metadata: String`, `customer: Option<Address>` | `Result<u64, Error>` — the new `request_id` | `merchant` |
| `create_payment_requests_batch` | `merchant: Address`, `requests: Vec<PaymentRequestInput>` | `Result<Vec<u64>, Error>` — the new `request_id`s, in the order of `requests` | `merchant` |
| `pay_payment_request` | `customer: Address`, `request_id: u64` | `Result<u64, Error>` — the created `payment_id` | `customer` |
| `cancel_payment_request` | `merchant: Address`, `request_id: u64` | `Result<(), Error>` | `merchant` (must be the request's merchant) |
| `get_payment_request` | `request_id: u64` | `Result<PaymentRequest, Error>` | — |
| `set_max_open_requests` | `admin: Address`, `max_open_requests: u32` | `Result<(), Error>` | `admin` (must be the contract admin) |
| `get_max_open_requests` | — | `u32` — the cap, `0` when none is set | — |
| `get_open_request_count` | `merchant: Address`, `customer: Address` | `u32` — open requests `merchant` has issued to `customer` | — |
| `announce_expiring_requests` | `within_seconds: u64`, `limit: u32` | `Result<(), Error>` — emits `PaymentRequestExpiringSoon` (Issue #974) | — (keeper-callable) |

- **Creating.** `amount` must be `> 0`; the token, currency and metadata are validated exactly as in `create_payment`. `expires_at` is an absolute ledger timestamp after which the request can no longer be paid; `0` means it never expires. Pass `customer: Some(address)` to restrict the request to one payer, or `None` to let anyone pay it. Request ids start at `1`.
- **Batch creating (Issue #970).** `create_payment_requests_batch(merchant, requests)` issues 1 to 50 requests in one transaction. Each `PaymentRequestInput` has the fields `amount`, `token`, `currency`, `expires_at`, `metadata` and `customer`, validated exactly as in `create_payment_request`. The batch is atomic: every entry and the open request cap are checked before anything is stored, so one invalid entry rejects the whole batch. The cap is enforced per customer across the batch, so entries count against each other. Batch creation honours the `create_payment_request` function pause.
- **Paying.** The request must be `Open`, not expired (`now < expires_at`), and — if restricted — paid by the named customer. The contract then runs the same logic as `create_payment(customer, merchant, amount, token, currency, 0, metadata)`: all `create_payment` checks (token allowlist, flagged addresses, rate and spend limits, merchant pause) apply, and the merchant's default payment expiry is used. As with `create_payment`, no tokens move at this point; the customer's approved allowance is drawn when the payment is completed. The request becomes `Paid` and records the `payment_id`, so it can be paid exactly once.
- **Cancelling.** Only the issuing merchant can cancel, and only while the request is `Open` (an expired but unpaid request can still be cancelled).
- **Open request cap (Issue #903).** The admin can cap how many open requests a merchant may have outstanding for one customer with `set_max_open_requests(admin, n)`; `0` (the default) means no cap. A request counts as open while it is unpaid, uncancelled and unexpired, so paying it, cancelling it, or letting it pass `expires_at` frees its slot. Only requests restricted to a customer (`customer: Some(address)`) are counted; open requests (`customer: None`) are not. Once the merchant has `n` open requests for the customer, `create_payment_request` fails with `OpenRequestLimitReached`. Lowering the cap does not affect requests that already exist; it only blocks new ones until the count drops below the cap.
- **Pausing.** `create_payment_request` honours the `create_payment_request` function pause; `pay_payment_request` honours both the `pay_payment_request` and `create_payment` function pauses.
- **Expiry warnings (Issue #974).** `announce_expiring_requests(within_seconds, limit)` lets an off-chain keeper warn customers before a request lapses. It emits `PaymentRequestExpiringSoon { request_id, merchant, customer, expires_at }` for each `Open` request whose `expires_at` falls within `(now, now + within_seconds]`. Requests with no expiry, already expired, not `Open`, or expiring after the window are skipped and not marked.
  - Each request is announced at most once; a per-request flag records it.
  - Bounded iteration: each call inspects at most `limit` request ids, starting after an on-chain cursor. When the cursor reaches the last request id it wraps to the start. Call it repeatedly (for example, on every keeper tick) to cover all requests. A request is only checked when the cursor passes its id, so a request created after the cursor has passed it is checked on the next wrap.
  - `limit` must be `> 0`. `within_seconds` saturates at `u64::MAX`.
  - Not pausable, matching `announce_upcoming_renewals`.

`PaymentRequest` fields: `id`, `merchant`, `customer: Option<Address>`, `amount`, `token`, `currency`, `expires_at`, `metadata`, `status` (`PaymentRequestStatus::Open | Paid | Cancelled`), `created_at`, `payment_id: Option<u64>`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `cancel_payment_request`: caller is not the request's merchant. `set_max_open_requests`: caller is not the contract admin |
| `BasicError::MetadataTooLarge` | `101` | `create_payment_request`: metadata exceeds 512 bytes |
| `BasicError::InvalidCurrency` | `103` | `create_payment_request`: unsupported currency |
| `BasicError::ContractPaused` / `FunctionPaused` | `116` / `117` | The contract or the relevant function is paused |
| `BasicError::InvalidAmount` | `121` | `create_payment_request`, `create_payment_requests_batch`: `amount <= 0` |
| `BasicError::InvalidBatchSize` | `104` | `create_payment_requests_batch`: the batch is empty or has more than 50 entries |
| `PaymentError::TokenNotAllowed` | `224` | The token is not on the allowlist |
| `PaymentError::RequestNotFound` | `235` | No request with this id |
| `PaymentError::RequestAlreadyPaid` | `236` | `pay_payment_request` / `cancel_payment_request`: the request was already paid |
| `PaymentError::RequestCancelled` | `237` | `pay_payment_request` / `cancel_payment_request`: the request was cancelled |
| `PaymentError::RequestExpired` | `238` | `create_payment_request`: `expires_at` is non-zero and not in the future. `pay_payment_request`: the request has expired |
| `PaymentError::RequestCustomerMismatch` | `239` | `pay_payment_request`: the request is restricted to a different customer |
| `SubscriptionError::MerchantPaused` | `317` | The merchant is paused |
| `FeatureExtError::OpenRequestLimitReached` | `550` | `create_payment_request`, `create_payment_requests_batch`: the merchant already has `get_max_open_requests()` open requests for this customer (counting earlier entries in the same batch) |

`pay_payment_request` can also return any error `create_payment` returns (for example `AddressFlagged`, `RateLimitExceeded`, `SpendLimitExceeded`).

Emits `PaymentRequestCreated` (once per request, including each request from `create_payment_requests_batch`), `PaymentRequestPaid` (after the payment's own `PaymentCreated`), `PaymentRequestCancelled`, and `MaxOpenRequestsSet` (`max_open_requests`, `set_by`) from `set_max_open_requests`.

### Payment Links

A payment link is a reusable, fixed-price checkout that a merchant shares once and many customers can pay. Each use creates a normal `Payment`, which then follows the usual lifecycle (`complete_payment`, `cancel_payment`, refunds, …).

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `create_payment_link` | `merchant: Address`, `amount: i128`, `token: Address`, `currency: Currency`, `usage_cap: u32`, `expiry_seconds: u64`, `metadata: String`, `description: String` | `Result<u64, Error>` — the new `link_id` | `merchant` |
| `create_multi_token_payment_link` | `merchant: Address`, `tokens: Vec<(Address, i128)>`, `currency: Currency`, `usage_cap: u32`, `expiry_seconds: u64`, `metadata: String`, `description: String` | `Result<u64, Error>` — the new `link_id` | `merchant` |
| `use_payment_link` | `customer: Address`, `link_id: u64`, `token: Address` | `Result<u64, Error>` — the created `payment_id` | `customer` |
| `deactivate_payment_link` | `merchant: Address`, `link_id: u64` | `Result<(), Error>` | `merchant` (must be the link's merchant) |
| `reactivate_payment_link` | `merchant: Address`, `link_id: u64` | `Result<(), Error>` | `merchant` (must be the link's merchant) |
| `get_payment_link` | `link_id: u64` | `Result<PaymentLink, Error>` | — |
| `get_payment_link_tokens` | `link_id: u64` | `Result<Vec<(Address, i128)>, Error>` — the accepted `(token, amount)` pairs | — |
| `get_payment_link_token_stats` | `link_id: u64`, `token: Address` | `Result<PaymentLinkStats, Error>` — stats for that token | — |

`PaymentLink` fields: `id`, `merchant`, `amount`, `token`, `currency`, `usage_cap`, `usage_count`, `expires_at`, `metadata`, `description`, `status` (`PaymentLinkStatus::Active | Inactive | Expired`), `created_at`, `last_used_at: Option<u64>`. For a multi-token link, `amount` and `token` hold the first accepted pair; use `get_payment_link_tokens` for the full list.

- **Creating.** `amount` must be `> 0`. `usage_cap` is the maximum number of uses; `0` means unlimited. `expiry_seconds` is relative to the ledger time of the call: the link stores `expires_at = now + expiry_seconds`, and `expiry_seconds = 0` means the link never expires (`expires_at = 0`). Link ids start at `1`. A new link is `Active`.
- **Lifecycle.**
  - `Active` — the link can be used.
  - `Inactive` — the merchant called `deactivate_payment_link`. Uses fail with `PaymentLinkInactive`. The merchant can call `reactivate_payment_link` to make it `Active` again, as long as it has not expired.
  - `Expired` — ledger time has reached `expires_at`. Uses fail with `PaymentLinkExpired` and the link can't be reactivated. Expiry is checked against `expires_at` on every call. A failed call rolls back its writes, so the stored `status` can still read `Active` after expiry; check `expires_at` to tell whether a link has expired.
- **Usage cap.** Each successful use increments `usage_count` and sets `last_used_at`. Once `usage_count` reaches a non-zero `usage_cap`, further uses fail with `PaymentLinkUsageCapReached`. Reactivating a link does not reset `usage_count`.
- **Multiple tokens.** `create_multi_token_payment_link` creates a link that accepts a choice of tokens, each with its own amount. `tokens` must have 1 to `MAX_PAYMENT_LINK_TOKENS` (10) entries, no token may appear twice, every amount must be `> 0`, and every token must be on the allowed-token list. Usage cap and expiry are shared by all tokens. The payer picks the token with the `token` argument of `use_payment_link`; the amount charged is that token's amount. A single-token link accepts only its own token.
- **Using.** `use_payment_link` checks, in order: status is `Active`, the link has not expired, the usage cap is not reached, and the link accepts `token`. It then calls `create_payment(customer, merchant, amount, token, currency, 0, metadata)` with the link's terms, so all `create_payment` checks apply (token allowlist, currency, flagged addresses, rate and spend limits, registered merchant, merchant pause). The payment gets the merchant's default payment expiry. As with `create_payment`, no tokens move at this point; the customer's approved allowance is drawn when the payment is completed. Every use creates a separate payment.
- **Pausing.** `create_payment_link` honours the `create_payment_link` function pause. `use_payment_link` honours both the `use_payment_link` and `create_payment` function pauses.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `deactivate_payment_link` / `reactivate_payment_link`: caller is not the link's merchant |
| `BasicError::ContractPaused` / `FunctionPaused` | `116` / `117` | The contract or the relevant function is paused |
| `PaymentError::InvalidPaymentLinkAmount` | `245` | `create_payment_link`: `amount <= 0` |
| `PaymentError::PaymentLinkNotFound` | `246` | No link with this id |
| `PaymentError::PaymentLinkInactive` | `247` | `use_payment_link`: the link is not `Active` |
| `PaymentError::PaymentLinkExpired` | `248` | `use_payment_link` / `reactivate_payment_link`: ledger time has reached `expires_at` |
| `PaymentError::PaymentLinkUsageCapReached` | `249` | `use_payment_link`: `usage_count` has reached `usage_cap` |
| `PaymentLinkError::TokenNotAccepted` | `553` | `use_payment_link` / `get_payment_link_token_stats`: the link does not accept `token` |
| `PaymentLinkError::InvalidPaymentLinkTokens` | `554` | `create_multi_token_payment_link`: `tokens` is empty, has more than 10 entries, or repeats a token |
| `PaymentLinkError::MultiTokenStatsRequired` | `555` | `get_payment_link_stats`: the link is multi-token; use `get_payment_link_token_stats` |
| `PaymentError::TokenNotAllowed` | `224` | `create_multi_token_payment_link`: a token is not on the allowed-token list |

`use_payment_link` can also return any error `create_payment` returns (for example `TokenNotAllowed`, `AddressFlagged`, `RateLimitExceeded`, `SpendLimitExceeded`, `MerchantPaused`).

| Event | Payload Fields | Fires When |
| --- | --- | --- |
| `PaymentLinkCreated` | `link_id`, `merchant`, `amount`, `usage_cap` | `create_payment_link()` creates a link |
| `MultiTokenPaymentLinkCreated` | `link_id`, `merchant`, `token_count`, `usage_cap` | `create_multi_token_payment_link()` creates a link (in place of `PaymentLinkCreated`) |
| `PaymentLinkUsed` | `link_id`, `payment_id`, `customer`, `usage_count` | `use_payment_link()` creates a payment on a single-token link (after the payment's own `PaymentCreated`) |
| `PaymentLinkTokenUsed` | `link_id`, `token`, `payment_id`, `customer`, `usage_count`, `total_collected`, `unique_payers` | `use_payment_link()` creates a payment on a multi-token link (in place of `PaymentLinkUsed`). `total_collected` and `unique_payers` are for `token`; `usage_count` is link-wide |
| `PaymentLinkDeactivated` | `link_id`, `merchant` | `deactivate_payment_link()` |
| `PaymentLinkReactivated` | `link_id`, `merchant` | `reactivate_payment_link()` |

```bash
# Merchant creates a link: 10 USDC, at most 100 uses, valid for 30 days
stellar contract invoke --id $CONTRACT_ID --source $MERCHANT_KEY \
  -- create_payment_link \
  --merchant $MERCHANT_ADDRESS \
  --amount 10000000 \
  --token $USDC_TOKEN_ADDRESS \
  --currency USDC \
  --usage_cap 100 \
  --expiry_seconds 2592000 \
  --metadata '"sku-42"' \
  --description '"Monthly box"'
# → Returns link_id, e.g. 1

# A customer pays through the link
stellar contract invoke --id $CONTRACT_ID --source $CUSTOMER_KEY \
  -- use_payment_link \
  --customer $CUSTOMER_ADDRESS \
  --link_id 1 \
  --token $USDC_TOKEN_ADDRESS
# → Returns payment_id
```

#### Partial Payments on Payment Requests (Issue #900)

A merchant can let customers pay a large request in several transfers.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `set_payment_request_partial` | `merchant: Address`, `request_id: u64`, `allow_partial: bool` | `Result<(), Error>` | `merchant` (must be the request's merchant) |
| `pay_payment_request_partial` | `customer: Address`, `request_id: u64`, `amount: i128` | `Result<i128, Error>` — the request's `paid_amount` after this payment | `customer` |
| `get_request_allows_partial` | `request_id: u64` | `bool` (`false` by default) | — |
| `get_payment_request_paid_amount` | `request_id: u64` | `i128` — total paid so far (`0` if none) | — |

- **Opt-in.** Partial payments are off by default. The merchant enables them with `set_payment_request_partial(merchant, id, true)` while the request is `Open`. They cannot be switched off once any partial payment has been made.
- **Paying part.** The request must be `Open`, unexpired and, if restricted, paid by the named customer. `amount` must be `> 0`, and `paid_amount + amount` must not exceed the request's `amount` (overpayment is rejected). Unlike a full `pay_payment_request`, each partial payment **transfers `amount` from the customer into the contract immediately**, where it is held. Several customers may contribute to an unrestricted request; each payer's contribution is tracked.
- **Becoming Paid.** When `paid_amount` reaches `amount`, the request becomes `Paid` and the payment record is created then, for the full `amount`, with the final payer as `customer`/`payer`; all `create_payment` checks run at that point. That payment is marked as prefunded, so `complete_payment` settles it from the held funds and does not pull the amount from the payer's allowance a second time.
- **Full pay on a partially paid request.** `pay_payment_request` on a request with `paid_amount > 0` pays the remaining `amount - paid_amount` as a final partial payment and returns the created `payment_id`.
- **Cancelling.** `cancel_payment_request` on a partially paid request returns each payer's contribution to them and resets `paid_amount` to `0`.
- **Pausing.** `pay_payment_request_partial` honours the `pay_payment_request` and `create_payment` function pauses.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `set_payment_request_partial`: caller is not the request's merchant |
| `BasicError::InvalidAmount` | `121` | `pay_payment_request_partial`: `amount <= 0` |
| `PaymentError::InvalidStatus` | `201` | `set_payment_request_partial`: disabling partial payments after money has been taken |
| `PaymentError::RequestNotFound` / `RequestAlreadyPaid` / `RequestCancelled` / `RequestExpired` / `RequestCustomerMismatch` | `235`–`239` | As for `pay_payment_request` |
| `FeatureError::RequestOverpayment` | `548` | `paid_amount + amount` would exceed the request's `amount` |
| `FeatureError::PartialPaymentNotAllowed` | `549` | The merchant has not enabled partial payments on the request |

Events:

| Event | Fields | When |
| --- | --- | --- |
| `PaymentRequestPartialSet` | `request_id`, `merchant`, `allow_partial` | `set_payment_request_partial` |
| `PaymentRequestPartiallyPaid` | `request_id`, `customer`, `amount`, `paid_amount` | Every partial payment, including the final one |
| `PaymentRequestPaid` | `request_id`, `payment_id`, `customer` | The final payment brings `paid_amount` to `amount` |
| `PaymentRequestPartialRefunded` | `request_id`, `payer`, `amount` | Once per payer when a partially paid request is cancelled |

### Tips

| Function                                   | Description                                                                                                                         |
| ------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------- |
| `add_tip(customer, payment_id, tip_amount)` | Customer adds a fee-exempt tip to their own `Pending` payment. The tip is transferred into the contract immediately. Returns the payment's total tip. |
| `get_payment_tip(payment_id)`              | Returns the total tip attached to a payment (`0` if none).                                                                          |
| `refund_completed_payment(merchant, payment_id)` | Merchant refunds a `Completed` payment from their own balance, returning `amount + tip` to the customer and marking it `Refunded`. |

#### How Tips Work

- **Parameters.** `customer` must be the payment's customer and must authorize. `tip_amount` is in base
  units of the payment's token and must be `> 0`. Calling `add_tip` again adds to the existing tip.
- **Escrow.** The tip moves from the customer to the contract as soon as `add_tip` succeeds and is held
  there until the payment reaches a terminal state.
- **Fee-exempt settlement.** When the payment completes (`complete_payment`, `complete_batch_payment`,
  `complete_conditional_payment`, `execute_if_condition_met`, `execute_large_payment`, a multi-sig
  `CompletePayment` proposal, or the last `pay_installment`), platform fees and risk surcharges are
  computed on `amount` only. The merchant receives `net_amount + tip`, respecting their payout schedule
  and the finality delay. Payment forwarding applies only to the non-tip portion.
- **Returns.** `refund_payment`, a `partial_refund` that fully refunds the payment, `cancel_payment` and
  `expire_payment` return the whole tip to the customer. `refund_completed_payment` returns `amount + tip`
  from the merchant's balance. Platform fees already collected are not returned.
- **Restrictions.** Tips can't be added to escrow-bridged payments (`create_escrowed_payment`) or split
  payments (`create_split_payment`), because those payments settle outside the standard completion path.
- **Errors.** `add_tip` returns `BasicError::InvalidAmount` (tip ≤ 0), `PaymentError::NotFound`,
  `BasicError::Unauthorized` (caller isn't the customer), `PaymentError::Expired`, or
  `PaymentError::InvalidStatus` (payment isn't `Pending`, or is escrowed/split).
  `refund_completed_payment` returns `PaymentError::NotFound`, `BasicError::Unauthorized` (caller isn't
  the merchant) or `PaymentError::InvalidStatus` (payment isn't `Completed`).

### Payment Status History

| Function                                 | Description                                                                                     |
| ---------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `get_payment_status_history(payment_id)` | Returns the payment's `Vec<PaymentStatusEntry>` in chronological order (empty if unknown).     |

Every payment status change appends a `PaymentStatusEntry { status, timestamp, actor }`, starting with
`Pending` at creation. `timestamp` is the ledger timestamp. `actor` is the address that caused the
transition, as follows:

- the customer for creation;
- the admin for `complete_payment`, `refund_payment` and `partial_refund`;
- the canceller for `cancel_payment`;
- the merchant for `refund_completed_payment`;
- the proposer for multi-sig `CompletePayment` / `RefundPayment` proposals;
- the payer of the final installment.

Permissionless transitions (`expire_payment`, `finalize_installment_payment`, `execute_large_payment`,
`execute_if_condition_met`) record the contract's own address as `actor`. Only real status changes are
recorded, so repeated partial refunds that stay `PartialRefunded` add no entries.
A payment that is completed and then refunded therefore shows three entries:
`Pending → Completed → Refunded`. History is capped at `MAX_STATUS_HISTORY` (10) entries per payment,
and the oldest entry is dropped beyond that. No additional event is emitted; each transition already
publishes its own lifecycle event.

### Queries & Pagination

| Function                                   | Description                                                |
| ------------------------------------------ | ---------------------------------------------------------- |
| `get_payments_by_customer(customer, page)` | Paginated list of payment IDs for a customer.              |
| `get_payment_count_by_customer(customer)`  | Total number of payments for a customer.                   |
| `get_payments_by_merchant(merchant, page)` | Paginated list of payment IDs for a merchant.              |
| `get_payment_count_by_merchant(merchant)`  | Total number of payments for a merchant.                   |
| `get_merchant_payments(merchant, page)`    | Alternative paginated index of payment IDs for a merchant. |

#### Status-Filtered Queries (Issue #671)

Both customer and merchant lists can now be filtered by `PaymentStatus`:

| Function | Parameters | Description |
| --- | --- | --- |
| `get_customer_payments_by_status(customer, status, limit, offset)` | `status: PaymentStatus`; `limit` (max 100); `offset` | Returns up to `limit` payments for `customer` whose status equals `status`, skipping the first `offset` matching results (creation order). |
| `get_merchant_payments_by_status(merchant, status, limit, offset)` | `status: PaymentStatus`; `limit` (max 100); `offset` | Same as above but filters the merchant's received payments. |

`limit` is capped at **100** regardless of the value passed. `offset` skips matching results, not raw list positions, so pagination across calls with the same `status` is stable as long as no new payments with that status are inserted before the scanned position.

### Analytics

Payment analytics are exposed through read-only query functions. Aggregate records are maintained independently for the whole payment contract, for each merchant, and for each customer; querying one scope does not combine or leak records from another scope. Amount and volume fields use the token amount type `i128`, while counts and timestamps use unsigned integers.

| Function | Scope and return value |
| --- | --- |
| `get_payment_analytics()` | **Contract-wide.** Returns `PaymentAnalytics`: `total_payments_created`, `total_payments_completed`, `total_payments_cancelled`, `total_payments_refunded`, `total_volume`, `total_refunded_volume`, `unique_customers`, and `unique_merchants`. |
| `get_merchant_analytics(merchant)` | **Per merchant.** Returns `MerchantAnalytics`: `total_payments`, `total_volume`, `total_completed`, `total_cancelled`, `total_refunded`, and `total_refunded_volume` for the supplied merchant address. |
| `get_merchant_total_volume(merchant)` | **Per merchant.** Returns the merchant's `total_volume` as `i128`. |
| `get_customer_analytics(customer)` | **Per customer.** Returns `CustomerAnalytics`: `total_payments`, `total_volume`, `total_refunds`, `avg_transaction_size`, `peak_hour`, `top_merchant`, `top_merchant_volume`, `first_payment_at`, and `last_payment_at`. `top_merchant` is the merchant with the greatest recorded customer volume, when one exists. |
| `get_customer_top_merchants(customer, limit)` | **Per customer.** Returns up to `limit` `(merchant, total_volume)` pairs, sorted by descending customer spending volume. |
| `get_customer_monthly_volume(customer, month_timestamp)` | **Per customer and month.** Returns the customer's total spending volume for the month bucket beginning at `month_timestamp` as `i128`. |
| `get_merchant_analytics_range(merchant, from, to)` | **Per merchant and hour.** Returns recorded `AnalyticsBucket` values for hourly buckets in the half-open range `[from, to)`. Each bucket contains `bucket_start`, `bucket_end`, `total_payments`, `total_volume`, `total_refunds`, and `failed_count`. It returns an error when `from >= to`. |
| `get_platform_analytics_daily(day_timestamp)` | **Contract-wide and day.** Returns the `AnalyticsBucket` for the epoch-aligned day containing `day_timestamp`, with daily `total_payments`, `total_volume`, `total_refunds`, and `failed_count` plus the bucket boundaries. |
| `get_merchant_daily_settlement(merchant, day_index)` | **Per merchant and day (Issue #765).** Returns the `MerchantDailySettlement` summary of one UTC day: `payment_count`, `gross_volume`, `total_fees`, `refund_volume` and `net_volume`. |
| `get_merchant_settlement_range(merchant, from_day_index, to_day_index, max_days)` | **Per merchant and day range (Issue #765).** Returns at most `max_days` daily settlement summaries for the half-open range `[from_day_index, to_day_index)`. |
| `get_top_merchants_by_volume(limit)` | **Contract-wide ranking.** Returns up to `limit` `(merchant, total_volume)` pairs for all registered merchants, sorted by descending total volume. |

If a requested aggregate has no recorded data, the contract returns a zero-valued default for that aggregate. The daily platform query accepts any timestamp in the target day, while monthly customer queries must use the start timestamp of the intended month bucket.

#### Daily Merchant Settlement Report (Issue #765)

`get_platform_analytics_daily` reports on the platform as a whole. Merchants need the same view
for their own books, so the contract keeps a settlement bucket per `(merchant, day_index)`.

| Function | Parameters | Returns |
| --- | --- | --- |
| `get_merchant_daily_settlement` | `merchant: Address`, `day_index: u64` | `MerchantDailySettlement` |
| `get_merchant_settlement_range` | `merchant: Address`, `from_day_index: u64`, `to_day_index: u64`, `max_days: u32` | `Vec<MerchantDailySettlement>` |

- **Days.** A day is identified by its `day_index`, the number of whole UTC days since the Unix
  epoch. Buckets roll over exactly at a UTC day boundary, using the ledger timestamp. A day-start
  timestamp is accepted as well, so `get_merchant_daily_settlement(merchant, 86400)` and
  `get_merchant_daily_settlement(merchant, 1)` address the same day.
- **Contents.** `MerchantDailySettlement` holds `merchant`, `day_index`, `day_start`, `day_end`,
  `payment_count` (payments created that day), `gross_volume` (their total value), `total_fees`
  (platform fees collected that day), `refund_volume` (refunds processed that day) and
  `net_volume` (`gross_volume - total_fees - refund_volume`).
- **Refunds.** Refunds count against the day they are **processed**, not the day the payment was
  created, so a refund issued today reduces today's bucket. This applies to `refund_payment`,
  `partial_refund`, `refund_completed_payment` and refunds recorded by the refund contract.
- **Range.** The range is half-open, `[from_day_index, to_day_index)`, and returns at most
  `max_days` entries. Days without activity are reported as zero-valued entries so the result can
  be used as a report; a long range has to be requested in several calls.

### Scheduled Payments

| Function                                                            | Description                                                                            |
| ------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `schedule_payment(customer, merchant, token, amount, scheduled_at)` | Escrow tokens now and execute the payment at `scheduled_at`. Returns the `payment_id`. |
| `execute_scheduled_payment(payment_id)`                             | Anyone can trigger this after the scheduled timestamp to complete the transfer.        |
| `cancel_scheduled_payment(caller, payment_id)`                      | Customer or admin cancels a scheduled payment and reclaims the escrowed tokens.        |
| `get_scheduled_payment(payment_id)`                                 | Retrieve the `ScheduledPayment` record.                                                |

#### Scheduled Payment Series (Issue #969)

A fixed run of future payments, such as six monthly rent payments, is set up in one call instead of one `schedule_payment` per payment.

| Function | Description |
| --- | --- |
| `schedule_payment_series(customer, merchant, token, amount, first_at, interval, count)` | Customer (must authorize) escrows `amount * count` tokens and schedules `count` payments. Returns the `series_id`. |
| `cancel_payment_series(caller, series_id)` | Customer or admin (must authorize) cancels every payment in the series that has not executed and refunds their escrow. |
| `get_payment_series(series_id)` | Retrieve the `PaymentSeries` record. |

| Parameter | Type | Rule |
| --- | --- | --- |
| `amount` | `i128` | `> 0`, per payment |
| `first_at` | `u64` | Ledger timestamp of the first payment; must be in the future |
| `interval` | `u64` | Seconds between payments; `> 0` |
| `count` | `u32` | `1..=MAX_SERIES_COUNT` (24) |

How it works:

- **Payment IDs.** The payments take consecutive IDs starting at the record's `first_payment_id`. Each one is a normal `ScheduledPayment` (`get_scheduled_payment`), with `series_id` set to the series. A standalone `schedule_payment` has `series_id = None`.
- **Execution.** Each payment is executed on its own with `execute_scheduled_payment` once due.
- **Cancellation.** `cancel_payment_series` marks every payment that is neither executed nor cancelled as cancelled and refunds the total in one transfer. Payments already executed or cancelled individually are left alone. Cancelling a series twice fails.

Example: `schedule_payment_series(customer, merchant, token, 100, t, 2_592_000, 6)` escrows `600` now and schedules six payments of `100`, roughly 30 days apart, starting at `t`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::InvalidAmount` | `121` | `amount` is not positive |
| `BasicError::InvalidInterval` | `124` | `interval` is `0` |
| `BasicError::Unauthorized` | `100` | Cancelling by someone other than the customer or admin |
| `PaymentError::InvalidScheduleTime` | `223` | `first_at` is not in the future |
| `PaymentError::BillingOverflow` | `221` | `amount * count` or the last payment time overflows |
| `FeatureExtError::InvalidSeriesCount` | `553` | `count` is `0` or above `MAX_SERIES_COUNT` |
| `FeatureExtError::SeriesNotFound` | `554` | No series with this ID |
| `FeatureExtError::SeriesAlreadyCancelled` | `555` | The series was already cancelled |

Emits `PaymentCreated` for each scheduled payment, then `PaymentSeriesScheduled { series_id, customer, merchant, amount, count, first_payment_id }`. `cancel_payment_series` emits `PaymentSeriesCancelled { series_id, cancelled_count, refunded_amount }`.

### Installment (Partial) Payments

| Function                                                 | Description                                                                             |
| -------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| `pay_installment(payer, payment_id, installment_amount)` | Payer submits one installment towards a payment's outstanding balance.                  |
| `finalize_installment_payment(payment_id)`               | Mark a fully-paid installment payment as `Completed` and release funds to the merchant. |
| `get_installment_history(payment_id)`                    | Return all installment records for a payment.                                           |
| `get_outstanding_balance(payment_id)`                    | Return the remaining unpaid balance of an installment payment.                          |

`pay_installment` moves real tokens from the customer into the contract while the payment
stays `Pending`. If such a payment is later refunded (`refund_payment`) or cancelled
(`cancel_payment`) before it is finalized, the contract transfers the sum of all
installments recorded for that payment back to the customer before flipping the status to
`Refunded` / `Cancelled`. Only the amount actually deposited for **that** payment is
returned — unrelated funds pooled in the contract are never touched — and a payment with no
installment history transfers nothing. `expire_payment` already behaves this way.

#### Installment Due Dates and Late Fees (Issue #673)

Merchants can optionally attach a **schedule** to a `Pending` payment, specifying a due date and expected amount for each installment. The schedule's amounts must sum exactly to `payment.amount`.

| Function | Parameters | Description |
| --- | --- | --- |
| `set_installment_schedule(merchant, payment_id, entries, late_fee_flat, late_fee_bps)` | `entries: Vec<InstallmentEntry>` — `(due_at: u64, amount: i128, paid: bool)`; `late_fee_flat: i128`; `late_fee_bps: u32` | Attach a schedule to a Pending payment. Only the payment's merchant may call this, and only once per payment. The sum of all entry amounts must equal `payment.amount`. |
| `get_installment_schedule(payment_id)` | — | Returns the `InstallmentScheduleData` attached to a payment, or `None` if none is set. |
| `check_installment_overdue(payment_id)` | — | Scans the schedule and emits an `InstallmentOverdue` event for every unpaid entry whose `due_at` is in the past. Returns the count of overdue installments. Does not mutate state. |

**Late fees** are reported (not charged) by `check_installment_overdue`. The caller is responsible for passing the additional fee amount on the next `pay_installment` call. Either `late_fee_flat` (a fixed token amount) or `late_fee_bps` (basis-points of the installment amount) can be set; when `late_fee_bps > 0` it takes precedence.

**Errors:**
- `PaymentError::InstallmentScheduleAlreadySet` (227) — a schedule is already attached to this payment.
- `PaymentError::InstallmentScheduleTotalMismatch` (229) — the entries do not sum to `payment.amount`.

### Payment Link Revenue Stats (Issue #904)

`use_payment_link(customer, link_id, token)` now records revenue stats for the link in the same call that creates the payment, so stats and payments cannot drift apart: if the payment fails, nothing is recorded.

| Function | Description |
| --- | --- |
| `get_payment_link_stats(link_id)` | Returns `PaymentLinkStats { link_id, usage_count, total_collected, unique_payers, last_used_at }`. Fails with `MultiTokenStatsRequired` on a multi-token link. |
| `get_payment_link_token_stats(link_id, token)` | Returns the same `PaymentLinkStats` for one accepted token of any link. Works on multi-token links, where stats are kept per token (Issue #966). |

| Parameter | Type | Rule |
| --- | --- | --- |
| `link_id` | `u64` | An existing payment link |

- `total_collected` is the sum of payment amounts created through the link, in token base units.
- `unique_payers` counts distinct customer addresses; a customer paying twice is counted once.
- Links used before this feature start with `total_collected = amount * usage_count` and `unique_payers = 0`.

| Error | Code | When |
| --- | --- | --- |
| `PaymentError::PaymentLinkNotFound` | `246` | No link with this ID |

The `PaymentLinkUsed` event now also carries the running totals: `PaymentLinkUsed { link_id, payment_id, customer, usage_count, total_collected, unique_payers }`.

On a multi-token link (Issue #966), `total_collected` and `unique_payers` are kept per token, and the `PaymentLinkTokenUsed` event carries the token's running totals instead of `PaymentLinkUsed`.

### Escrowed Payments

| Function                                                                                          | Description                                                          |
| ------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| `create_escrowed_payment(customer, merchant, amount, token, currency, escrow_contract, release_timestamp, min_hold_period, metadata, auto_release_on_complete)` | Create a payment whose funds are locked in a linked escrow contract. Returns `(payment_id, escrow_id)`. |
| `complete_escrowed_payment(admin, payment_id)`                                                    | Release funds from escrow to the merchant after a successful trade.  |
| `cancel_escrowed_payment(admin, payment_id)`                                                      | Cancel the escrow and return funds to the customer.                  |
| `dispute_escrowed_payment(caller, payment_id)`                                                    | Raise a dispute on an escrowed payment.                              |
| `resolve_escrowed_payment_dispute(admin, payment_id, favor_customer)`                             | Resolve a dispute in favour of the customer or merchant.             |
| `get_escrowed_payment(payment_id)`                                                                | Retrieve the `EscrowedPayment` record.                               |
| `get_escrowed_payment_dispute(payment_id)`                                                        | Retrieve the active dispute record for an escrowed payment.          |
| `set_escrow_confirm_timeout(customer, payment_id, timeout_seconds)`                               | Customer sets how long after escrow creation the payment may be auto-completed. |
| `auto_complete_escrowed_payment(caller, payment_id)`                                              | Anyone releases the escrow once the confirmation timeout has passed. |

#### Confirmation Timeout and Auto-Completion

An escrowed payment normally waits for the admin to call `complete_escrowed_payment`. The customer can instead give the payment a confirmation timeout, after which anyone can complete it, so the merchant is paid even if nobody confirms.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `set_escrow_confirm_timeout` | `customer: Address`, `payment_id: u64`, `timeout_seconds: u64` | `Result<(), Error>` | `customer` (must be the payment's customer) |
| `auto_complete_escrowed_payment` | `caller: Address`, `payment_id: u64` | `Result<(), Error>` | `caller` (any address) |

- **Setting the timeout.** After `create_escrowed_payment`, the payment's customer calls `set_escrow_confirm_timeout`. The payment must still be `Pending`. `timeout_seconds` is counted from the escrowed payment's `created_at`, not from the time of this call, so the deadline is `created_at + timeout_seconds`. Calling it again replaces the timeout. It is stored as `EscrowedPayment.confirmation_timeout_seconds`. No event is emitted.
- **Auto-completing.** Once ledger time reaches the deadline, any address can call `auto_complete_escrowed_payment`. The payment must be `Pending`, the merchant must not be paused, and there must be no unresolved dispute on the payment. The contract releases the escrow as the trusted bridge (honouring `auto_release_on_complete`), marks the payment `Completed`, records the status change with `caller` as the actor, and emits `EscrowedPaymentCompleted` (`payment_id`, `escrow_id`). Raising a dispute with `dispute_escrowed_payment` before the deadline blocks auto-completion until the dispute is resolved.
- **Pausing.** `auto_complete_escrowed_payment` honours the `auto_complete_escrowed_payment` function pause.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `set_escrow_confirm_timeout`: caller is not the payment's customer |
| `BasicError::ContractPaused` / `FunctionPaused` | `116` / `117` | `auto_complete_escrowed_payment`: the contract or function is paused |
| `PaymentError::NotFound` | `200` | No payment with this id |
| `PaymentError::InvalidStatus` | `201` | The payment is not `Pending`, or (`auto_complete_escrowed_payment`) it has an unresolved dispute |
| `SubscriptionError::MerchantPaused` | `317` | `auto_complete_escrowed_payment`: the merchant is paused |
| `FeatureError::EscrowMappingNotFound` | `500` | The payment is not an escrowed payment |
| `FeatureError::EscrowBridgeFailed` | `501` | `auto_complete_escrowed_payment`: the escrow contract refused the release |
| `FeatureError::NoConfirmationTimeout` | `546` | `auto_complete_escrowed_payment`: no timeout was set with `set_escrow_confirm_timeout` |
| `FeatureError::ConfirmationTimeoutNotExpired` | `547` | `auto_complete_escrowed_payment`: ledger time is before `created_at + timeout_seconds` |

```bash
# Customer allows auto-completion 7 days after the escrowed payment was created
stellar contract invoke --id $CONTRACT_ID --source $CUSTOMER_KEY \
  -- set_escrow_confirm_timeout \
  --customer $CUSTOMER_ADDRESS \
  --payment_id 1 \
  --timeout_seconds 604800

# After the deadline, anyone completes it
stellar contract invoke --id $CONTRACT_ID --source $ANY_KEY \
  -- auto_complete_escrowed_payment \
  --caller $ANY_ADDRESS \
  --payment_id 1
```

#### Options Struct for Escrowed Payments (Issue #905)

`create_escrowed_payment` already uses Soroban's 10-parameter limit, so its confirmation timeout used to need a second `set_escrow_confirm_timeout` call, leaving the payment briefly live without one. `create_escrowed_payment_v2` takes the optional settings in one struct and stores the timeout in the same call.

| Function | Description |
| --- | --- |
| `create_escrowed_payment_v2(customer, merchant, amount, token, currency, escrow_contract, opts)` | Creates the payment and escrow and stores every option, including the confirmation timeout, atomically. Returns `(payment_id, escrow_id)`. |
| `create_escrowed_payment(customer, merchant, amount, token, currency, escrow_contract, release_timestamp, min_hold_period, metadata, auto_release_on_complete)` | Unchanged signature. Now a thin wrapper that calls `create_escrowed_payment_v2` with `confirmation_timeout_seconds: None`. |

`EscrowedPaymentOptions` fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `release_timestamp` | `u64` | Timestamp after which escrow funds can be released |
| `min_hold_period` | `u64` | Minimum seconds the funds stay in escrow |
| `metadata` | `String` | Payment metadata (same limits as `create_payment`) |
| `auto_release_on_complete` | `bool` | Release the escrow when the payment completes |
| `confirmation_timeout_seconds` | `Option<u64>` | Seconds after creation before `auto_complete_escrowed_payment` may run; `None` = no timeout (`set_escrow_confirm_timeout` can still set one later) |

Errors are the same as `create_escrowed_payment`: `ContractPaused` / `FunctionPaused` (the `create_escrowed_payment` pause flag applies to both), `SubscriptionError::MerchantPaused`, any `create_payment` validation error, and `FeatureError::EscrowBridgeFailed` if the escrow call fails. The whole call reverts on any error. Emits `EscrowedPaymentCreated { payment_id, escrow_id, escrow_contract }`; no new events.

### Cross-Contract Escrow Verification

The payment contract interacts with the escrow contract through Soroban cross-contract invocations. These calls fall into two categories: **state-mutating bridge calls** (create, release, refund, dispute) and **read-only verification calls** that inspect escrow state without modifying it.

#### What the Payment Contract Verifies

When the payment contract calls into the escrow contract, it queries the following state through the escrow's state verification interface:

| Verification Call                   | What It Returns                                                              | Payment-Side Usage                                                                 |
| ----------------------------------- | ---------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `is_escrow_released(escrow_id)`     | `true` if the escrow exists and its status is `Released`, `false` otherwise  | Confirm escrow funds were released before marking an escrowed payment as completed  |
| `is_escrow_disputed(escrow_id)`     | `true` if the escrow exists and its status is `Disputed`, `false` otherwise  | Check whether a dispute is active on the escrow                                     |
| `get_escrow_status(escrow_id)`      | Current `EscrowStatus` (`Locked`, `Released`, `Disputed`, `Refunded`, etc.)  | Validate escrow state before advancing payment lifecycle                            |
| `get_escrow_parties(escrow_id)`     | `(customer, merchant)` address pair                                           | Confirm payment and escrow parties match                                            |
| `get_escrow_amount(escrow_id)`      | Locked amount (`i128`)                                                       | Verify the escrowed amount matches the payment amount                               |
| `verify_escrow_participant(addr)`   | `true` if `address` is the customer or merchant of the escrow                | Gate caller permissions for dispute/cancel operations                               |

#### State-Mutating Bridge Calls

The payment contract also calls escrow functions that modify state. These are routed through internal helpers (`invoke_escrow_create`, `try_release_escrow`, `try_refund_escrow`, `try_dispute_escrow`, `try_resolve_dispute`) which wrap the `EscrowContractClient`.

For `complete_escrowed_payment`, the payment contract calls `release_escrow` using its **own contract address** as the caller. This works because the escrow contract admin registers the payment contract as a **trusted bridge** (via `add_trusted_bridge`), which bypasses the escrow admin early-release timelock. If the payment contract is not registered as a trusted bridge, `release_escrow` reverts with an auth or timelock error.

#### Failure Modes

| Failure Scenario                                              | Error Returned by Payment Contract                         | Details                                                                 |
| ------------------------------------------------------------- | ---------------------------------------------------------- | ----------------------------------------------------------------------- |
| Escrow contract address not set / unreachable                 | `FeatureError::EscrowBridgeFailed` (501)                   | Cross-contract `invoke` fails; the payment contract cannot reach escrow |
| Escrow ID does not exist on escrow contract                   | `EscrowError::NotFound` (200) propagated through bridge   | `get_escrow_status`, `get_escrow_parties`, `get_escrow_amount` return `NotFound`; boolean checks return `false` |
| Payment contract not registered as trusted bridge             | `FeatureError::EscrowBridgeFailed` (501)                   | `release_escrow` / `complete_escrowed_payment` reverts — admin must call `add_trusted_bridge` on the escrow contract |
| Escrow in wrong state for requested action                    | `EscrowError::InvalidStatus` (201) propagated through bridge | e.g. attempting to release an already-refunded escrow                 |
| Release timelock has not elapsed and caller is not a trusted bridge | `EscrowError::ReleaseOnHoldPeriod` (205)              | Early release blocked; the caller must be a registered trusted bridge  |
| No `EscrowedPayment` mapping found for a `payment_id`         | `FeatureError::EscrowMappingNotFound` (500)                | Payment-side lookup — the escrow contract was never linked to this payment |
| Active unresolved dispute blocks completion/cancellation       | Internal guard in `require_no_unresolved_escrowed_payment_dispute` | Not an escrow error; the payment contract itself rejects the call   |

All cross-contract bridge failures are normalised to `FeatureError::EscrowBridgeFailed` at the payment contract boundary. Callers should inspect the error code and, if needed, query the escrow contract directly for more granular diagnostics via the read-only verification interface.

#### Test Coverage

The cross-contract verification flow is exercised by `test_cross_contract_escrow_verification.rs`, which registers both the payment and escrow contracts in a shared Soroban test environment and verifies:

- `is_escrow_released` returns `false` before completion and `true` after
- `get_escrow_status` transitions from `Locked` to `Released`
- `get_escrow_parties` matches the original payment parties
- `get_escrow_amount` matches the escrowed amount
- `verify_escrow_participant` correctly identifies customers, merchants, and non-participants

### Conditional Payments

| Function                                                                                       | Description                                                                       |
| ---------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `create_conditional_payment(customer, merchant, amount, token, currency, condition, metadata)` | Create a payment that only executes when the specified on-chain condition is met. |
| `evaluate_condition(payment_id)`                                                               | Evaluate the condition and store the result without executing the payment.        |
| `complete_conditional_payment(admin, payment_id)`                                              | Complete the payment after its condition has been evaluated as `true`.            |
| `execute_if_condition_met(payment_id)`                                                         | Atomically evaluate the condition and complete the payment in one call.           |
| `get_conditional_payment(payment_id)`                                                          | Retrieve the `ConditionalPayment` record.                                         |

### Subscriptions

| Function                                                                                                                            | Description                                                                                                     |
| ----------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `create_subscription(customer, merchant, amount, token, currency, interval, duration, max_retries, metadata, trial_period_seconds)` | Create a recurring subscription; an optional free trial delays the first charge. Returns the `subscription_id`. |
| `execute_recurring_payment(subscription_id)`                                                                                        | Execute the next billing cycle for an active subscription.                                                      |
| `cancel_subscription(caller, subscription_id)`                                                                                      | Cancel a subscription. The cancellation is recorded as `CancellationReason::Unspecified`.                                                                  |
| `cancel_subscription_with_reason(caller, subscription_id, reason_code)`                                                            | **(Issue #770)** Cancel a subscription and record *why* it was cancelled. The reason is counted per merchant and per reason.                                   |
| `create_subscription_v2(customer, merchant, amount, token, currency, interval, duration, max_retries, metadata, opts)` | **(Issue #968)** Create a subscription with a minimum term commitment and early cancellation fee. `opts` is a `SubscriptionOptions`. See [Minimum Term Commitment](#minimum-term-commitment-issue-968). |
| `get_early_cancellation_fee(subscription_id)` | **(Issue #968)** Read-only. The fee the customer would pay if they cancelled now; `0` when cancelling is free. |
| `pause_subscription(admin, subscription_id)`                                                                                        | Pause a subscription, pausing the billing clock.                                                                |
| `resume_subscription(admin, subscription_id, proration_enabled)`                                                                    | Resume a paused subscription, optionally prorating the next billing date.                                       |
| `extend_trial(admin, subscription_id, extension_seconds)`                                                                           | Extend the trial period of a subscription.                                                                      |
| `get_subscription(subscription_id)`                                                                                                 | Retrieve the `Subscription` record.                                                                             |
| `get_subscriptions_by_customer(customer, page)`                                                                                     | Paginated list of subscription IDs for a customer.                                                              |
| `get_subscriptions_by_merchant(merchant, page)`                                                                                     | Paginated list of subscription IDs for a merchant.                                                              |
| `get_merchant_subscriptions(merchant, page)`                                                                                        | Alternative paginated index of subscription IDs for a merchant.                                                 |
| `announce_upcoming_renewals(ids, window_seconds)`                                                                                   | **(Issue #679)** Emit `SubscriptionRenewalUpcoming` for each active subscription whose `next_payment_at` falls within `window_seconds` from now. Each billing cycle is announced at most once. |
| `change_subscription_token(customer, subscription_id, new_token)`                                                                   | **(Issue #680)** Change the payment token for a subscription from the next billing cycle. `new_token` must be in the merchant's per-merchant allowed-token list (or the global list if none is set). |
| `set_merchant_allowed_tokens(merchant, tokens)`                                                                                     | **(Issue #680)** Set the list of tokens a merchant accepts for subscriptions. Only the merchant may call this. |
| `set_refund_unused_on_cancel(merchant, enabled)`                                                                                    | **(Issue #681)** Toggle prorated refunds on mid-cycle cancellation for a merchant. When `true`, cancelling a subscription returns the unused fraction of the current cycle to the customer. |
| `update_subscription_quantity(customer, subscription_id, new_quantity)`                                                             | **(Issue #753)** Change the seat count; the billed amount becomes `unit_amount * new_quantity`. See [Seat-Based Subscriptions](#seat-based-subscriptions-issue-753). |
| `schedule_quantity_change(customer, subscription_id, new_quantity)`                                                                | **(Issue #973)** Apply a seat count at the next successful renewal instead of now. See [Scheduled Seat Changes](#scheduled-seat-changes-issue-973). |
| `cancel_scheduled_quantity_change(customer, subscription_id)`                                                                      | **(Issue #973)** Cancel the seat change waiting for the next renewal. |
| `get_subscription_seats(subscription_id)` / `get_subscription_seat_credit(subscription_id)`                                         | **(Issue #753)** Seat count and per-seat price; unused proration credit from seat decreases. |
| `grant_subscription_credit(merchant, subscription_id, amount, reason_code)` / `get_subscription_credit(subscription_id)` | **(Issue #975)** Merchant grants a service credit that reduces the next renewal charges until used up; read the remaining balance. See [Subscription Service Credits](#subscription-service-credits-issue-975). |
| `get_subscriptions_due_before(timestamp, offset, limit)`                                                                            | **(Issue #775)** Paginated list of **active** subscriptions whose `next_payment_at <= timestamp`, read from a due-date index instead of scanning every subscription. See below. |
| `transfer_subscription(caller, subscription_id, new_customer)`                                                                      | Move an `Active` or `Paused` subscription to another customer. See [Subscription Transfers](#subscription-transfers). |
| `execute_recurring_payments_batch(subscription_ids)`                                                                                | **(Issue #772)** Run `execute_recurring_payment` for several subscriptions in one transaction and return one result per id. See [Batch Recurring Execution](#batch-recurring-execution-issue-772). |
| `set_recurring_batch_limit(admin, limit)` / `get_recurring_batch_limit()`                                                           | **(Issue #772)** Set or read the maximum number of ids accepted by `execute_recurring_payments_batch` (default `50`, at most `100`). |

**`get_subscriptions_due_before(env: Env, timestamp: u64, offset: u64, limit: u64) -> Vec<Subscription>`**

Lets a keeper find subscriptions due for billing without scanning every subscription in storage. The contract keeps an index of subscription ids bucketed by `next_payment_at`, updated every time a subscription's `next_payment_at` changes (on creation, each billing cycle, pause/resume, skipped cycles, and dunning retries/resets). `get_subscriptions_due_before` walks that index in ascending `next_payment_at` order, from the oldest due bucket up to `timestamp`, and returns only subscriptions whose `status` is `SubscriptionStatus::Active` — `Paused`, `Cancelled`, `Expired`, `InDunning` and `Suspended` subscriptions are skipped even if their `next_payment_at` falls at or before `timestamp`.

- **`timestamp`** — upper bound (inclusive) on `next_payment_at`.
- **`offset`** — number of matching (active, due) subscriptions to skip, for pagination.
- **`limit`** — maximum number of subscriptions to return.
- No authorization required; read-only.
- **Errors:** none — returns an empty `Vec` if nothing matches.
- **Events:** none.

**`get_customer_subscription_spend(customer, token) -> (u32, i128, i128)`** — **(Issue #964)**

Returns a customer's subscription spend summary for one token, so a customer can see what they pay per period without iterating every subscription. Returns `(active_count, monthly_equivalent, next_30_days_due)`.

- **`customer`** — the customer whose subscriptions are summarised.
- **`token`** — only subscriptions billed in this token are counted. Amounts in different tokens are never summed.
- **`active_count`** — number of `Active` subscriptions.
- **`monthly_equivalent`** — sum of each subscription's `amount` normalised to a 30-day month: `amount * 2_592_000 / interval` (`interval` in seconds). For example, 1200 per 365 days gives 98 per month (rounded down).
- **`next_30_days_due`** — sum of the charges billed within the next 30 days, including overdue cycles. A weekly subscription can contribute several charges. Cycles that are not charged are excluded: those inside a free trial and those at or after `ends_at`.
- **Status filter:** only `SubscriptionStatus::Active` is counted. `Paused`, `Cancelled`, `Expired`, `InDunning` and `Suspended` subscriptions are excluded from all three values.
- No authorization required; read-only.
- **Errors:** none — an unknown customer or token returns `(0, 0, 0)`.
- **Events:** none.

#### Cancellation Reasons & Churn Analytics (Issue #770)

Merchants can finally see *why* customers leave. `cancel_subscription_with_reason` records a
`CancellationReason` with every cancellation, and the contract counts those cancellations per
merchant and per reason.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `cancel_subscription_with_reason` | `caller: Address`, `subscription_id: u64`, `reason_code: CancellationReason` | `Result<(), Error>` | `caller` (customer, merchant or admin) |
| `get_churn_analytics` | `merchant: Address` | `ChurnAnalytics { merchant, total_cancellations, by_reason }` | — |
| `get_sub_cancel_reason` | `subscription_id: u64` | `Option<CancellationReason>` | — |

`CancellationReason` variants: `Unspecified`, `TooExpensive`, `MissingFeatures`, `PoorQuality`,
`TechnicalIssues`, `CustomerSupport`, `SwitchingProvider`, `BusinessClosure`, `Other`.

- **Backwards compatibility.** The existing `cancel_subscription(caller, subscription_id)` keeps
  working and records the cancellation as `Unspecified`. A subscription that ends because a
  previously scheduled `cancel_at_period_end` was reached is also recorded as `Unspecified`.
- **Counters.** The counters are per merchant: `total_cancellations` is the number of subscriptions
  cancelled for that merchant and `by_reason` maps every reason to the number of cancellations
  recorded for it. A merchant without cancellations gets a zero-valued record.
- **Storage.** The reason is also stored on the subscription itself, so
  `get_sub_cancel_reason(subscription_id)` reports why a specific subscription was
  cancelled.
- **Errors.** `cancel_subscription_with_reason` returns `SubscriptionError::NotFound` (300) if the
  subscription does not exist, `BasicError::Unauthorized` (100) if the caller is neither the
  customer, the merchant nor an admin, and `PaymentError::InvalidStatus` (203) if the subscription
  is already cancelled or expired.

Emits `SubscriptionCancelledWithReason { subscription_id, cancelled_by, reason }` in addition to
`SubscriptionCancelled`.

#### Monthly Recurring Revenue (Issue #965)

Merchants can read the recurring revenue their active subscriptions commit to, per token.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `get_merchant_mrr` | `merchant: Address`, `token: Address` | `i128` | — |

- **Definition.** A subscription counts only while its status is `Active`. Paused, in-dunning,
  suspended, awaiting-approval, cancelled and expired subscriptions contribute nothing. An active
  subscription contributes `amount * 30 days / interval`, in the token's smallest unit, so weekly,
  monthly and yearly plans are all normalised to a 30-day month. The value is rounded down once per
  subscription.
- **Maintenance.** The counter is updated incrementally on every subscription write: creation,
  cancellation, pause, resume, price change (accepted proposals applied at renewal), quantity change,
  token change (applied at renewal), expiry, dunning and approval transitions. Each subscription's
  last contribution is stored, so the counter always equals the sum of the current contributions.
- **Read cost.** `get_merchant_mrr` is a single storage read. It returns `0` when the merchant has
  no active subscriptions in that token, including for tokens never used.
- **Errors.** None. The function does not fail.
- **Events.** None.

#### Skipping a Billing Cycle

| Function                                      | Description                                                                                          |
| --------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `skip_next_cycle(customer, subscription_id)`  | Customer skips the next billing cycle without being charged. Returns the new `next_payment_at`.       |
| `set_skip_cap(merchant, max_skips_per_year)`  | Merchant caps skips per subscription per rolling 365-day window. `0` disables skipping.              |
| `get_skip_cap(merchant)`                      | Returns the merchant's cap, or `None` when skips are uncapped (the default).                         |
| `get_skip_usage(subscription_id)`             | Returns `SubscriptionSkipUsage { window_start, count }` for the current window.                      |

- `skip_next_cycle` advances `next_payment_at` by exactly one `interval`, so the skipped due date is no
  longer billable. No tokens move, `payment_count` is unchanged and the subscription stays `Active`.
  Unlike `pause_subscription`, which is open-ended, a skip affects exactly one cycle.
- Only the subscription's `customer` may skip, and only while the subscription is `Active`.
- Skips are counted per subscription over a rolling window of `SKIP_WINDOW_SECONDS` (365 days). The
  window starts at the first skip and resets on the first skip at or after `window_start + 365 days`.
- **Errors:** `SubscriptionError::NotFound`, `BasicError::Unauthorized` (caller isn't the customer),
  `SubscriptionError::NotActive` (paused, in dunning, cancelled, …), and
  `SubscriptionError::SkipCapExceeded` (319) once the merchant's cap for the window is used up.

#### How Free Trials Work

A subscription can begin with an optional **free trial** by passing a non-zero
`trial_period_seconds` to `create_subscription`. A trial is a delay on the *first
charge* only — the subscription is `Active` from the moment it is created, but the
customer is not billed until the trial ends. Trial state lives on the subscription
record as `trial_data` (`period_seconds`, `ends_at`, `converted`).

**Starting a trial**

- `trial_period_seconds` is the trial length in seconds. Passing `0` means "no
  trial": `trial_data.period_seconds` and `trial_data.ends_at` are both `0`, and
  `trial_data.converted` stays `false`.
- With a non-zero value, `trial_data.ends_at` is set to
  `created_at + trial_period_seconds` and a `TrialStarted { subscription_id,
  trial_ends_at }` event is emitted alongside the usual `SubscriptionCreated`
  event.
- `interval` must still be non-zero even when a trial is set, otherwise the call
  reverts with `InvalidInterval` (error `124`) — the billing clock and pause
  proration math divide by the interval.
- `next_payment_at` is initialised to `created_at + interval` as normal; the trial
  check is layered on top when a cycle becomes due.

**Duration and extension**

- The trial runs until `trial_data.ends_at`. There is no minimum length; the
  maximum *total* trial length is `MAX_TRIAL_DURATION` = **90 days**.
- Only the subscription's merchant can lengthen an active trial, via
  `extend_trial(merchant, subscription_id, additional_seconds)`. This adds
  `additional_seconds` to both `trial_data.ends_at` and
  `trial_data.period_seconds`.
- Extension is rejected when:
  - the caller is not the subscription's merchant — `Unauthorized` (error `100`);
  - the trial has already expired (`now >= trial_data.ends_at`) — `TrialExpired`
    (error `315`);
  - the new total trial length would exceed 90 days —
    `MaxTrialDurationExceeded` (error `316`).
- There is no "shorten trial" call. To end a trial early, the customer cancels
  (see below); otherwise it simply expires.

**The trial-to-paid transition**

- The transition is driven by `execute_recurring_payment`, which an off-chain
  keeper / cron calls once a cycle is due. There is **no separate "convert" call**,
  and the customer does **not** need to take any action to convert to a paid
  subscription.
- While `now < trial_data.ends_at`, a due `execute_recurring_payment` performs
  **no token transfer**, does **not** increment `payment_count`, advances
  `next_payment_at` by one `interval`, and returns `Ok`. Repeated due cycles
  during the trial are each skipped this way.
- On the first `execute_recurring_payment` where `now >= trial_data.ends_at` and a
  payment is due, the customer is charged normally (running through the usual
  merchant-not-paused, not-expired, spend-limit and discount checks). If that
  transfer succeeds, `trial_data.converted` is set to `true` and a
  `TrialConverted { subscription_id, converted_at }` event is emitted. Later
  charges behave like any recurring payment.
- If the first post-trial charge fails, the subscription follows the standard
  retry / dunning path and `converted` stays `false` until a charge succeeds.

**Cancelling during a trial**

- If `cancel_subscription` is called while `now < trial_data.ends_at`, the
  subscription moves to `Cancelled`, a `TrialCancelled { subscription_id,
  cancelled_at }` event is emitted (in addition to `SubscriptionCancelled`), and
  the customer is never charged. A customer who does not want to convert must
  cancel before the trial ends.

#### Upcoming Renewal Announcements (Issue #679)

`announce_upcoming_renewals(ids, window_seconds)` lets an off-chain keeper warn customers
about upcoming charges. It emits `SubscriptionRenewalUpcoming { subscription_id, next_payment_at, cycle }` for each active subscription in `ids` whose `next_payment_at` falls within `[now, now + window_seconds]`.

- The upcoming **cycle number** (= `payment_count + 1`) is stored per subscription. If `announce_upcoming_renewals` is called again before the cycle executes, no second event is emitted — each billing cycle is announced at most once.
- Subscriptions that are not `Active`, or whose next charge is outside the window, are silently skipped.

#### Changing a Subscription's Payment Token (Issue #680)

`change_subscription_token(customer, subscription_id, new_token)` lets the subscribed customer switch the token used for billing. The change takes effect at the **start of the next billing cycle** (i.e. the next call to `execute_recurring_payment`).

- The current cycle is charged with the old token; the very next call to `execute_recurring_payment` applies the new token.
- `new_token` must be in the merchant's per-merchant allowed-token list (set via `set_merchant_allowed_tokens`). If no per-merchant list is configured, the global allowed-token list applies. Tokens outside either list are rejected with `FeatureError::TokenNotAllowedForMerchant` (error `545`).
- Emits `SubscriptionTokenChanged { subscription_id, new_token }`.

#### Prorated Refund on Cancellation (Issue #681)

`set_refund_unused_on_cancel(merchant, enabled)` enables or disables mid-cycle prorated refunds for all subscriptions under a merchant.

When `enabled = true` and `cancel_subscription` is called mid-cycle:

1. The contract computes `elapsed = now - cycle_start` and `unused = interval - elapsed`.
2. `refund_amount = subscription_amount * unused / interval` (rounded down, never more than the charged amount).
3. The contract attempts to transfer `refund_amount` from the merchant back to the customer. If the transfer succeeds, `SubscriptionProratedRefund { subscription_id, refund_amount }` is emitted.

When `enabled = false` (the default), cancellation behaviour is unchanged.

#### Seat-Based Subscriptions (Issue #753)

A subscription bills `unit_amount * quantity` per cycle, so merchants can bill per seat and customers can change the seat count mid-cycle.

| Function | Description |
| --- | --- |
| `update_subscription_quantity(customer, subscription_id, new_quantity)` | Customer (must authorize) changes the seat count. Charges or credits the prorated difference for the rest of the cycle. |
| `get_subscription_seats(subscription_id)` | Returns `SubscriptionSeats { quantity, unit_amount }`. Panics if the subscription does not exist. |
| `get_subscription_seat_credit(subscription_id)` | Returns the unused proration credit (`0` if none) that will be deducted from the next recurring charges. |
| `set_subscription_seat_bounds(merchant, subscription_id, min_seats, max_seats)` | **(Issue #902)** Merchant (must authorize) sets or updates optional seat bounds. See [Seat Bounds](#seat-bounds-issue-902). |
| `get_subscription_seat_bounds(subscription_id)` | **(Issue #902)** Returns `Option<SeatBounds { min_seats: Option<u32>, max_seats: Option<u32> }>`; `None` if unbounded. |
| `quote_quantity_change(subscription_id, new_quantity)` | **(Issue #957)** Read-only preview. Returns `Result<(i128 charge, i128 credit), Error>` for a seat change. See [Proration Preview](#proration-preview-issue-957). |

| Parameter | Type | Rule |
| --- | --- | --- |
| `customer` | `Address` | Must be the subscription's customer |
| `subscription_id` | `u64` | An existing, `Active` subscription |
| `new_quantity` | `u32` | `>= 1`. The new number of seats |

How it works:

- **Existing subscriptions.** A subscription that has never had its quantity changed (including every subscription created before this feature) is treated as `quantity = 1` and `unit_amount = amount`. No migration call is needed; the seat record is written on the first `update_subscription_quantity`.
- **New amount.** `amount` becomes `unit_amount * new_quantity` and is what `execute_recurring_payment` charges from the next billing date on.
- **Proration.** Follows the same rules as `set_subscription_proration` / `resume_subscription`. When proration is enabled for the subscription, the difference for the rest of the cycle is `(new_amount - old_amount) * (next_payment_at - now) / interval` (rounded toward zero). When proration is disabled, or the subscription is still in its trial, nothing is prorated and the new amount simply applies from the next charge.
  - **Increase.** The prorated amount is pulled from the customer to the merchant immediately with `transfer_from` (the customer needs an allowance, as for recurring charges). The merchant pause flag and the customer's spend limit apply. If the pull fails, the whole call reverts and the quantity is unchanged.
  - **Decrease.** The prorated amount is added to the subscription's seat credit. `execute_recurring_payment` deducts the credit from the next charges (after any group discount) until it is used up; a cycle fully covered by credit moves no funds.
- **Price changes.** If a price proposal is applied to a seat-based subscription, the new price is the per-seat `unit_amount` and `amount` becomes `new_price * quantity`.

Example: a 30-day subscription at 10 per seat, 5 seats (`amount = 50`), with proration enabled. Ten days before the next billing date the customer calls `update_subscription_quantity(customer, id, 8)`: `amount` becomes 80 and `(80 - 50) * 10 / 30 = 10` is charged now. Calling it again with `2` the same day sets `amount = 20` and stores a credit of `(20 - 80) * 10 / 30 = -20`, so the next charge of 20 is fully covered.

#### Seat Price Tiers (Issue #952)

With tiers set, the seat price is graduated rather than flat: seats within each tier's band are priced at that tier's `unit_price`. For tiers `[(10, 10), (50, 8)]`, 1–10 seats cost 10 each and 11–50 seats cost 8 each, so 20 seats cost `10 * 10 + 10 * 8 = 180`.

- **Validation.** Tiers must be strictly ascending by `up_to` (the first `up_to` must be at least 1) and every `unit_price` must be positive. Otherwise `set_seat_price_tiers` returns `InvalidSeatTiers`.
- **Range.** Quantities above the last tier's `up_to` are rejected by `update_subscription_quantity` with `SeatsOutOfBounds`.
- **When applied.** `update_subscription_quantity` computes the new `amount` and the proration from the tiers. Setting tiers does not change the current charge; the next quantity update does.
- **Flat pricing.** Subscriptions without tiers keep `unit_amount * quantity`. `SubscriptionSeats.unit_amount` is not used for billing while tiers are set.
- **Price proposals.** Applying a price proposal to a tiered subscription sets `amount = new_price * quantity` and does not apply the tiers.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not the subscription's customer |
| `PaymentError::TransferFailed` | `206` | The prorated charge could not be pulled from the customer |
| `PaymentError::BillingOverflow` | `221` | `unit_amount * new_quantity` (or the proration) overflows |
| `SubscriptionError::NotFound` | `300` | No subscription with this ID |
| `SubscriptionError::NotActive` | `301` | The subscription is not `Active` (paused, in dunning, cancelled, …) |
| `SubscriptionError::MerchantPaused` | `317` | A prorated charge is due but the merchant is paused |
| `SubscriptionError::InvalidQuantity` | `328` | `new_quantity` is `0` |
| `SubscriptionError::SeatsOutOfBounds` | `335` | `new_quantity` is below `min_seats` or above `max_seats` (#902), or above the last seat price tier's `up_to` (#952) |
| `SubscriptionError::InvalidSeatTiers` | `337` | `set_seat_price_tiers`: tiers are not strictly ascending by `up_to`, or a price is not positive (#952) |
| `FeatureError::SpendLimitExceeded` | `527` | The prorated charge would exceed the customer's spend limit |

Emits `SubscriptionQuantityChanged { subscription_id, old_quantity, new_quantity, unit_amount, new_amount, proration_amount }`. `proration_amount` is positive when charged, negative when credited, and `0` when nothing was prorated.

#### Scheduled Seat Changes (Issue #973)

A seat change can wait until the next renewal instead of applying now. Nothing is charged or credited when it is scheduled.

| Function | Description |
| --- | --- |
| `schedule_quantity_change(customer, subscription_id, new_quantity)` | Customer (must authorize) schedules a seat count for the next successful renewal. |
| `cancel_scheduled_quantity_change(customer, subscription_id)` | Customer (must authorize) cancels the pending change. |

| Parameter | Type | Rule |
| --- | --- | --- |
| `customer` | `Address` | Must be the subscription's customer |
| `subscription_id` | `u64` | An existing, `Active` subscription |
| `new_quantity` | `u32` | `>= 1` and within the seat bounds (#902), if any |

How it works:

- **One pending change.** A subscription holds at most one scheduled change. Scheduling another fails with `QuantityChangeAlreadyScheduled`; cancel the pending one first to replace it.
- **Applied at renewal.** The next recurring charge that succeeds bills `unit_amount * new_quantity`. That charge and every later one use the new count, and `amount` and the stored seat count are updated. If the renewal fails and enters dunning, the change stays pending until a retry succeeds.
- **Trials.** A trial charges nothing, so a change scheduled during a trial applies at the first successful charge after the trial.
- **Immediate changes win.** `update_subscription_quantity` applies at once and discards any pending change, so a stale scheduled value cannot override it later.
- **No proration.** A scheduled change never charges or credits a prorated amount.

Example: a 30-day subscription at 10 per seat with 5 seats (`amount = 50`). On day 5 the customer calls `schedule_quantity_change(customer, id, 3)`. Nothing is charged. At the next renewal, `execute_recurring_payment` charges `10 * 3 = 30`, and the subscription continues at 3 seats.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not the subscription's customer |
| `PaymentError::BillingOverflow` | `221` | `unit_amount * new_quantity` overflows |
| `SubscriptionError::NotFound` | `300` | No subscription with this ID |
| `SubscriptionError::NotActive` | `301` | Scheduling requires an `Active` subscription |
| `SubscriptionError::InvalidQuantity` | `328` | `new_quantity` is `0` |
| `SubscriptionError::SeatsOutOfBounds` | `335` | `new_quantity` is outside the seat bounds |
| `SubscriptionError::QuantityChangeAlreadyScheduled` | `337` | A change is already pending for this subscription |
| `SubscriptionError::NoQuantityChangeScheduled` | `338` | Cancelling when no change is pending |

Emits `QuantityChangeScheduled { subscription_id, current_quantity, new_quantity, effective_at }` when a change is scheduled, where `effective_at` is the subscription's `next_payment_at`. Emits `QuantityChangeApplied { subscription_id, old_quantity, new_quantity, new_amount }` when a successful renewal applies it.

#### Minimum Term Commitment (Issue #968)

A subscription can require a minimum term. A customer who cancels before `min_cycles` successful charges pay an early cancellation fee to the merchant. `create_subscription` itself is unchanged and creates a subscription with no commitment; the Soroban spec allows at most 10 inputs per function, so the commitment is passed in a struct.

```rust
pub struct SubscriptionOptions {
    pub trial_period_seconds: u64, // free trial duration in seconds (0 = no trial)
    pub min_cycles: u64,           // successful charges before cancelling is free (0 = no commitment)
    pub early_cancel_fee: i128,    // fee paid by the customer to the merchant if cancelled earlier
}
```

| Function | Description |
| --- | --- |
| `create_subscription_v2(customer, merchant, amount, token, currency, interval, duration, max_retries, metadata, opts)` | Create a subscription with the given trial and commitment. Returns the `subscription_id`. |
| `get_early_cancellation_fee(subscription_id)` | Read-only. Returns the fee in the subscription's token that cancelling now would charge. |

| Parameter | Type | Rule |
| --- | --- | --- |
| `min_cycles` | `u64` | `0` for no commitment, otherwise the number of successful charges before cancelling is free |
| `early_cancel_fee` | `i128` | `>= 0`, and `0` when `min_cycles` is `0` |

How it works:

- **Customer only.** Only a cancellation by the subscription's customer can pay the fee. Cancellations by the merchant or an admin are never charged. This applies to both `cancel_subscription` and `cancel_subscription_with_reason`.
- **Fee owed until the term is billed.** The fee applies while `payment_count < min_cycles`. `payment_count` counts successful recurring charges, so a trial does not count toward the term. Once the term is billed, `get_early_cancellation_fee` returns `0` and cancelling is free.
- **Collected at cancellation.** The contract pulls the fee from the customer to the merchant with `transfer_from`, so the customer must have approved the contract for the amount. The fee is paid before the subscription is cancelled. If the transfer fails, the cancellation is rejected with `EarlyCancellationFeeUnpaid` and the subscription stays active.
- **Transfers keep the commitment.** The commitment is stored against the subscription ID and `payment_count` is preserved, so a transferred subscription keeps its remaining term. The new customer pays the fee if they cancel inside it.
- **Cancelled or expired subscriptions** owe no fee.

Example: a 12-month term billed monthly, with `min_cycles = 12` and `early_cancel_fee = 50`. After three charges, `get_early_cancellation_fee` returns `50`. If the customer cancels, `50` moves from the customer to the merchant. After twelve charges the fee is `0`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::InvalidAmount` | `121` | `early_cancel_fee` is negative |
| `BasicError::InvalidInput` | `127` | `early_cancel_fee > 0` while `min_cycles` is `0` |
| `SubscriptionError::NotFound` | `300` | `get_early_cancellation_fee` for an unknown subscription |
| `SubscriptionError::EarlyCancellationFeeUnpaid` | `339` | The customer cancels inside the term and the fee cannot be transferred (for example, no allowance or balance) |

Emits `EarlyCancellationFeeCharged { subscription_id, customer, merchant, fee_amount }` when the customer's cancellation pays the fee. Cancellation events are emitted as before.

#### Price Lock for Existing Subscribers (Issue #906)

A merchant can keep existing subscribers on their current price for a while when prices go up. Subscriptions created before `created_before` reject price proposals until `lock_until`. Subscriptions created at or after `created_before` are not affected.

| Function | Description |
| --- | --- |
| `set_subscription_price_lock(merchant, created_before, lock_until)` | Merchant (must authorize) sets or replaces its price lock. Pass `lock_until = 0` to clear it. |
| `get_subscription_price_lock(merchant)` | Returns `Option<MerchantPriceLock { created_before, lock_until }>`. |
| `get_sub_price_locked_until(subscription_id)` | Returns `Some(lock_until)` while that subscription is locked, otherwise `None`. |
| `propose_subscription_price(merchant, subscription_id, new_amount, effective_from)` | Merchant proposes a new price (#665). Rejected with `PriceLocked` while the subscription is locked. |
| `accept_subscription_price(customer, subscription_id)` | Customer accepts the pending proposal. It is applied on the first charge at or after `effective_from` (`0` = next charge). |

| Parameter | Type | Rule |
| --- | --- | --- |
| `created_before` | `u64` | Must not be in the future, so new subscriptions are never locked |
| `lock_until` | `u64` | `0` clears the lock; otherwise must be in the future |
| `new_amount` | `i128` | `> 0` |

How it works:

- A subscription is locked when `created_at < created_before` and `now < lock_until`.
- Only accepted proposals are applied by `execute_recurring_payment`. An accepted proposal made before a lock was set is held, not applied, until the lock ends.
- Setting a new lock replaces the previous one.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not the subscription's merchant (propose) or customer (accept) |
| `BasicError::InvalidAmount` | `121` | `new_amount <= 0` |
| `SubscriptionError::NotFound` | `300` | No subscription with this ID |
| `SubscriptionError::NotActive` | `301` | Proposal for a subscription that is not `Active` |
| `SubscriptionError::PriceLocked` | `331` | The subscription is covered by an active price lock |
| `SubscriptionError::PriceProposalNotFound` | `332` | No pending proposal to accept |
| `SubscriptionError::PriceProposalExpired` | `333` | `effective_from` passed before the customer accepted; the proposal is removed |
| `SubscriptionError::InvalidPriceLock` | `334` | `created_before` is in the future, or `lock_until` is non-zero and not in the future |

Events: `SubscriptionPriceLockSet { merchant, created_before, lock_until }` (also emitted when clearing, with `lock_until = 0`), `SubscriptionPriceProposed { subscription_id, new_amount, effective_from }`, `SubscriptionPriceAccepted { subscription_id, new_amount, effective_from }`.

#### Subscription Plan Catalogue (Issue #951)

A plan holds the amount, token, interval and trial once, so merchants no longer re-send them on every `create_subscription` call. Customers subscribe to a plan with `subscribe_to_plan`.

| Function | Description |
| --- | --- |
| `create_plan(merchant, token, currency, amount, interval, trial_seconds, metadata)` | Merchant (must authorize) creates a plan and returns its `plan_id`. `trial_seconds` is the free trial each new subscriber gets (`0` = none). |
| `get_plan(plan_id)` | Returns the `SubscriptionPlan` (`id`, `merchant`, `token`, `currency`, `amount`, `interval`, `trial_seconds`, `metadata`, `active`, `created_at`). |
| `get_merchant_plans(merchant, page)` | Returns the plan IDs the merchant created on `page` (100 per page, oldest first). Deactivated plans remain listed. |
| `deactivate_plan(merchant, plan_id)` | Merchant (must authorize) deactivates one of its plans. |
| `subscribe_to_plan(customer, plan_id)` | Customer (must authorize) subscribes to an active plan and returns the new `subscription_id`. |
| `get_subscription_plan(subscription_id)` | Returns `Option<plan_id>`: the plan the subscription was created from, or `None` for a direct `create_subscription`. |

`currency` is an addition to the parameters in the original proposal: subscriptions carry a currency, so a plan must store one too.

How it works:

- **Terms are copied.** `subscribe_to_plan` creates an ordinary subscription with the plan's `amount`, `token`, `interval`, `trial_seconds` and `metadata`. The subscription then bills independently of the plan.
- **Deactivation only blocks new subscribers.** `deactivate_plan` makes `subscribe_to_plan` fail with `PlanInactive`. Subscriptions already created from the plan keep billing, and `get_plan` still returns them.
- **Validation.** `amount` must be positive, `interval` must be non-zero, `metadata` is limited to the usual size, and `trial_seconds` may not exceed the 90-day maximum trial.
- **Registry and pause checks** apply as for `create_subscription`: a paused contract, a paused merchant, or (when enforced) an unregistered or deactivated merchant is rejected.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `deactivate_plan` caller did not create the plan |
| `BasicError::InvalidCurrency` | `103` | `currency` is not supported |
| `BasicError::InvalidAmount` | `121` | `amount <= 0` |
| `BasicError::InvalidInterval` | `124` | `interval == 0` |
| `BasicError::MetadataTooLarge` | `101` | `metadata` exceeds the size limit |
| `SubscriptionError::MaxTrialDurationExceeded` | `316` | `trial_seconds` is above the maximum trial length |
| `PlanError::PlanNotFound` | `349` | No plan with this ID |
| `PlanError::PlanInactive` | `350` | `subscribe_to_plan` or `deactivate_plan` on a plan that is already deactivated |

Events: `PlanCreated { plan_id, merchant, token, amount, interval, trial_seconds }` from `create_plan`, and `PlanDeactivated { plan_id, merchant }` from `deactivate_plan`. Subscribing emits the usual `SubscriptionCreated` (and `TrialStarted` when a trial is set).

### Metered Billing

| Function                                                                                                               | Description                                                                                |
| ---------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| `create_metered_subscription(merchant, customer, price_per_unit, unit_name, token, billing_cap, max_units_per_period)` | Create a usage-based subscription billed per reported unit. Returns the `subscription_id`. |
| `report_usage(merchant, subscription_id, units)`                                                                       | Merchant reports consumed units to be billed in the next cycle.                            |
| `execute_metered_billing(subscription_id)`                                                                             | Bill the customer for all accumulated usage since the last billing cycle.                  |
| `set_billing_cap(merchant, subscription_id, cap)`                                                                      | Set an upper billing limit per cycle to protect the customer.                              |
| `set_metered_price_tiers(merchant, subscription_id, tiers)`                                                            | Set graduated per-unit pricing tiers. Replaces `price_per_unit` for billing once set.      |
| `quote_metered_charge(subscription_id, units)`                                                                         | Preview the charge for `units` pending units (tiers and cap applied). Read-only.           |
| `get_current_usage(subscription_id)`                                                                                   | Return the current accumulated usage for a metered subscription.                           |

#### How Metered Billing Works

Metered billing charges a customer for **what they actually consume** instead of a fixed
recurring amount. A metered subscription keeps a running counter of usage units; a billing
call converts that counter into a token charge and resets it. It is a separate mechanism
from `create_subscription` / `execute_recurring_payment` — metered subscriptions have their
own ID space (starting at `1`, tracked by `MeteredCounter`) and their own storage, and are
**not** touched by the recurring-payment scheduler or the dunning machinery.

**Setting up a metered subscription**

- `create_metered_subscription` is authorized by the **merchant** (`require_auth` on the
  `merchant` argument) and reverts while the contract or that merchant is paused. It stores
  `price_per_unit` (token base units charged per unit), a free-text `unit_name` (e.g.
  `"api_call"`, `"gb"`), the settlement `token`, an optional `billing_cap`, and an optional
  `max_units_per_period`.
- The customer must keep a token allowance (`approve`) for the contract large enough to
  cover each billing cycle — billing pulls funds with `transfer_from`.

**Reporting usage**

- `report_usage(merchant, subscription_id, units)` is the only way usage enters the
  contract. It is authorized by the **subscription's merchant**; any other caller is
  rejected with `Unauthorized`, and an unknown `subscription_id` returns
  `SubscriptionError::MeteredNotFound`.
- Reported units are **added** to `accumulated_units`, so multiple reports within a cycle
  accumulate (`report_usage(5)` then `report_usage(3)` ⇒ `accumulated_units == 8`). The
  addition is **saturating** — the counter never wraps past `u64::MAX`.
- If `max_units_per_period` is set, a report that would push `accumulated_units` above that
  ceiling is rejected with `UsageCapExceeded` and nothing is recorded.
- Each successful report emits `UsageReported { subscription_id, units, accumulated }`.

**How the billed amount is computed**

When `execute_metered_billing(subscription_id)` runs:

1. `units_billed = accumulated_units` at call time. If it is `0`, the call returns `0`
   immediately — no tokens move and no event is emitted.
2. `amount = units_billed * price_per_unit`, using checked multiplication, or the graduated
   tier total if tiers are set (see [Tiered Metered Pricing](#tiered-metered-pricing-issue-953)).
   If any multiplication or addition would overflow `i128`, the call returns
   `PaymentError::BillingOverflow` and **leaves all subscription state unchanged** (the
   accumulated units are preserved so the merchant can lower the price and retry).
3. If a `billing_cap` is set and `amount > cap`, the charge is clamped to `cap` and a
   `BillingCapReached { subscription_id, cap }` event is emitted. `amount == cap` is **not**
   treated as hitting the cap (the full amount transfers, no cap event). The cap is applied
   to whatever units are pending at billing time, so a cap added by `set_billing_cap` after
   usage has already accumulated still limits that next charge.
4. The final `amount` is transferred `customer → merchant` with `transfer_from` on the
   subscription's token.
5. `accumulated_units` is reset to `0` and `last_reset_at` is set to the current ledger
   timestamp.
6. `MeteredBillingExecuted { subscription_id, amount, units_billed }` is emitted and
   `amount` is returned.

`set_billing_cap(merchant, subscription_id, cap)` is merchant-authorized (customer or any
other caller ⇒ `Unauthorized`) and sets `billing_cap = Some(cap)` for all future cycles.
`get_current_usage` returns the full `MeteredSubscription` record — `accumulated_units`,
`billing_cap`, `last_reset_at`, `price_per_unit`, `unit_name`, `max_units_per_period`.

**Billing cycle boundaries**

- There is **no on-chain scheduler** for metered billing. A "cycle" is just the span
  between two `execute_metered_billing` calls; whoever operates the subscription (typically
  the merchant, off-chain) decides when to run it — e.g. once per calendar month.
- `execute_metered_billing` is **permissionless**: it takes no caller and requires no auth
  (it only checks that the subscription's merchant is not paused). Funds can still only
  flow from the customer to that merchant, for units the merchant itself reported, bounded
  by the customer's token allowance and the optional cap.
- Each billing call closes the current cycle: it charges for **exactly** the units
  accumulated since the previous reset and then zeroes the counter. Units reported after a
  billing call belong only to the next cycle — cycles never double-count or roll a balance
  forward (`report 5 → bill (50) → report 3 → bill (30)`).
- `last_reset_at` records when the most recent cycle closed and is the authoritative marker
  of the current cycle's start. There is no stored `period_end`; period length is a policy
  choice of the operator, not enforced by the contract.
- Usage accumulated but not yet billed when a cycle "should" have ended is never lost — the
  next `execute_metered_billing` still charges for all of it.

#### Tiered Metered Pricing (Issue #953)

Usage-based plans often price overage units lower than the first units. `set_metered_price_tiers`
replaces the flat `price_per_unit` with graduated tiers for one metered subscription. Tiers apply
to the units pending at billing time, so each billing cycle is priced independently.

- `set_metered_price_tiers(merchant, subscription_id, tiers)` is authorized by the **subscription's
  merchant** (any other caller ⇒ `BasicError::Unauthorized`). An unknown `subscription_id` returns
  `SubscriptionError::MeteredNotFound`. It can be called again to replace the tiers.
- `tiers` is a `Vec<MeteredPriceTier>` where `MeteredPriceTier { up_to_units: Option<u64>, price_per_unit: i128 }`.
  Units are priced cumulatively: the first tier covers units `1..=up_to_units`, the next covers the
  units after that, and so on.
- Validation (`FeatureExtError::InvalidPriceTiers`): `tiers` must be non-empty; every tier except the
  last must have `up_to_units: Some(n)` with `n` strictly greater than the previous bound (the first
  bound must be at least `1`); the last tier must have `up_to_units: None` so every unit is priced;
  and no `price_per_unit` may be negative.
- Example: tiers `[{up_to_units: Some(10), price_per_unit: 100}, {up_to_units: None, price_per_unit: 50}]`
  bill 15 units as `10 × 100 + 5 × 50 = 1250`.
- `billing_cap` is applied **after** tier pricing, so the charge is `min(tiered_amount, cap)`.
- Multiplication and addition are checked. An overflow returns `PaymentError::BillingOverflow` and
  leaves state unchanged, as with flat pricing.
- Without tiers, `price_per_unit` applies to every unit as before.

`quote_metered_charge(subscription_id, units)` returns the amount that `execute_metered_billing`
would charge for `units` pending units, using the same tiers and cap. It is read-only: it moves no
funds, emits no events and does not change the accumulator. It does not check merchant pause state
or the customer's allowance, so it is a preview rather than a guarantee that billing will succeed.
Returns `MeteredNotFound` for an unknown subscription and `BillingOverflow` if pricing overflows.

| Error | Code | When |
| --- | --- | --- |
| `FeatureExtError::InvalidPriceTiers` | `557` | `set_metered_price_tiers`: tiers are empty, unordered, unbounded before the last tier, or have a negative price |

Emits `MeteredPriceTiersSet` (`subscription_id`, `tier_count`) from `set_metered_price_tiers()`.

### Pull-Payment Mandates (Issue #756)

A mandate lets a customer authorize a merchant to charge variable amounts, without the customer signing each charge. Each charge must stay within a per-charge cap, a per-period cap and a lifetime cap.

| Function | Description |
| --- | --- |
| `create_mandate(customer, merchant, token, max_per_charge, max_total, period_seconds, max_per_period, expires_at)` | Customer (must authorize) creates a mandate. Returns the `mandate_id`. |
| `charge_mandate(merchant, mandate_id, amount, memo)` | The mandate's merchant (must authorize) charges `amount`. Returns the mandate's lifetime `total_charged` after the charge. |
| `revoke_mandate(customer, mandate_id)` | Customer (must authorize) revokes the mandate. Charges already made are not affected. |
| `get_mandate(mandate_id)` | Returns the `Mandate`, or `None` if it does not exist. |

#### Parameters

| Parameter | Rule |
| --- | --- |
| `max_per_charge` | `> 0`. Upper bound on a single charge. |
| `max_total` | `> 0`. Upper bound on the sum of all charges over the mandate's life. |
| `period_seconds` | `> 0`. Length of a billing period. Periods are aligned to the mandate's creation time. |
| `max_per_period` | `> 0`. Upper bound on the sum of charges within one period. |
| `expires_at` | Ledger timestamp in the future. The mandate can be charged while `now < expires_at`. |
| `memo` | Description of the charge, at most `MAX_MANDATE_MEMO_SIZE` (256) bytes. |

#### How Mandates Work

- **Funding.** Charges are pulled with `transfer_from`, as with recurring subscriptions. The customer must also `approve` the payment contract on `token` for at least the amount the merchant will charge. If the pull fails (allowance or balance too low), the charge returns `TransferFailed` and the mandate is unchanged. No platform fee is taken.
- **Caps.** Every cap is checked before any funds move. A charge that would exceed any cap is rejected, and nothing is recorded.
- **Period reset.** When the ledger time reaches the end of the current period, the next charge resets the period counter. The period start moves to the latest boundary, `created_at + k * period_seconds`, so skipped periods do not shift the schedule.
- **Revocation and expiry.** A revoked mandate, or one at or past `expires_at`, cannot be charged.
- The customer's spend limit, the token allowlist, the contract and merchant pause flags, and the merchant registry requirement all apply.

#### Errors

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `charge_mandate` caller is not the mandate's merchant, or `revoke_mandate` caller is not its customer |
| `BasicError::NotesTooLarge` | `102` | `memo` is longer than `MAX_MANDATE_MEMO_SIZE` |
| `BasicError::InvalidAmount` | `121` | `amount` is zero or negative |
| `PaymentError::TransferFailed` | `206` | The `transfer_from` pull failed |
| `PaymentError::TokenNotAllowed` | `224` | `token` is not on the allowlist |
| `SubscriptionError::InvalidMandate` | `321` | A cap or `period_seconds` is not positive, `expires_at` is not in the future, or `customer == merchant` |
| `SubscriptionError::MandateNotFound` | `322` | No mandate with this ID |
| `SubscriptionError::MandateRevoked` | `323` | The mandate was revoked (also returned when revoking it twice) |
| `SubscriptionError::MandateExpired` | `324` | Ledger time is at or past `expires_at` |
| `SubscriptionError::MandatePerChargeExceeded` | `325` | `amount > max_per_charge` |
| `SubscriptionError::MandateTotalExceeded` | `326` | The charge would take `total_charged` above `max_total` |
| `SubscriptionError::MandatePeriodCapExceeded` | `327` | The charge would take the current period's total above `max_per_period` |
| `FeatureError::SpendLimitExceeded` | `527` | The charge would exceed the customer's spend limit |

#### Events

| Event | Fields | Emitted by |
| --- | --- | --- |
| `MandateCreated` | `mandate_id`, `customer`, `merchant`, `token`, `max_per_charge`, `max_total`, `period_seconds`, `max_per_period`, `expires_at` | `create_mandate` |
| `MandateCharged` | `mandate_id`, `customer`, `merchant`, `amount`, `memo`, `total_charged`, `period_charged` | `charge_mandate` |
| `MandateRevoked` | `mandate_id`, `customer`, `merchant` | `revoke_mandate` |

### Refund Sync from the Refund Contract (Issue #809)

When the refund contract pays out a refund, it calls `record_refund` here so the payment record shows the refund instead of staying `Completed`. Only the refund contract registered with `set_refund_contract` can call it.

| Function | Description |
| --- | --- |
| `set_refund_contract(admin, refund_contract)` | The contract admin (must authorize) registers the refund contract allowed to call `record_refund`. Calling it again replaces the address. |
| `get_refund_contract()` | Returns the registered refund contract, or `None`. |
| `record_refund(refund_contract, payment_id, refund_id, amount)` | Called by the registered refund contract after it processes a refund. Adds `amount` to the payment's `refunded_amount` and updates its status. |

#### Parameters

| Parameter | Type | Rule |
| --- | --- | --- |
| `admin` | `Address` | Must authorize and be the contract admin. |
| `refund_contract` | `Address` | For `record_refund`: must be the registered refund contract and must authorize. A contract calling directly authorizes its own address automatically. |
| `payment_id` | `u64` | The payment the refund belongs to. |
| `refund_id` | `u64` | The refund contract's refund ID. Each refund ID is applied at most once. |
| `amount` | `i128` | The refunded amount, `> 0`. |

#### Behaviour

- Allowed only on `Completed` and `PartialRefunded` payments.
- The payment becomes `PartialRefunded`, or `Refunded` once `refunded_amount` equals `amount`. A status change is added to the payment's status history (see `get_payment_status_history`). The `actor` on that entry is the refund contract.
- No tokens move. The refund contract has already paid the customer, so tips, analytics buckets and spend limits are left unchanged.
- Respects the contract pause and `pause_function("record_refund")`. While either pause is on, the call fails. The refund contract reports the failure and can retry the sync later.

#### Errors

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `set_refund_contract`: caller is not the admin. `record_refund`: caller is not the registered refund contract |
| `BasicError::ContractPaused` / `FunctionPaused` | `116` / `117` | `record_refund`: the contract or the function is paused |
| `BasicError::InvalidAmount` | `121` | `amount <= 0` |
| `PaymentError::NotFound` | `200` | No payment with this ID |
| `PaymentError::InvalidStatus` | `201` | The payment is `Pending` or `Cancelled` |
| `PaymentError::AlreadyProcessed` | `202` | `refund_id` was already recorded, or the payment is already `Refunded` |
| `PaymentError::RefundExceedsPayment` | `207` | `refunded_amount + amount` would exceed the payment amount |
| `PaymentError::RefundContractNotSet` | `244` | No refund contract is registered |

#### Events

| Event | Fields | Emitted by |
| --- | --- | --- |
| `RefundContractSet` | `refund_contract`, `set_by` | `set_refund_contract` |
| `PaymentRefundSynced` | `payment_id`, `refund_id`, `amount`, `refunded_amount`, `status` | `record_refund` |

### Dunning (Failed Payment Recovery)

| Function                                           | Description                                                                              |
| -------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| `set_dunning_config(admin, config)`                | Configure retry cadence, grace period, and max retries for failed subscription payments. |
| `get_dunning_config()`                             | Retrieve the current dunning configuration.                                              |
| `get_dunning_state(subscription_id)`               | Return the dunning state for a subscription in a failed-payment cycle.                   |
| `retry_failed_payment(subscription_id)`            | Retry a subscription that is in dunning.                                                 |
| `resolve_dunning(admin, subscription_id)`          | Admin manually resolves a subscription stuck in dunning.                                 |
| `update_dunning_config(admin, config)`             | Update the dunning configuration (alias for `set_dunning_config`).                       |
| `manually_resolve_dunning(admin, subscription_id)` | Alias for `resolve_dunning`.                                                             |

### Renewal Ceiling & Approval (Issue #967)

Usage-based or price-changing subscriptions can renew at a higher amount than the customer expects. A customer can set a ceiling on a subscription. A renewal that would charge more than the ceiling is held until the customer approves it.

| Function | Description |
| --- | --- |
| `set_renewal_ceiling(customer, subscription_id, max_amount)` | Customer (must authorize) sets the largest renewal charge allowed without approval. Replaces any earlier ceiling. |
| `get_renewal_ceiling(subscription_id)` | Returns the ceiling as an `i128`, or `None` if none is set. |
| `approve_pending_renewal(customer, subscription_id)` | Customer (must authorize) approves the held renewal. The approved amount is charged by the next billing attempt. |

#### Parameters

| Parameter | Rule |
| --- | --- |
| `max_amount` | `> 0`. A renewal whose charge is `<= max_amount` is processed as usual. |
| `RENEWAL_APPROVAL_GRACE_SECONDS` | Fixed at 7 days (`7 * 86400`). Time a held renewal waits for approval before it enters dunning. |

#### How Renewal Approval Works

- **Hold.** When a renewal is due and its charge (after discounts and seat credit) is above the ceiling, nothing is transferred. The subscription becomes `SubscriptionStatus::AwaitingApproval` and `RenewalAwaitingApproval` is emitted. The spend limit is not charged for a held renewal.
- **Approval.** `approve_pending_renewal` marks the held renewal as approved and returns an `AwaitingApproval` subscription to `Active`. Billing then charges the approved amount on the next `execute_recurring_payment` (or `execute_recurring_payments_batch`) call. An approval given while the subscription is `InDunning` lets the next dunning retry charge the amount.
- **Grace period.** While the grace period runs, `execute_recurring_payment` returns `RenewalAwaitingApproval` and nothing is charged. If it passes with no approval, the subscription enters the dunning flow (`InDunning`), using the configured dunning backoff.
- **Dunning.** A dunning retry (`execute_recurring_payment` or `retry_failed_payment`) never charges a renewal above the ceiling that has not been approved. Such retries count as failed attempts, so the subscription is suspended once `max_retries` is reached.
- **Clearing.** After a renewal above the ceiling is charged, its approval record is removed. The next renewal above the ceiling needs a new approval.
- **Ceiling changes.** Raising or lowering the ceiling does not approve a renewal that is already held. The customer must call `approve_pending_renewal`.

#### Errors

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | Caller is not the subscription's customer |
| `BasicError::InvalidAmount` | `121` | `max_amount` is zero or negative |
| `SubscriptionError::NotFound` | `300` | No subscription with this ID |
| `SubscriptionError::NotAwaitingApproval` | `337` | `approve_pending_renewal` is called with no unapproved renewal held (the subscription is not `AwaitingApproval` or `InDunning`, or the renewal is already approved). Also returned by `execute_recurring_payment` when a held renewal has no approval record. |
| `SubscriptionError::RenewalAwaitingApproval` | `338` | `execute_recurring_payment` is called while a held renewal is still inside the grace period |

#### Events

| Event | Fields | Emitted by |
| --- | --- | --- |
| `RenewalAwaitingApproval` | `subscription_id`, `amount`, `max_amount`, `approval_deadline` | A renewal above the ceiling is held instead of charged |

### Subscription Groups

| Function                                              | Description                                                                            |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `create_subscription_group(owner, discount_bps)`      | Create a subscription group with a bundle discount in basis points. Returns `group_id`. |
| `add_to_group(owner, group_id, subscription_id)`      | Add a subscription to a group (max 20 subscriptions per group).                         |
| `remove_from_group(owner, group_id, subscription_id)` | Remove a subscription from a group.                                                    |
| `get_subscription_group(group_id)`                    | Retrieve the `SubscriptionGroup` record.                                               |
| `get_group_next_billing(group_id)`                    | Return the earliest next billing timestamp across all subscriptions in the group.      |

#### How Subscription Groups Work

Subscription groups allow grouping up to 20 subscriptions under a group owner address to apply bundle discounts across member subscriptions and enable group-level billing coordination.

**Scope & Purpose**

- **Bundle Discounts**: A group configures a discount rate in basis points (`discount_bps`). When `execute_recurring_payment` processes a member subscription, the discount is automatically applied to the billing amount: `discounted_amount = amount * (10000 - discount_bps) / 10000`.
- **Billing Coordination**: `get_group_next_billing` queries the earliest `next_payment_at` timestamp across all subscriptions in the group, enabling callers to determine when any member subscription next requires billing execution.

**Data Structure & Storage**

- Groups are represented by the `SubscriptionGroup` struct (`contracts/payment/src/lib.rs`, lines 1747–1753):
  - `group_id`: Unique `u64` identifier.
  - `owner`: `Address` of the group owner (authorized to add or remove members).
  - `subscription_ids`: `Vec<u64>` containing member subscription IDs (maximum 20).
  - `discount_bps`: `u32` discount rate in basis points (e.g. `500` for 5%, `1000` for 10%).
  - `active`: `bool` indicating whether group discounts are active (initialized to `true`).
- **Storage Keys** (`contracts/payment/src/lib.rs`, lines 75–83):
  - `DataKey::Subscription(SubscriptionKey::GroupCounter)`: Auto-incrementing counter tracking total created groups.
  - `DataKey::Subscription(SubscriptionKey::Group(group_id))`: Stores `SubscriptionGroup` record.
  - `DataKey::Subscription(SubscriptionKey::GroupMembership(subscription_id))`: Maps a subscription ID to its `group_id` (`u64`) for $O(1)$ group membership lookups.

**Group Creation & Membership Mechanics**

- **`create_subscription_group(owner, discount_bps)`** (`contracts/payment/src/lib.rs`, lines 12086–12114):
  - Authorization: Requires `owner.require_auth()`.
  - Increments `GroupCounter` starting at `1` and returns `group_id`.
  - Initializes `SubscriptionGroup` with `active: true` and an empty `subscription_ids` list.
- **`add_to_group(owner, group_id, subscription_id)`** (`contracts/payment/src/lib.rs`, lines 12132–12172):
  - Authorization: Requires `owner.require_auth()`. Rejects with `Error::Basic(BasicError::Unauthorized)` (discriminant `100`) if caller is not the group owner.
  - Group Existence: Rejects with `Error::Subscription(SubscriptionError::GroupNotFound)` (discriminant `312`) if `group_id` does not exist.
  - Capacity Limit: Rejects with `Error::Subscription(SubscriptionError::GroupSizeLimitExceeded)` (discriminant `314`) if the group already contains 20 subscriptions (`group.subscription_ids.len() >= 20`).
  - Exclusive Membership: Rejects with `Error::Subscription(SubscriptionError::AlreadyInGroup)` (discriminant `313`) if `subscription_id` is already assigned to any group (`GroupMembership(subscription_id)` exists).
  - Appends `subscription_id` to `group.subscription_ids` and sets `GroupMembership(subscription_id) -> group_id`.
- **`remove_from_group(owner, group_id, subscription_id)`** (`contracts/payment/src/lib.rs`, lines 12186–12218):
  - Authorization: Requires `owner.require_auth()`. Rejects with `Error::Basic(BasicError::Unauthorized)` (discriminant `100`) if caller is not the group owner.
  - Group Existence: Rejects with `Error::Subscription(SubscriptionError::GroupNotFound)` (discriminant `312`) if `group_id` does not exist.
  - Removes `subscription_id` from `group.subscription_ids` and deletes the `GroupMembership(subscription_id)` storage entry.
- **`get_subscription_group(group_id)`** (`contracts/payment/src/lib.rs`, lines 12227–12231):
  - Returns `Option<SubscriptionGroup>` for the given group ID.
- **`get_group_next_billing(group_id)`** (`contracts/payment/src/lib.rs`, lines 12240–12266):
  - Scans member subscriptions and returns the earliest `next_payment_at` timestamp, or `0` if the group has no member subscriptions or is not found.

**Group Pause / Cancel & State Propagation**

- **Contract Implementation Detail**: The smart contract currently **does not** implement group-level pause or cancel functions (such as `pause_subscription_group` or `cancel_subscription_group`).
- Pause (`pause_subscription`, lines 6286–6329) and cancel (`cancel_subscription`, lines 6215–6279) operate strictly on **individual subscriptions** (`subscription_id`).
- Pausing or cancelling an individual subscription updates that specific subscription's `status` (`SubscriptionStatus::Paused` or `SubscriptionStatus::Cancelled`).
- There is no automatic cascading or state propagation from groups to member subscriptions. If an individual subscription within a group is paused or cancelled, its membership mapping remains in `group.subscription_ids` unless manually removed via `remove_from_group`.
- Group discount evaluation (`get_discounted_subscription_amount`, lines 6803–6825) checks `group.active && group.discount_bps > 0`. Because `group.active` is initialized to `true` and no contract function exists to deactivate a group, the group discount remains active for all member subscriptions as long as they are active and belong to the group.

**Error Types & Discriminants**

| Error Variant | Enum Type | Discriminant | Description |
| --- | --- | --- | --- |
| `Unauthorized` | `BasicError` | `100` | Raised when a non-owner calls `add_to_group` or `remove_from_group` |
| `GroupNotFound` | `SubscriptionError` | `312` | Raised when `group_id` does not exist in contract storage |
| `AlreadyInGroup` | `SubscriptionError` | `313` | Raised when adding a subscription that already belongs to a group |
| `GroupSizeLimitExceeded` | `SubscriptionError` | `314` | Raised when attempting to add a 21st subscription to a group (limit 20) |

**Code Example**

```rust
// 1. Create a subscription group with a 10% bundle discount (1000 bps)
let group_id = client.create_subscription_group(&owner, &1000);

// 2. Add individual subscriptions to the group
client.add_to_group(&owner, &group_id, &sub_id_1);
client.add_to_group(&owner, &group_id, &sub_id_2);

// 3. Query the earliest next billing timestamp across group member subscriptions
let next_billing = client.get_group_next_billing(&group_id);

// 4. Executing recurring payment applies the 10% group discount automatically
client.execute_recurring_payment(&sub_id_1);

// 5. Remove a subscription from the group when needed
client.remove_from_group(&owner, &group_id, &sub_id_2);

// Note: Pause and cancel operate on individual subscriptions, not group-wide
client.pause_subscription(&customer, &sub_id_1);
client.cancel_subscription(&customer, &sub_id_1);
```

### Payment Channels

| Function                                                                                            | Description                                                                                                                                                                    |
| --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `open_channel(customer, merchant, token, amount, expires_at, customer_pk, challenge_window_seconds)` | Open an off-chain payment channel. `challenge_window_seconds` sets how long (in seconds) the dispute window lasts for the new three-phase settlement flow. Returns `channel_id`. |
| `initiate_settlement(channel_id, merchant_amount, nonce, signature)`                                | **Phase 1 (Issue #678)** — Begin settlement. Records a `PendingChannelSettlement` and opens the challenge window. Either party may submit a higher-nonce state during the window. |
| `challenge_settlement(channel_id, merchant_amount, nonce, signature)`                              | **Phase 2 (Issue #678)** — Replace the pending settlement with a higher-nonce signed state during the challenge window. Resets the window timer.                               |
| `finalize_settlement(channel_id)`                                                                   | **Phase 3 (Issue #678)** — Transfer funds and close the channel after the challenge window has elapsed. Reverts with `ChallengeWindowOpen` if called too early.                |
| `close_channel_cooperative(channel_id, customer_amount, merchant_amount, nonce)`                      | **(Issue #766)** — Close the channel immediately when both parties agree on the final balance. Requires auth from the customer *and* the merchant.                    |
| `settle_channel(channel_id, merchant_amount, nonce, signature)`                                     | Legacy direct settlement (no challenge window). Kept for backward compatibility.                                                                                               |
| `close_channel_expired(caller, channel_id)`                                                         | Anyone can close an expired channel, refunding the deposited balance to the customer.                                                                                          |
| `top_up_channel(customer, channel_id, amount)`                                                      | Add funds to an open channel's deposit instead of closing and reopening it. See [Channel Top-Ups](#channel-top-ups).                                                         |
| `get_channel(channel_id)`                                                                           | Retrieve the `PaymentChannel` record.                                                                                                                                          |
| `get_pending_settlement(channel_id)`                                                                | Retrieve the `PendingChannelSettlement` record if a settlement has been initiated but not yet finalized.                                                                        |

#### Challenge-Window Settlement (Issue #678)

The three-phase settlement flow allows either party to submit a newer (higher-nonce) state
before funds are released, preventing the merchant from finalising a stale off-chain state
that under-pays the customer.

1. **`initiate_settlement`** — the initiating party submits a signed state `(channel_id, merchant_amount, nonce)`. The contract records a `PendingChannelSettlement` with `window_ends_at = now + channel.challenge_window_seconds`.
2. **`challenge_settlement`** — during the window, anyone with a valid higher-nonce signature may call this to replace the pending state. The window clock resets from the moment of the challenge.
3. **`finalize_settlement`** — once `now >= window_ends_at`, anyone calls this to transfer funds and close the channel. Calling it before the window ends reverts with `FeatureError::ChallengeWindowOpen` (error `542`).

New error codes: `ChallengeWindowOpen = 542`, `ChallengeWindowClosed = 543`, `NoPendingSettlement = 544`.

New events: `SettlementInitiated { channel_id, merchant_amount, nonce, window_ends_at }`, `SettlementChallenged { channel_id, new_nonce, new_merchant_amount }`.

#### Cooperative Channel Close (Issue #766)

When both parties agree on the final balance there is no reason to wait for the dispute window to
elapse. `close_channel_cooperative` settles the channel right away.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `close_channel_cooperative` | `channel_id: u64`, `customer_amount: i128`, `merchant_amount: i128`, `nonce: u64` | `Result<(), Error>` | the channel's **customer and merchant** |

- **Both parties.** The entry point requires an authorization from the channel's customer *and* its
  merchant, so a single party can never close a channel unilaterally.
- **Conservation.** `customer_amount + merchant_amount` must equal `deposited - settled`, otherwise
  the call reverts with `FeatureError::BalanceSumMismatch` (541). Negative amounts revert with
  `BasicError::InvalidAmount` (121).
- **Nonce.** The `nonce` must be strictly greater than the channel's `settled_nonce`, otherwise the
  call reverts with `FeatureError::InvalidNonce` (514). This keeps stale off-chain states from being
  replayed.
- **Pending settlements.** A pending unilateral settlement (`initiate_settlement`) is cancelled by
  the cooperative close — the cooperative close supersedes it.
- **Outcome.** The merchant's amount is transferred to the merchant, the customer's amount is
  returned to the customer, `settled` and `settled_nonce` are updated and the channel is closed.
- **Errors.** `FeatureError::ChannelNotFound` (512), `FeatureError::ChannelClosed` (515),
  `FeatureError::InvalidNonce` (514), `FeatureError::BalanceSumMismatch` (541),
  `BasicError::InvalidAmount` (121) and `BasicError::ContractPaused` / `FunctionPaused` (116 / 117).

Emits `ChannelClosedCooperatively { channel_id, merchant_amount, customer_refund, nonce }`.

#### Channel Top-Ups

**`top_up_channel(env: Env, customer: Address, channel_id: u64, amount: i128) -> Result<(), Error>`**

Lets the customer add funds to a channel that has been drawn down, so micropayments can continue without closing it and opening a new one.

| Parameter | Type | Description |
| --- | --- | --- |
| `customer` | `Address` | The channel's customer. Must authorize; `amount` is transferred from this address. |
| `channel_id` | `u64` | The channel to top up. |
| `amount` | `i128` | Amount to add, in the channel's token. Must be `> 0`. |

- `amount` of the channel's `token` moves from the customer to the contract, and `channel.deposited` grows by `amount`. `settled`, `settled_nonce`, `expires_at` and `challenge_window_seconds` are unchanged.
- Allowed only while the channel is open and not expired. Topping up does not extend `expires_at`.

Effect on pending settlements:

- A top-up does not cancel or change a pending settlement from `initiate_settlement`. The pending `merchant_amount`, `nonce` and `window_ends_at` stay as they were.
- `finalize_settlement` splits the channel's **current** deposit. The merchant receives the pending `merchant_amount`, and the customer gets back `deposited - merchant_amount`. That means a top-up made while a settlement is pending is returned to the customer when the settlement finalizes, and the channel closes.
- To let the merchant claim against the larger deposit, submit a higher-nonce signed state with `challenge_settlement` while the window is open. Its `merchant_amount` is checked against the new `deposited`. The challenge resets the window.
- `close_channel_cooperative` must split `deposited - settled`, so the top-up is part of that total. `close_channel_expired` refunds the whole deposit, including top-ups, to the customer.

Errors:

| Error | Code | When |
| --- | --- | --- |
| `BasicError::InvalidAmount` | 121 | `amount <= 0` |
| `FeatureError::ChannelNotFound` | 512 | `channel_id` does not exist |
| `BasicError::Unauthorized` | 100 | `customer` is not the channel's customer |
| `FeatureError::ChannelClosed` | 515 | The channel was already settled or closed |
| `FeatureError::ChannelExpired` | 516 | The ledger time is past the channel's non-zero `expires_at` |
| `BasicError::ContractPaused` / `FunctionPaused` | 116 / 117 | The contract or `top_up_channel` is paused |

The token transfer itself can also fail, for example on insufficient balance, and that reverts the call.

Emits `ChannelToppedUp { channel_id, amount, new_deposited }`.

```bash
# Customer adds 5 USDC to channel 2
stellar contract invoke --id $CONTRACT_ID --source $CUSTOMER_KEY \
  -- top_up_channel \
  --customer $CUSTOMER_ADDRESS \
  --channel_id 2 \
  --amount 5000000
```

### Split Payments

| Function                                                                              | Description                                                                                         |
| ------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------- |
| `create_split_payment(customer, merchant, amount, token, recipients)`                 | Create a payment that will be distributed among multiple recipients by `fixed_amount` and/or `share_bps`. |
| `execute_split_settlement(admin, payment_id)`                                         | Distribute a completed split payment's funds to all recipients.                                     |
| `get_split_config(payment_id)`                                                        | Retrieve the `PaymentSplitConfig` for a split payment.                                              |
| `set_min_split_amount(admin, min_amount)`                                             | Set the minimum amount required to create a split payment.                                          |
| `get_min_split_amount()`                                                              | Return the current minimum split payment amount.                                                    |

**`SplitRecipient` fields**

| Field          | Type          | Description                                                                                                                 |
| -------------- | ------------- | --------------------------------------------------------------------------------------------------------------------------- |
| `address`      | `Address`     | Recipient address. The customer cannot be a recipient.                                                                      |
| `share_bps`    | `u32`         | Share of the remainder in basis points. bps shares across all recipients must total 10000. Must be `0` for fixed recipients. |
| `fixed_amount` | `Option<i128>` | `Some(amount)` for a fixed-amount recipient (paid first, must be `> 0`); `None` for a bps recipient.                        |

Fixed amounts are carved out of `amount` first and their total must not exceed `amount`. bps shares are then applied to the remainder (`amount` minus the fixed total). Rounding dust from the bps calculation is not transferred, as before. Bps-only splits (`fixed_amount: None` everywhere) behave exactly as before.

Errors specific to fixed amounts (`FeatureExtError`): `InvalidFixedAmount` (553) when a fixed amount is `<= 0` or combined with a non-zero `share_bps`; `FixedAmountsExceedTotal` (554) when the fixed amounts exceed `amount`.

Split payments emit no dedicated events; see [Split Payment Events](#split-payment-events).

### Batch Payments

| Function                                            | Description                                                                      |
| --------------------------------------------------- | -------------------------------------------------------------------------------- |
| `create_batch_payment(customer, entries)`           | Create multiple payments in a single transaction. Returns a list of payment IDs. |
| `complete_batch_payment(admin, payment_ids)`        | Complete multiple payments in a single transaction.                              |
| `cancel_batch_payment(caller, payment_ids)`         | Cancel multiple payments in a single transaction.                                |
| `create_payment_batch_optimized(customer, entries)` | Optimized variant of batch creation that minimises ledger operations.            |
| `get_batch_gas_estimate(entries)`                   | Estimate the ledger units required for a batch payment operation.                |

### Payment Forwarding

| Function                                              | Description                                                                            |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------- |
| `set_payment_forward(merchant, forward_to, forward_bps)` | Configure a merchant's payments to forward `forward_bps` basis points to `forward_to`. |
| `remove_payment_forward(merchant)`                    | Remove the forwarding configuration for a merchant.                                    |
| `get_forward_config(merchant)`                        | Retrieve the `PaymentForwardConfig` for a merchant.                                    |
| `set_max_forward_depth(admin, max_depth)`             | Set the maximum forward-chain depth checked by the loop guard (see below).             |
| `get_max_forward_depth()`                             | Return the configured maximum forward depth, or `5` if never set.                      |

#### How Payment Forwarding Works

Payment forwarding lets a merchant automatically route a fixed percentage of every
completed payment to a third-party address (`forward_to`), in addition to the normal
merchant settlement. It is configured per-merchant and applied automatically at payment
completion — integrators do not need to do anything special when calling `complete_payment`.

**Who can set up a forward**

- `set_payment_forward` and `remove_payment_forward` are authorized by the **merchant
  themselves** via `require_auth()` on the `merchant` argument. The admin does **not**
  configure forwarding on a merchant's behalf.
- The caller must be the merchant whose address will be the source of the forward. The
  `forward_to` address is unconstrained (it may be any address, including another merchant
  or an external wallet).
- The supplied `forward_bps` must be between `1` and `10000` (inclusive); `0` and values
  above `10000` revert with `InvalidForwardBps`. A value of `10000` forwards the entire
  merchant net amount.

**Cycle / depth protection**

- Forwarding chains are validated to prevent infinite transfer loops. When a forward is
  set, the contract walks the existing forward chain beginning at `forward_to` up to a
  maximum depth (default `5`, configurable via `set_max_forward_depth`, below). If the
  chain eventually returns to the configuring `merchant`, or exceeds the maximum depth,
  the call reverts with `ForwardLoop`. This means a merchant cannot configure a forward
  that would route funds back to itself (directly or transitively).

**`set_max_forward_depth(admin: Address, max_depth: u32) -> Result<(), Error>`**

Admin-only. Requires `admin.require_auth()` and `admin` to be a member of the
`MultiSigConfig` admin set (`Error::Basic(BasicError::Unauthorized)` otherwise;
`Error::Basic(BasicError::MultiSigNotInitialized)` if multi-sig was never configured).
Also fails with `BasicError::ContractPaused` (116) or `FunctionPaused` (117) if the
contract or `set_max_forward_depth` is paused. Stores `max_depth` as the new
`MaxForwardDepth` config value used by the loop guard above. Emits no event.

| Parameter | Type | Description |
| --- | --- | --- |
| `admin` | `Address` | A member of the multi-sig admin set. Must authorize. |
| `max_depth` | `u32` | Number of forward hops `set_payment_forward` walks before treating the chain as too long. Any value is accepted. |

- The depth is only checked when `set_payment_forward` runs. Forwards that already exist are not re-checked when the limit changes.
- `max_depth = 0` skips the chain walk. Only `forward_to`'s own config is checked, so a merchant forwarding to itself is no longer caught. Use at least `1`.
- When the walk hits the limit, or finds the configuring merchant in the chain, `set_payment_forward` fails with `FeatureError::ForwardLoop` (536).

**`get_max_forward_depth(env: Env) -> u32`**

No parameters, no auth. Returns the stored `MaxForwardDepth`, or `5` if it was never set.

```bash
stellar contract invoke --id $CONTRACT_ID --source $ADMIN_KEY \
  -- set_max_forward_depth \
  --admin $ADMIN_ADDRESS \
  --max_depth 3

stellar contract invoke --id $CONTRACT_ID -- get_max_forward_depth
# → 3
```

**Do fees apply to forwarding?**

- Forwarding does **not** add a separate forwarding fee. The platform fee is deducted
  first from the gross charged amount (via `deduct_fee`), producing the merchant's net
  amount. The forwarded portion is calculated only from that **post-fee net amount**:
  `forward_amount = merchant_net_amount * forward_bps / 10000`.
- `forward_to` therefore receives a share of the merchant's already-fee-reduced proceeds;
  the platform fee is never double-charged on the forwarded amount. The merchant keeps the
  remainder (`merchant_net_amount - forward_amount`).
- If `forward_amount` computes to `0` (e.g. a tiny net amount with a small `forward_bps`),
  no transfer and no `PaymentForwarded` event occurs, but the payment still completes.

**Interaction with merchant pause state**

- `set_payment_forward` / `remove_payment_forward` are guarded only by the **contract-wide
  pause** (`require_not_paused`). They are **not** blocked by a per-merchant pause
  (`require_merchant_not_paused` is not enforced for these functions), so a paused merchant
  can still configure or remove its forwarding settings. If the contract is globally paused
  or the individual function is paused, these calls revert.
- Forwarding is applied inside `complete_payment`, which also only checks the contract-wide
  pause — **not** the merchant pause — so a paused merchant's *already-created* pending
  payments still complete and still forward as configured.
- However, a paused merchant **cannot receive new payments**: `create_payment` enforces
  `require_merchant_not_paused`, so no new payment (and therefore no new forwarding event)
  can be created while the merchant is paused. In practice, forwarding only fires on
  payments created before the merchant was paused.
- If a merchant's forwarding config is removed or the `forward_to` address is later paused,
  removal simply stops future forwards; it does not retroactively affect completed payments.

### Referral Commissions (Issue #961)

| Function                                                                                                                             | Description                                                                                       |
| ------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| `set_referral_program(merchant, commission_bps, duration_seconds)`                                                                   | Configure the merchant's referral programme: commission rate and window after a customer's first referral. |
| `create_payment_with_referrer(customer, merchant, amount, token, currency, expiration_duration, metadata, referrer)`                 | Create a payment credited to `referrer`. Takes the same arguments as `create_payment`, plus `referrer`. |

#### How Referral Commissions Work

- `set_referral_program` is authorized by the **merchant** (`require_auth()`) and is guarded
  by the contract-wide pause only. `commission_bps` must be between `1` and `10000`
  (`InvalidBps` otherwise), and `duration_seconds` must be positive (`InvalidInterval`
  otherwise). Calling it again replaces the programme for future payments.
- The programme starts with a customer's **first** referral to the merchant. The first
  `create_payment_with_referrer` call for a `(merchant, customer)` pair records the referrer
  and the start time. Later calls for that customer keep the original referrer and do not
  restart the window.
- A payment created at or before `started_at + duration_seconds` snapshots the referrer and
  the `commission_bps` in effect at creation. Payments created after the window, and payments
  created with plain `create_payment` (or `create_payment_for`), earn no commission.
- Commission is `base * commission_bps / 10000`, where `base` is the merchant's share:
  the net amount after the platform fee (and after any auto-escrow carve-out for immediate
  settlements). It is paid from the contract to the referrer when the payment completes, and
  it is deducted from the merchant's settlement. Rolling reserve and payment forwarding apply
  to what remains. A commission that rounds to `0` produces no transfer and no event.
- The referrer cannot be the customer or the merchant (`InvalidReferrer`).
- Commission is not clawed back if the payment is refunded after it completes.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::InvalidInterval` | `124` | `set_referral_program`: `duration_seconds` is `0` |
| `BasicError::InvalidBps` | `125` | `set_referral_program`: `commission_bps` is `0` or above `10000` |
| `FeatureExtError::ReferralProgramNotFound` | `553` | `create_payment_with_referrer`: the merchant has no referral programme |
| `FeatureExtError::InvalidReferrer` | `554` | `create_payment_with_referrer`: the referrer is the customer or the merchant |

Emits `ReferralCommissionPaid` (`payment_id`, `merchant`, `referrer`, `commission_amount`)
from `complete_payment` (and the other completion paths) when a commission is paid.

### Routing

| Function                                                                        | Description                                                                  |
| ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| `get_optimal_route(customer, merchant)`                                         | Return the recommended token and path for a payment between the two parties. |
| `execute_routed_payment(customer, merchant, amount, token, currency, metadata)` | Create a payment using the optimal route determined by `get_optimal_route`.  |

### Large Payment Multi-sig

| Function                                        | Description                                                              |
| ----------------------------------------------- | ------------------------------------------------------------------------ |
| `set_large_payment_threshold(admin, threshold)` | Set the amount above which a payment requires multi-sig approval.        |
| `get_large_payment_threshold()`                 | Return the current large-payment threshold.                              |
| `propose_large_payment(admin, payment_id)`      | Submit a multi-sig proposal to approve a large payment.                  |
| `approve_large_payment(approver, payment_id)`   | Add an approval signature to a large-payment proposal.                   |
| `execute_large_payment(payment_id)`             | Execute a large payment once the required approvals have been collected. |
| `get_large_payment_proposal(payment_id)`        | Retrieve the `LargePaymentProposal` for a pending large payment.         |

### Multi-sig Admin Governance

| Function                                       | Description                                                                        |
| ---------------------------------------------- | ---------------------------------------------------------------------------------- |
| `get_multisig_config()`                        | Return the current multi-sig configuration (admin list, required signatures, TTL). |
| `propose_action(admin, action, payload)`       | Propose an admin action that requires multi-sig approval.                          |
| `approve_action(approver, proposal_id)`        | Approve a pending admin proposal.                                                  |
| `execute_action(proposal_id)`                  | Execute an approved admin proposal.                                                |
| `reject_action(rejecter, proposal_id)`         | Reject (veto) an admin proposal.                                                   |
| `add_admin(caller, new_admin)`                 | Add a new admin to the multi-sig list.                                             |
| `remove_admin(caller, admin)`                  | Remove an admin from the multi-sig list.                                           |
| `update_required_signatures(caller, required)` | Change the number of signatures required to execute a proposal.                    |

### Merchant Verification

| Function                                                  | Description                                         |
| --------------------------------------------------------- | --------------------------------------------------- |
| `set_merchant_verification_level(admin, merchant, level)` | Assign a verification tier to a merchant.           |
| `get_merchant_verification_level(merchant)`               | Return the verification level of a merchant.        |
| `set_verification_tier_limits(admin, tier, limits)`       | Configure per-tier payment limits.                  |
| `get_tier_limits(tier)`                                   | Return the limits for a specific verification tier. |

### Merchant Registry (Issue #669)

Merchants can onboard with an on-chain profile, and admins can deactivate them. Enforcement is opt-in: while `require_registered_merchants` is off (the default), any address can still be paid exactly as before, whether registered, unregistered or deactivated.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `register_merchant` | `merchant: Address`, `name: String`, `metadata_hash: BytesN<32>` | `Result<(), Error>` | `merchant` |
| `update_merchant_profile` | `merchant: Address`, `name: String`, `metadata_hash: BytesN<32>` | `Result<(), Error>` | `merchant` |
| `deactivate_merchant` | `admin: Address`, `merchant: Address` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `reactivate_merchant` | `admin: Address`, `merchant: Address` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `get_merchant` | `merchant: Address` | `Option<MerchantProfile>` (`None` if unregistered) | — |
| `set_require_registered_merchants` | `admin: Address`, `required: bool` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `get_require_registered_merchants` | — | `bool` (default `false`) | — |

- **Registering.** `name` must be 1–64 bytes (`MAX_MERCHANT_NAME_LEN`); `metadata_hash` commits to an off-chain profile document (logo, website, contact details). New profiles are `active`. A merchant can register once; a deactivated merchant cannot re-register and must be reactivated by an admin.
- **Updating.** Replaces `name` and `metadata_hash` and bumps `updated_at`. Allowed for deactivated merchants too; it never changes `active`.
- **Deactivating / reactivating.** Admin-only toggles of `active`. Deactivation is independent of `pause_merchant`: a paused merchant is blocked regardless of the flag, a deactivated merchant only while the flag is on.
- **Enforcement.** With `require_registered_merchants` on, the merchant must have a profile and be `active` in: `create_payment`, `create_escrowed_payment`, `create_conditional_payment`, `create_batch_payment`, `create_payment_batch_optimized` (per entry, reported in `BatchResult.error_code`), `create_payment_request`, `pay_payment_request`, `schedule_payment`, `create_subscription`, `create_metered_subscription`, `execute_recurring_payment` (including dunning retries), `open_channel` and `create_split_payment`. Already-created payments, escrowed scheduled payments and open channels can still be completed, executed, settled, cancelled or refunded.
- **Pausing.** `register_merchant` and `update_merchant_profile` honour the contract pause and their own function pauses.

`MerchantProfile` fields: `merchant`, `name`, `metadata_hash`, `active`, `registered_at`, `updated_at`.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `deactivate_merchant` / `reactivate_merchant` / `set_require_registered_merchants`: caller is not an admin |
| `BasicError::ContractPaused` / `FunctionPaused` | `116` / `117` | `register_merchant` / `update_merchant_profile`: the contract or function is paused |
| `PaymentError::InvalidStatus` | `201` | `reactivate_merchant`: the merchant is already active |
| `PaymentError::MerchantAlreadyRegistered` | `240` | `register_merchant`: the merchant already has a profile |
| `PaymentError::MerchantNotRegistered` | `241` | `update_merchant_profile` / `deactivate_merchant` / `reactivate_merchant`: no profile. Payment paths: the flag is on and the merchant is unregistered |
| `PaymentError::MerchantInactive` | `242` | `deactivate_merchant`: already deactivated. Payment paths: the flag is on and the merchant is deactivated |
| `PaymentError::InvalidMerchantName` | `243` | `register_merchant` / `update_merchant_profile`: `name` is empty or longer than 64 bytes |

Emits `MerchantRegistered`, `MerchantProfileUpdated`, `MerchantDeactivated`, `MerchantReactivated` and `RequireRegisteredMerchantsSet` (see [Merchant Registry Events](#merchant-registry-events)).

### Merchant Categories and Category Fee Rates (Issue #962)

Admins can assign a registered merchant a numeric category (for example a high-risk group such as travel or digital goods) and set a platform fee rate per category. A merchant in a category with a rate pays that rate instead of the base rate from `set_fee_config`. Tier discounts and fee waivers still apply on top.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `set_merchant_category` | `admin: Address`, `merchant: Address`, `category: u32` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `get_merchant_category` | `merchant: Address` | `Option<u32>` (`None` if unset) | — |
| `set_category_fee_bps` | `admin: Address`, `category: u32`, `fee_bps: u32` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `get_category_fee_bps` | `category: u32` | `Option<u32>` (`None` if unset) | — |
| `get_merchants_by_category` | `category: u32`, `offset: u64`, `limit: u64` | `Vec<Address>` (one page, empty past the end) | — |

- **Assigning.** Setting a merchant's category replaces any previous one and emits `MerchantCategorySet`. Setting the category it already has does nothing and emits nothing.
- **Rates.** `fee_bps` is at most `10000`; `0` is a valid rate (no platform fee for that category). A merchant whose category has no rate, or who has no category, pays the base rate.- **Listing.** `get_merchants_by_category` pages through the merchants of one category. Order is not guaranteed: when a merchant leaves a category, the category's last merchant takes its place.
- **Scope.** The category rate is used by `get_effective_fee_bps`. `get_effective_fee_for_payment` still uses the base rate.
- **Storage.** The category is kept beside the merchant profile rather than inside `MerchantProfile`, so profiles stored before this feature keep decoding unchanged.

**Errors:**
- `BasicError::Unauthorized` (100) — the caller is not a multi-sig admin.
- `PaymentError::MerchantNotRegistered` (241) — `set_merchant_category`: the merchant has no profile.
- `BasicError::InvalidBps` (125) — `set_category_fee_bps`: `fee_bps` exceeds `10000`.

**Events:** `set_merchant_category` emits `MerchantCategorySet` (`merchant`, `category`).

### Platform Fee Promotions (Issue #958)

Admins can schedule a time-bound platform fee rate, for example a launch promotion at 0.5% for a month, without changing the base rate from `set_fee_config` and without a later manual revert.

| Function | Parameters | Returns | Must authorize |
| --- | --- | --- | --- |
| `schedule_fee_promotion` | `admin: Address`, `fee_bps: u32`, `starts_at: u64`, `ends_at: u64` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `cancel_fee_promotion` | `admin: Address` | `Result<(), Error>` | `admin` (multi-sig admin) |
| `get_fee_promotion` | — | `Option<FeePromotion>` (`None` if none is scheduled) | — |

- **Window.** The promotion applies while `starts_at <= ledger timestamp < ends_at`. Outside the window the base rate applies again automatically.
- **Rates.** `fee_bps` is at most `10000`. Inside the window `get_effective_fee_bps` uses the promotional rate in place of the base rate. If the merchant has a category rate (#962) that is lower, the category rate is used. Tier discounts and fee waivers still apply on top.
- **Scheduling.** Only one promotion exists at a time. Scheduling replaces any promotion already scheduled.
- **Cancelling.** `cancel_fee_promotion` removes the scheduled promotion, including one currently in its window.
- **Scope.** As with category rates, the promotion is used by `get_effective_fee_bps`. `get_effective_fee_for_payment` still uses the base rate.

**Errors:**
- `BasicError::Unauthorized` (100) — the caller is not a multi-sig admin.
- `BasicError::InvalidBps` (125) — `schedule_fee_promotion`: `fee_bps` exceeds `10000`.
- `FeatureExtError::InvalidFeePromotion` (553) — `schedule_fee_promotion`: `starts_at >= ends_at`, or `ends_at` is not in the future.
- `FeatureExtError::FeePromotionNotFound` (554) — `cancel_fee_promotion`: no promotion is scheduled.

**Events:**

| Event | Topic Name | Payload Fields | Fires When |
| --- | --- | --- | --- |
| `FeePromotionScheduled` | `FeePromotionScheduled` | `fee_bps`, `starts_at`, `ends_at`, `scheduled_by` | `schedule_fee_promotion()` stores a promotion |
| `FeePromotionCancelled` | `FeePromotionCancelled` | `cancelled_by` | `cancel_fee_promotion()` removes the promotion |

### Payout Schedules

| Function                                                 | Description                                                          |
| -------------------------------------------------------- | -------------------------------------------------------------------- |
| `set_payout_schedule(merchant, frequency, token, min_payout_amount)` | Configure how frequently accumulated merchant balances are paid out, and the minimum balance a scheduled payout must reach (Issue #954). |
| `get_payout_schedule(merchant)`                          | Return the `PayoutSchedule` for a merchant.                          |
| `get_min_payout_amount(merchant)`                        | Return the minimum payout threshold for a merchant, `0` if none is set (Issue #954). |
| `trigger_scheduled_payout(merchant)`                     | Execute a pending scheduled payout for a merchant.                   |
| `get_accumulated_balance(merchant)`                      | Return a merchant's accumulated but not-yet-paid-out balance.        |
| `hold_merchant_payouts(admin, merchant, reason_code)`    | Hold all payouts for a merchant under review (Issue #963). Payments are still accepted; settlements accumulate instead of transferring. |
| `release_merchant_payouts(admin, merchant)`              | Release a payout hold placed by `hold_merchant_payouts` (Issue #963). |

**Payout hold (Issue #963).** `hold_merchant_payouts` is admin-only (a multi-sig admin, like `pause_merchant`) and needs an existing payout schedule, because held funds accumulate in it. While held:

- Settlements are added to `get_accumulated_balance` even when the schedule frequency is `Immediate`. The hold applies to the schedule's token; settlements in other tokens are not held.
- `trigger_scheduled_payout` returns `PayoutsHeld`.
- Payment forwarding is deferred, as for non-immediate schedules.
- `release_rolling_reserve` returns `PayoutsHeld` and leaves reserve slices in place.

`reason_code` is a caller-defined `u32` recording why the hold was placed. It is included in the `MerchantPayoutsHeld` event and is not otherwise interpreted.

| Error | Code | Raised by |
| --- | --- | --- |
| `Basic(Unauthorized)` | `100` | `hold_merchant_payouts`, `release_merchant_payouts`: caller is not a multi-sig admin |
| `Payment(PayoutScheduleNotFound)` | `218` | `hold_merchant_payouts`: the merchant has no payout schedule |
| `FeatureExt(PayoutsHeld)` | `554` | `trigger_scheduled_payout`, `release_rolling_reserve`: the merchant's payouts are held |
| `FeatureExt(PayoutsAlreadyHeld)` | `555` | `hold_merchant_payouts`: the merchant's payouts are already held |
| `FeatureExt(PayoutsNotHeld)` | `556` | `release_merchant_payouts`: the merchant's payouts are not held |

#### Minimum Payout Threshold (Issue #954)

`set_payout_schedule` takes a `min_payout_amount` (base token units) that stops low-volume merchants from paying transaction fees on tiny scheduled payouts.

- When `trigger_scheduled_payout` runs and the accumulated balance is below the threshold, nothing is transferred. The balance stays in `get_accumulated_balance`, the schedule rolls forward by one period, and the call returns `Ok(())`.
- A balance equal to the threshold is paid out. A threshold of `0` disables the check, so the existing payout behaviour is unchanged.
- Schedules created before this feature have no threshold and behave as `0`.
- `min_payout_amount` must not be negative. Setting a schedule replaces the previous threshold.
- Immediate settlements and `release_rolling_reserve` are not affected by the threshold.

| Error | Code | Raised by |
| --- | --- | --- |
| `FeatureExt(InvalidMinPayoutAmount)` | `557` | `set_payout_schedule`: `min_payout_amount` is negative |

`trigger_scheduled_payout` emits `PayoutDeferred` with the `merchant`, `token`, the deferred `amount` and the `min_payout_amount` when it skips a payout.

#### Payout Splits (Issue #956)

A merchant with partners or separate treasury wallets can split its payouts in a given token across several addresses, so funds no longer need to be moved manually after each payout.

| Function                                          | Description                                                                 |
| ------------------------------------------------- | --------------------------------------------------------------------------- |
| `set_payout_split(merchant, token, recipients)`   | Split payouts of `token` across `recipients`, a `Vec<(Address, u32 bps)>`. |
| `get_payout_split(merchant, token)`               | Return the `(address, share_bps)` recipients for a merchant's token, or `None`. |

- `recipients` holds at most 10 entries. Each share must be above zero and the shares must sum to `10000` bps.
- The split applies to every payout of that token to the merchant: `trigger_scheduled_payout`, immediate settlements and `release_rolling_reserve`. Each payout produces one token transfer per recipient.
- The last recipient receives any rounding remainder, so the full amount is always paid out.
- Setting a split replaces any previous split for the same merchant and token. The split is keyed by token, so other tokens still pay the merchant directly.
- `set_payout_split` requires the merchant's authorization.

| Error | Code | Raised by |
| --- | --- | --- |
| `Feature(TooManyRecipients)` | `519` | `set_payout_split`: more than 10 recipients |
| `Feature(InvalidSplitShares)` | `518` | `set_payout_split`: no recipients, a zero share, or shares not summing to `10000` |

`set_payout_split` emits `PayoutSplitSet` with the merchant, token and recipient count.

### Per-Merchant Default Payment Expiry (Issue #672)

Merchants can set a default expiry duration that is automatically applied to payments created with `expiration_duration == 0`.

| Function | Parameters | Description |
| --- | --- | --- |
| `set_default_payment_expiry(merchant, seconds)` | `merchant: Address` (must authorize); `seconds: u64` | Set the merchant's default expiry in seconds. Pass `0` to clear the default. Emits `MerchantDefaultExpirySet`. |
| `get_default_payment_expiry(merchant)` | `merchant: Address` | Returns the configured default in seconds, or `0` if none is set. |

**Errors:** `BasicError::ContractPaused` (116) if the contract is paused.

### Payment Lifecycle Notification Hooks (Issue #674)

Subscriber contracts can register to receive a callback whenever a payment reaches a specific lifecycle state. This mirrors the refund contract's notification hook design.

| Function | Parameters | Description |
| --- | --- | --- |
| `register_payment_hook(subscriber, events)` | `subscriber: Address` (must authorize); `events: Vec<PaymentEventType>` | Register `subscriber` to be called for each of the listed `PaymentEventType` values (`Created`, `Completed`, `Refunded`, `Cancelled`). The subscriber must expose a `ping()` function. Returns the new `hook_id`. |
| `deregister_payment_hook(subscriber, hook_id)` | `subscriber: Address`; `hook_id: u64` | Deactivate a previously registered hook. Only the original subscriber may call this. |
| `get_payment_hooks(event_type)` | `event_type: PaymentEventType` | Return all active hooks registered for `event_type`. |

**Subscriber interface:** the subscriber contract must implement `on_payment_event(event_type: PaymentEventType, payment_id: u64)`. A panic or error inside the subscriber does **not** revert the payment — the contract emits `PaymentHookInvocationFailed` and continues.

**Limits:** at most **10** active hooks per event type.

**Errors:**
- `PaymentError::NoEventsSpecified` (234) — `events` is empty.
- `PaymentError::InvalidHookAddress` (233) — subscriber does not respond to `ping()`.
- `PaymentError::MaxHooksPerEventReached` (230) — 10 hooks already registered for one of the requested events.
- `PaymentError::HookNotFound` (231) — `hook_id` does not exist.
- `PaymentError::HookNotOwnedBySubscriber` (232) — caller is not the hook's subscriber.

### Finality Delay

| Function                                         | Description                                                           |
| ------------------------------------------------ | --------------------------------------------------------------------- |
| `configure_finality_delay(admin, delay_seconds)` | Set a holding period before merchant settlements are finalised.       |
| `get_finality_config()`                          | Return the current finality delay configuration.                      |
| `finalize_pending_settlement(payment_id)`        | Release a settlement that has passed its finality delay.              |
| `get_pending_settlements(merchant)`              | List all settlements waiting out their finality delay for a merchant. |

### Rolling Reserve

New merchants carry the highest refund and chargeback risk. A rolling reserve holds back part of each of a merchant's settlements and pays each held slice out once its hold period has passed.

| Function | Parameters | Returns | Auth |
| --- | --- | --- | --- |
| `set_rolling_reserve` | `admin: Address`, `merchant: Address`, `bps: u32`, `hold_seconds: u64` | `Result<(), Error>` | multisig admin |
| `get_rolling_reserve` | `merchant: Address` | `Option<RollingReserveConfig>` (`bps`, `hold_seconds`; `None` when disabled) | — |
| `get_rolling_reserve_held` | `merchant: Address`, `token: Address` | `i128` — amount of `token` currently held (`0` if none) | — |
| `get_rolling_reserve_slices` | `merchant: Address` | `Vec<RollingReserveSlice>` (`token`, `amount`, `held_at`, `release_at`), oldest first, up to `MAX_RESERVE_RELEASE_SLICES` (50) | — |
| `release_rolling_reserve` | `merchant: Address` | `Result<u32, Error>` (number of slices released) | anyone |

**Withholding.** While a reserve is configured, `bps` basis points of every settlement paid to the merchant are kept in the contract as a slice that becomes releasable `hold_seconds` later. This applies to every settlement that goes through the standard payout path: `complete_payment` (including payouts accumulated under a payout schedule), `execute_scheduled_payment`, completing a partially paid payment, and `finalize_pending_settlement` for finality-delayed settlements (withheld when the settlement is finalised). Platform fees are taken first, so the reserve applies to the merchant's net proceeds (plus any tip). When payment forwarding is active, the forwarded share is computed on the amount actually paid out. Payment-channel settlements are not affected.

**Releasing.** `release_rolling_reserve` pays out held slices whose `release_at` has passed, oldest first, grouped into one transfer per token. It stops at the first slice that is still on hold, so a slice is never released before its own `release_at`, even if a shorter hold was configured later. It releases at most 50 slices per call; call it again to release more. Anyone may call it: funds always go to the merchant.

**Changing or disabling.** Setting a new `bps` or `hold_seconds` only affects later settlements. Passing `bps = 0` disables the reserve for future settlements (`hold_seconds` is ignored). Disabling does **not** release funds already held early: each held slice stays in the contract until its original `release_at`, and it is then released with `release_rolling_reserve` as usual.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `set_rolling_reserve`: caller is not a multisig admin |
| `BasicError::MultiSigNotInitialized` | `111` | `set_rolling_reserve`: the contract has no multisig config |
| `FeatureExtError::InvalidRollingReserve` | `551` | `set_rolling_reserve`: `bps > 10_000`, or `bps > 0` with `hold_seconds == 0` |
| `FeatureExtError::NoReleasableReserve` | `552` | `release_rolling_reserve`: no held slice has reached its release time |
| `FeatureExtError::InvalidFixedAmount` | `553` | `create_split_payment`: a recipient's `fixed_amount` is `<= 0`, or combined with a non-zero `share_bps` |
| `FeatureExtError::FixedAmountsExceedTotal` | `554` | `create_split_payment`: the sum of fixed amounts exceeds `amount` |

`release_rolling_reserve` also fails with `ContractPaused` / `FunctionPaused` while the contract or the function is paused.

| Event | Topic Name | Payload Fields | Fires When |
| --- | --- | --- | --- |
| `RollingReserveSet` | `rolling_reserve_set` | `merchant`, `bps`, `hold_seconds` | `set_rolling_reserve()` sets, changes or disables a reserve |
| `RollingReserveWithheld` | `rolling_reserve_withheld` | `merchant`, `token`, `amount`, `release_at` | A settlement is paid and part of it is withheld |
| `RollingReserveReleased` | `rolling_reserve_released` | `merchant`, `token`, `amount` | `release_rolling_reserve()` pays out held funds (once per token) |

### Fee Management

| Function                                            | Description                                                                        |
| --------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `set_fee_config(admin, fee_config)`                 | Set platform-wide fee tiers and basis-point rates.                                 |
| `get_fee_config()`                                  | Return the current `FeeConfig`.                                                    |
| `calculate_fee(amount, merchant, customer, currency, token)` | Calculate the fee for a given amount, merchant tier and token rate.       |
| `set_token_fee_bps(admin, token, fee_bps)`          | Set a per-token platform fee rate that overrides the global rate.                  |
| `remove_token_fee_bps(admin, token)`                | Remove a token's fee rate so it falls back to the global rate.                     |
| `get_token_fee_bps(token)`                          | Return the platform fee rate for a token (the global rate if unset).               |
| `get_merchant_fee_record(merchant)`                 | Return a merchant's cumulative fee payment record.                                 |
| `get_merchant_tier(merchant)`                       | Return the fee tier for a merchant based on volume.                                |
| `manually_set_merchant_tier(admin, merchant, tier)` | Override a merchant's fee tier manually.                                           |
| `get_tier_thresholds()`                             | Return the volume thresholds that trigger each fee tier.                           |
| `set_tier_thresholds(admin, thresholds)`            | Set the volume thresholds for fee tier promotions.                                 |
| `get_accumulated_fees()`                            | Return the total platform fees accumulated in the contract.                        |
| `withdraw_fees(admin, amount)`                      | Withdraw accumulated platform fees.                                                |
| `grant_fee_waiver(admin, merchant, config)`         | Grant a merchant a temporary or permanent fee waiver.                              |
| `revoke_fee_waiver(admin, merchant)`                | Revoke a merchant's fee waiver.                                                    |
| `get_fee_waiver(merchant)`                          | Return a merchant's `FeeWaiver` record if one exists.                              |
| `set_merchant_fee_override(admin, merchant, fee_bps, expires_at)` | Set a negotiated fee rate that replaces the merchant's tier rate until `expires_at`. |
| `get_merchant_fee_override(merchant)`              | Return the merchant's active `MerchantFeeOverride`, or `None` if unset or expired. |
| `get_effective_fee_bps(merchant)`                   | Return the effective fee in basis points for a merchant after applying any active fee override (otherwise the tier discount) and any waiver. |
| `configure_fee_rebate(admin, config)`               | Configure volume-based fee rebate thresholds.                                      |
| `get_rebate_accrual(merchant)`                      | Return a merchant's accrued rebate balance.                                        |
| `claim_fee_rebate(merchant)`                        | Merchant claims their accrued fee rebate.                                          |
| `set_sweep_recipient(admin, recipient)`             | Set the address that receives platform fee sweeps.                                 |
| `sweep_platform_fees(admin)`                        | Transfer all accumulated platform fees to the sweep recipient.                     |
| `get_sweep_history(limit)`                          | Return the most recent fee sweep records.                                          |
| `get_sweepable_balance()`                           | Return the balance available for sweeping.                                         |
| `set_risk_fee_config(admin, config)`                | Configure risk-score-based fee surcharges.                                         |
| `get_effective_fee_for_payment(payment_id)`         | Return the effective fee that would apply to a specific payment.                   |
| `calculate_risk_score(customer, merchant, amount)`  | Compute a fraud-risk score for a potential payment.                                |

#### Per-Token Platform Fee Rates (Issue #959)

Stablecoins and volatile assets carry different risk and cost, so the platform rate can differ per token. `set_token_fee_bps(admin, token, fee_bps)` sets a rate for one token. `calculate_fee` and the completion path (`complete_payment`) both resolve the base rate through the same lookup: the token's rate if set, otherwise `FeeConfig::fee_bps`. Merchant tier discounts and fee overrides are then applied on top of that base rate as before.

`remove_token_fee_bps(admin, token)` clears a token's rate so it falls back to the global rate. `get_token_fee_bps(token)` returns the rate that applies to the token right now.

- `fee_bps` must be between `1` and `10000` (`BasicError::InvalidBps`).
- Only multisig admins may call `set_token_fee_bps` or `remove_token_fee_bps` (`BasicError::Unauthorized`).
- `calculate_fee` takes the `token` as its last argument so quotes use the same rate as the charge.

| Error | Code | When |
| --- | --- | --- |
| `FeatureExtError::TokenFeeBpsNotSet` | `556` | `remove_token_fee_bps`: no rate is set for the token |

Emits `TokenFeeBpsSet` (`token`, `fee_bps`) from `set_token_fee_bps()` and `TokenFeeBpsRemoved` (`token`) from `remove_token_fee_bps()`.

#### Merchant Fee Override

`set_merchant_fee_override(admin, merchant, fee_bps, expires_at)` sets a negotiated fee rate for an enterprise merchant. While active, `fee_bps` replaces the tier-derived rate (the platform rate after tier discount) in `get_effective_fee_bps`; fee waivers still apply on top. The override is active while the ledger timestamp is at or before `expires_at`; afterwards the merchant falls back to their tier rate. Setting a new override replaces the existing one.

- `fee_bps` must be between `1` and `10000` (`BasicError::InvalidBps`).
- `expires_at` must be later than the current ledger timestamp (`FeatureExtError::InvalidFeeOverrideExpiry`).
- Only multisig admins may call it (`BasicError::Unauthorized`).

| Error | Code | When |
| --- | --- | --- |
| `FeatureExtError::InvalidFeeOverrideExpiry` | `555` | `set_merchant_fee_override`: `expires_at` is not in the future |

Emits `MerchantFeeOverrideSet` (`merchant`, `fee_bps`, `expires_at`) from `set_merchant_fee_override()`.

#### Fee Rebate

Fee rebates allow merchants to earn back a percentage of platform fees based on their payment volume. Rebates are configured by the admin and claimed by merchants.

**Configuration**

- **`configure_fee_rebate(admin, config)`**: Sets the rebate programme parameters. The `FeeRebateConfig` includes:
  - `threshold_volume`: Minimum payment volume (in token units) a merchant must reach before rebates accrue
  - `rebate_bps`: Rebate rate in basis points (e.g., `2000` for 20% of fees rebated)
  - `rebate_period_seconds`: Length of the accrual period in seconds (e.g., `86400` for 24 hours)
  - `active`: Whether the rebate programme is enabled

**How Rebates Accrue**

- Rebates accrue **only on volume above the threshold**. If `threshold_volume` is 5000 and a merchant processes 6000 in volume, rebates apply only to the 1000 above the threshold.
- The rebate amount is calculated as: `rebate = fee_amount * rebate_bps / 10000`
- Volume and accrued rebates are tracked per merchant over the configured `rebate_period_seconds`
- When the period elapses (on the next payment after `now > period_start + rebate_period_seconds`), the `period_volume` counter resets and a new accrual period begins

**Claiming Rebates**

- **`claim_fee_rebate(merchant)`**: The merchant calls this to transfer their accrued rebate balance from the contract to their address. Returns the amount claimed.
- After a successful claim, the merchant's `accrued_rebate` resets to `0`
- Attempting to claim again before new volume accrues returns `RebateAlreadyClaimed`
- **`get_rebate_accrual(merchant)`**: Returns the merchant's current accrual state, including `accrued_rebate`, `period_volume`, and period timing

**Interaction with Platform Fees**

- Rebates are calculated from the platform fee that was deducted from payments (see `set_fee_config`)
- The contract must hold sufficient tokens to pay out rebates; this is typically ensured by minting tokens to the contract address during setup
- Rebates are independent of fee waivers — a merchant with a fee waiver pays no fees and therefore earns no rebates

#### Fee Sweep

Fee sweeping allows the admin to transfer accumulated platform fees from the contract to a designated recipient address. This is used to move fees out of the contract on a scheduled basis.

**Setting the Sweep Recipient**

- **`set_sweep_recipient(admin, recipient)`**: Designates the address that receives swept fees. Only the admin can set this.
- The recipient can be changed at any time by calling `set_sweep_recipient` again with a new address
- If no recipient is set, `sweep_platform_fees` returns `SweepRecipientNotSet`

**Sweeping Fees**

- **`sweep_platform_fees(admin)`**: Transfers the entire accumulated platform fee balance to the configured recipient. Returns the amount swept.
- After a successful sweep, the contract's accumulated fee balance resets to `0`
- Attempting to sweep when the balance is `0` returns `NothingToSweep`
- **`get_sweepable_balance()`**: Returns the current fee balance available for sweeping

**Sweep History**

- Every successful sweep is recorded in a history log
- **`get_sweep_history(limit)`**: Returns up to `limit` of the most recent sweep records, ordered by most recent first
- Each record includes: `sweep_id` (sequential, starting at 1), `recipient`, `amount`, and timestamp
- The history is append-only and persists across multiple sweeps

**Interaction with Platform Fees**

- Sweeping operates on the same fee balance that accumulates from `set_fee_config` — it is the accumulated total of all platform fees deducted from payments
- Sweeping does not affect individual payment records or merchant fee records
- The sweep recipient can be any address (e.g., a treasury wallet, multi-sig, or external account)

### Rate Limiting & Fraud Controls

| Function                                            | Description                                                             |
| --------------------------------------------------- | ----------------------------------------------------------------------- |
| `set_rate_limit_config(admin, config)`              | Configure global per-address transaction rate limits.                   |
| `get_rate_limit_config()`                           | Return the current rate limit configuration.                            |
| `get_address_rate_limit(address)`                   | Return the current rate-limit state for an address.                     |
| `flag_address(admin, address, reason)`              | Flag a customer or merchant address as suspicious.                      |
| `unflag_address(admin, address)`                    | Remove the flag from an address.                                        |
| `is_address_flagged(address)`                       | Return `true` if the address is currently flagged.                      |
| `get_flag_reason(address)`                          | Return the reason an address was flagged, if any.                       |
| `add_to_allowlist(admin, address)`                  | Add an address to the admin allowlist, bypassing rate limits.           |
| `remove_from_allowlist(admin, address)`             | Remove an address from the allowlist.                                   |
| `set_merchant_rate_limit(admin, merchant, config)`  | Set a per-merchant transaction rate or volume cap.                      |
| `get_merchant_rate_limit(merchant)`                 | Return the rate-limit configuration for a specific merchant.            |
| `reset_merchant_rate_limit(admin, merchant)`        | Reset a merchant's rate-limit counters.                                 |
| `check_rate_limit(merchant, amount)`                | Return `true` if a proposed payment would not exceed rate limits.       |
| `set_customer_spend_limit(admin, customer, limit, period_seconds)` | Set a rolling spending cap for a customer.                              |
| `get_spend_limit(customer)`                                        | Return a customer's spend limit configuration.                          |
| `remove_customer_spend_limit(admin, customer)`                     | Remove a customer's spend limit.                                        |
| `check_spend_allowance(customer, amount)`                          | Return `true` if the customer has sufficient spend allowance remaining. |

#### How Spend Limits Work

Spend limits allow admins to set a spending cap on a customer over a rolling time window (`period_seconds`).

**Scope**

- Spend limits are scoped strictly **per-customer** (`Address`).
- Spend limits track cumulative spending across all payments made by a customer address (`DataKey::Feature(FeatureKey::CustomerSpendLimit(customer))`).
- Limits are **not** scoped per-merchant or per-payment-method.

**Configuration & Management**

- **`set_customer_spend_limit(admin, customer, limit, period_seconds)`**: Requires multi-sig admin authorization (`admin.require_auth()`). Sets or updates the spending limit for a customer. Stores a `CustomerSpendLimit` struct containing `customer`, `limit_amount`, `period_seconds`, `used` (initialized to `0`), and `period_start` (set to `env.ledger().timestamp()`).
- **`get_spend_limit(customer)`**: Returns `Option<CustomerSpendLimit>` containing the configured limit and current usage.
- **`remove_customer_spend_limit(admin, customer)`**: Admin function to remove a customer's spend limit from contract storage. Once removed, any payment amount is allowed.
- **`check_spend_allowance(customer, amount)`**: Read-only check returning `true` if the customer can spend `amount` without exceeding their remaining allowance (or if no limit is configured).

**Rolling Window & Reset Boundary**

- The contract checks whether the current ledger timestamp (`now`) has exceeded the rolling window: `now > period_start + period_seconds`.
- **Exact Boundary Condition**: Window expiration uses strict inequality (`>`). At the exact boundary `now == period_start + period_seconds`, the window has **not** reset yet; `used` retains its accumulated value.
- Once `now > period_start + period_seconds`, the accumulated `used` total automatically resets to `0` and `period_start` updates to `now`.

**Enforcement & Error Handling**

- Spend limits are checked automatically during payment creation (`create_payment`), scheduled payment execution, and recurring subscription charges.
- **Exact Error Variant**: On breach, the contract returns `Error::Feature(FeatureError::SpendLimitExceeded)`. `FeatureError::SpendLimitExceeded` has explicit discriminant **`527`** in the `#[contracterror]` enum.
- **`create_payment` vs `try_create_payment` Entry Points**:
  - `create_payment(...)`: The contract function returns `Result<u64, Error>`. When invoked on-chain or via Stellar CLI, a limit breach causes the transaction to revert with contract error code `527`. In SDK/Rust client test code, calling `client.create_payment(...)` directly unrolls the `Result` and **panics/traps** on error.
  - `try_create_payment(...)`: In SDK/Rust client code, `client.try_create_payment(...)` catches the error safely and returns `Err(Ok(Error::Feature(FeatureError::SpendLimitExceeded)))`, allowing callers to inspect and handle breaches programmatically.

**Code Example**

```rust
// 1. Admin sets a spend limit of 1,000 units over a 1-hour period (3,600 seconds)
client.set_customer_spend_limit(&admin, &customer, &1000, &3600);

// 2. Query spend allowance prior to payment
let is_allowed = client.check_spend_allowance(&customer, &500);
assert!(is_allowed);

// 3. Payment within limit succeeds
let payment_id = client.create_payment(
    &customer,
    &merchant,
    &500,
    &token_addr,
    &Currency::USDC,
    &86400,
    &soroban_sdk::String::from_str(&env, ""),
);

// 4. Attempting a payment exceeding remaining limit (e.g. 600 units when limit is 1000 and 500 used):
// Using try_create_payment for programmatic error handling:
let result = client.try_create_payment(
    &customer,
    &merchant,
    &600,
    &token_addr,
    &Currency::USDC,
    &86400,
    &soroban_sdk::String::from_str(&env, ""),
);

assert_eq!(
    result,
    Err(Ok(Error::Feature(FeatureError::SpendLimitExceeded)))
);
// Note: Calling client.create_payment(...) directly when limit is exceeded will panic/trap
// with contract error code 527.
```



### Token Allowlist

| Function                             | Description                                            |
| ------------------------------------ | ------------------------------------------------------ |
| `add_allowed_token(admin, token)`    | Add a token contract address to the payment allowlist. |
| `remove_allowed_token(admin, token)` | Remove a token from the allowlist.                     |
| `get_allowed_tokens()`               | Return all currently allowed token addresses.          |

### Oracle & Currency Rates

| Function                                          | Description                                                |
| ------------------------------------------------- | ---------------------------------------------------------- |
| `set_conversion_rate(admin, currency, rate)`      | Manually set the conversion rate for a currency.           |
| `get_conversion_rate(currency)`                   | Return the stored conversion rate for a currency.          |
| `set_oracle_rate_config(admin, currency, config)` | Configure an on-chain oracle source for a currency's rate. |
| `get_oracle_rate_config(currency)`                | Return the oracle configuration for a currency.            |
| `refresh_conversion_rate(currency)`               | Pull a fresh rate from the configured oracle contract.     |

### Analytics

| Function                                                 | Description                                                                          |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `get_payment_analytics()`                                | Return platform-wide payment analytics totals.                                       |
| `get_merchant_analytics(merchant)`                       | Return analytics for a specific merchant.                                            |
| `get_merchant_total_volume(merchant)`                    | Return the all-time payment volume for a merchant.                                   |
| `get_customer_analytics(customer)`                       | Return analytics for a specific customer.                                            |
| `get_customer_top_merchants(customer, limit)`            | Return the merchants a customer has paid most.                                       |
| `get_customer_monthly_volume(customer, month_timestamp)` | Return a customer's total volume for the billing month containing `month_timestamp`. |
| `get_merchant_analytics_range(merchant, from, to)`       | Return per-day analytics buckets for a merchant over a date range.                   |
| `get_platform_analytics_daily(day_timestamp)`            | Return the platform-wide analytics bucket for a specific day.                        |
| `get_merchant_daily_settlement(merchant, day_index)`     | **(Issue #765)** Return a merchant's settlement summary for a single UTC day.        |
| `get_merchant_settlement_range(merchant, from, to, max_days)` | **(Issue #765)** Return at most `max_days` daily settlement summaries for a merchant. |
| `get_churn_analytics(merchant)`                          | **(Issue #770)** Return a merchant's subscription churn counters, per reason.        |
| `get_merchant_mrr(merchant, token)`                      | **(Issue #965)** Return a merchant's monthly recurring revenue from active subscriptions in a token. |
| `get_top_merchants_by_volume(limit)`                     | Return the top-N merchants ranked by total volume.                                   |

### Loyalty

| Function                                                | Description                                                             |
| ------------------------------------------------------- | ----------------------------------------------------------------------- |
| `configure_loyalty(admin, config)`                      | Configure the loyalty points programme (accrual rate, redemption rate). |
| `get_loyalty_balance(customer)`                         | Return a customer's current loyalty point balance.                      |
| `redeem_points(customer, merchant, points, payment_id)` | Redeem loyalty points as a discount on a payment.                       |
| `set_loyalty_tiers(admin, tiers)`                       | **(Issue #971)** Set lifetime-volume tiers with accrual multipliers.    |
| `get_customer_loyalty_tier(customer)`                   | **(Issue #971)** Return the customer's current `(tier_index, multiplier_bps)`. |

**Loyalty tiers (Issue #971).** Points accrued by `complete_payment` are scaled by the customer's tier multiplier: `points = (amount / points_per_unit) * multiplier_bps / 10_000`. A customer's tier is chosen from their lifetime volume, the `total_volume` in `get_customer_analytics` (every payment created, including refunded ones; refunds do not reduce it). A customer below the lowest threshold, or any customer when no tiers are set, accrues at `10_000` bps (1x), so the existing behaviour is unchanged until tiers are configured.

- `tiers`: `Vec<(i128, u32)>` of `(lifetime_volume_threshold, multiplier_bps)`. Thresholds must be non-negative and **strictly ascending**; each `multiplier_bps` must be greater than zero (`10_000` = 1x, `15_000` = 1.5x). Passing an empty list removes all tiers. Requires multi-sig admin authorization and fails with `ContractPaused` / `FunctionPaused` while paused.
- `get_customer_loyalty_tier` returns `Some((tier_index, multiplier_bps))`, where `tier_index` is the zero-based position in the list passed to `set_loyalty_tiers`, or `None` when no tier applies. It reads the live lifetime volume, so it can differ from the tier used for a payment that completed earlier.
- Tier changes are detected when a payment is created, because that is when lifetime volume grows. A `LoyaltyTierChanged` event fires only when the tier index actually changes. Reconfiguring tiers does not re-evaluate existing customers until their next payment is created.

| Error | Code | When |
| --- | --- | --- |
| `BasicError::Unauthorized` | `100` | `set_loyalty_tiers`: caller is not a multisig admin |
| `BasicError::MultiSigNotInitialized` | `111` | `set_loyalty_tiers`: the contract has no multisig config |
| `FeatureExtError::InvalidLoyaltyTiers` | `553` | `set_loyalty_tiers`: a threshold is negative, thresholds are not strictly ascending, or a multiplier is `0` |

### Pause Controls

| Function                                       | Description                                                        |
| ---------------------------------------------- | ------------------------------------------------------------------ |
| `pause_contract(admin, reason)`                | Pause the entire contract, blocking all state-changing operations. |
| `unpause_contract(admin)`                      | Resume the contract after a pause.                                 |
| `pause_function(admin, function_name, reason)` | Pause a single named function.                                     |
| `unpause_function(admin, function_name)`       | Resume a previously paused function.                               |
| `pause_merchant(admin, merchant)`              | Prevent a specific merchant from receiving new payments.           |
| `unpause_merchant(admin, merchant)`            | Allow a merchant to receive payments again.                        |
| `get_pause_state()`                            | Return the current `PauseState` for the contract.                  |
| `is_function_paused(function_name)`            | Return `true` if the named function is currently paused.           |

### Auto-Escrow

| Function                                      | Description                                                                         |
| --------------------------------------------- | ----------------------------------------------------------------------------------- |
| `set_auto_escrow_rule(admin, merchant, rule)` | Configure a rule to automatically escrow payments above a threshold for a merchant. |
| `get_auto_escrow_rule(merchant)`              | Return the auto-escrow rule for a merchant.                                         |
| `remove_auto_escrow_rule(admin, merchant)`    | Remove the auto-escrow rule for a merchant.                                         |

**`trigger_auto_escrow(env: &Env, payment_id: u64) -> Result<(), Error>`**

| Parameter | Type | Description |
| --- | --- | --- |
| `payment_id` | `u64` | The payment to escrow a share of, under its merchant's auto-escrow rule. |

`complete_payment()` calls this automatically after a payment completes, and ignores its result so a missing or inactive rule never blocks the payment. When the rule applies, `complete_payment` pays the merchant only `net_amount - escrow_amount`, and this call routes the carved-out share to the escrow contract.

It is also a public contract entry point: taking `&Env` doesn't stop it being exported, and it has a client binding. On its own it checks no authorization, and it doesn't check the payment's status. The escrow contract's `create_escrow`, though, requires the payment's **customer** to authorize, so in practice a direct call needs the customer's signature. It runs at most once per payment: after `complete_payment` has triggered it, a direct call fails with `AutoEscrowAlreadyTriggered`. If it is called before the payment completes, `complete_payment` finds it already triggered and carves nothing out, so the merchant is paid in full.

```bash
stellar contract invoke --id $CONTRACT_ID --source $CUSTOMER_KEY \
  -- trigger_auto_escrow \
  --payment_id 42
```

Results:

- Returns `Error::Payment(PaymentError::NotFound)` if the payment doesn't exist, or if the payment's token does not match the rule's `token`.
- Returns `Error::Feature(FeatureError::AutoEscrowAlreadyTriggered)` if auto-escrow has already fired for this payment.
- Returns `Error::Feature(FeatureError::AutoEscrowRuleNotFound)` if no rule exists for the merchant, or the rule's `active` flag is `false`.
- Returns `Ok(())` without creating an escrow if `payment.amount < rule.min_amount`, or if the computed escrow amount (`payment.amount * rule.escrow_bps / 10000`) is `0`.
- Otherwise it calls `create_escrow` on `rule.escrow_contract` (30-day release, 7-day additional expiry window), records the escrow id against the payment, and emits `AutoEscrowTriggered { payment_id, merchant, escrow_id, amount, escrow_amount }`.

### Payment Metadata & Memos

| Function                                               | Description                                                         |
| ------------------------------------------------------ | ------------------------------------------------------------------- |
| `set_payment_metadata(admin, payment_id, metadata)`    | Attach structured metadata to a payment.                            |
| `get_payment_metadata(payment_id)`                     | Return the metadata attached to a payment.                          |
| `verify_metadata_integrity(payment_id, expected_hash)` | Return `true` if the stored metadata matches the expected hash.     |
| `set_payment_memo(caller, payment_id, memo)`           | Attach a versioned free-text memo to a payment.                     |
| `get_payment_memo(payment_id)`                         | Return the most recent memo attached to a payment.                  |
| `verify_memo_integrity(payment_id, plaintext_hash)`    | Return `true` if the stored memo matches the expected hash.         |
| `verify_memo_reference(payment_id, reference)`         | Return `true` if the memo contains the expected external reference. |

### Payment Tags & Invoices

| Function                                      | Description                                                       |
| --------------------------------------------- | ----------------------------------------------------------------- |
| `tag_payment(caller, payment_id, tag)`        | Attach a 32-byte tag hash to a payment for custom categorisation. |
| `get_payment_tags(payment_id)`                | Return all tags attached to a payment.                            |
| `remove_payment_tag(caller, payment_id, tag)` | Remove a specific tag from a payment.                             |
| `attach_invoice(caller, payment_id, invoice)` | Attach an invoice record to a payment.                            |
| `get_invoice(invoice_id)`                     | Return an invoice by its ID.                                      |
| `get_payment_invoice(payment_id)`             | Return the invoice attached to a payment.                         |
| `verify_invoice_total(invoice_id)`            | Return `true` if the invoice line items sum to the invoice total. |

### Subscription Proration

| Function                                                      | Description                                                                       |
| ------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `set_subscription_proration(admin, subscription_id, enabled)` | Enable or disable billing proration when a subscription is resumed after a pause or its seat count changes (see [Seat-Based Subscriptions](#seat-based-subscriptions-issue-753)). |

---

## Data Types

Key types referenced by the functions above:

- **`Payment`** — stores `id`, `customer`, `payer`, `merchant`, `amount`, `token`, `currency`, `status`, `created_at`, `expires_at`, and `metadata`. `payer` is the address that funds the payment (Issue #771) and equals `customer` for ordinary payments.
- **`PaymentStatus`** — `Pending | Completed | Refunded | PartialRefunded | Cancelled`
- **`Currency`** — `XLM | USDC | USDT | BTC | ETH`
- **`Subscription`** — full subscription record including trial, pause, and dunning state.
- **`MeteredSubscription`** — usage-based subscription record: `subscription_id`, `merchant`, `customer`, `token`, `price_per_unit`, `unit_name`, `accumulated_units`, `billing_cap`, `last_reset_at`, `max_units_per_period`.
- **`PaymentChannel`** — off-chain channel state including deposited balance and settlement nonce.
- **`MultiSigConfig`** — admin list, required signatures, and proposal TTL.
- **`PaymentRequest`** / **`PaymentRequestStatus`** — merchant-issued payable request; `Open | Paid | Cancelled`.
- **`MerchantProfile`** — `merchant`, `name`, `metadata_hash`, `active`, `registered_at`, `updated_at`; a registered merchant's profile.
- **`PaymentStatusEntry`** — `status`, `timestamp`, `actor`; one entry per payment status change.
- **`SubscriptionSkipUsage`** — `window_start`, `count`; skips used in the current rolling year.
- **`SubscriptionSeats`** — `quantity`, `unit_amount`; a subscription's seat count and per-seat price (`amount = unit_amount * quantity`).
- **`BatchRecurringPaymentResult`** — `subscription_id`, `success`, `error_code`; one entry per id from `execute_recurring_payments_batch` (see [Batch Recurring Execution](#batch-recurring-execution-issue-772)).

---

## 📡 Events

The contract emits Soroban events for all state-changing operations. Off-chain integrators (Horizon subscribers, indexers) can subscribe to these events to monitor payment lifecycle, subscriptions, fees, and governance actions.

### Core Payment Events

| Event                         | Topic Name                    | Payload Fields                                            | Fires When                                                                            |
| ----------------------------- | ----------------------------- | --------------------------------------------------------- | ------------------------------------------------------------------------------------- |
| `PaymentCreated`              | `PaymentCreated`              | `payment_id`, `customer`, `payer`, `merchant`, `amount`   | `create_payment()` / `create_payment_for()` succeed, payment stored as `Pending`        |
| `PaymentCompleted`            | `PaymentCompleted`            | `payment_id`, `merchant`, `amount`                        | `complete_payment()` succeeds, funds released to merchant                             |
| `PaymentRefunded`             | `PaymentRefunded`             | `payment_id`, `customer`, `payer`, `amount`               | `refund_payment()` succeeds, funds returned to the payer                              |
| `PaymentCancelled`            | `PaymentCancelled`            | `payment_id`, `cancelled_by`, `timestamp`                 | `cancel_payment()` succeeds                                                           |
| `PaymentExpired`              | `PaymentExpired`              | `payment_id`, `customer`, `payer`, `refunded_amount`, `expired_at` | `expire_payment()` called after expiration window passes                  |
| `MerchantDefaultExpirySet`    | `MerchantDefaultExpirySet`    | `merchant`, `seconds`                                     | `set_default_payment_expiry()` updates or clears a merchant's default expiry duration |
| `MerchantCategorySet`         | `MerchantCategorySet`         | `merchant`, `category`                                    | `set_merchant_category()` assigns a merchant's fee category (not emitted for a no-op) |
| `PaymentHookRegistered`       | `PaymentHookRegistered`       | `hook_id`, `subscriber`, `event_count`                    | `register_payment_hook()` succeeds                                                    |
| `PaymentHookDeregistered`     | `PaymentHookDeregistered`     | `hook_id`, `subscriber`                                   | `deregister_payment_hook()` deactivates a hook                                        |
| `PaymentHookInvocationFailed` | `PaymentHookInvocationFailed` | `hook_id`, `subscriber`, `event_type`, `payment_id`       | A subscriber contract panicked or returned an error during hook invocation            |
| `PaymentRequestCreated`       | `payment_request_created`     | `request_id`, `merchant`, `customer`, `amount`, `token`, `expires_at` | `create_payment_request()` issues a request                               |
| `PaymentRequestPaid`          | `payment_request_paid`        | `request_id`, `payment_id`, `customer`                    | `pay_payment_request()` creates the payment                                           |
| `PaymentRequestCancelled`     | `payment_request_cancelled`   | `request_id`, `merchant`                                  | `cancel_payment_request()` cancels an open request                                    |
| `MaxOpenRequestsSet`          | `max_open_requests_set`       | `max_open_requests`, `set_by`                             | `set_max_open_requests()` sets the open payment request cap                           |
| `PaymentLinkCreated`          | `payment_link_created`        | `link_id`, `merchant`, `amount`, `usage_cap`              | `create_payment_link()` creates a link                                                |
| `PaymentLinkUsed`             | `payment_link_used`           | `link_id`, `payment_id`, `customer`, `usage_count`        | `use_payment_link()` creates a payment                                                |
| `MultiTokenPaymentLinkCreated` | `multi_token_payment_link_created` | `link_id`, `merchant`, `token_count`, `usage_cap`   | `create_multi_token_payment_link()` creates a link                                    |
| `PaymentLinkTokenUsed`        | `payment_link_token_used`     | `link_id`, `token`, `payment_id`, `customer`, `usage_count`, `total_collected`, `unique_payers` | `use_payment_link()` creates a payment on a multi-token link |
| `PaymentLinkDeactivated`      | `payment_link_deactivated`    | `link_id`, `merchant`                                     | `deactivate_payment_link()`                                                           |
| `PaymentLinkReactivated`      | `payment_link_reactivated`    | `link_id`, `merchant`                                     | `reactivate_payment_link()`                                                           |

### Tip Events

| Event                | Topic Name           | Payload Fields                           | Fires When                                                                                         |
| -------------------- | -------------------- | ---------------------------------------- | -------------------------------------------------------------------------------------------------- |
| `PaymentTipAdded`    | `PaymentTipAdded`    | `payment_id`, `tip_amount`               | `add_tip()` escrows a tip                                                                          |
| `PaymentTipSettled`  | `PaymentTipSettled`  | `payment_id`, `merchant`, `tip_amount`   | A tipped payment completes and the tip is included in the merchant's settlement                    |
| `PaymentTipReturned` | `PaymentTipReturned` | `payment_id`, `customer`, `tip_amount`   | A tipped payment is refunded, fully partial-refunded, cancelled, expired or `refund_completed_payment` runs |

### Installment Payment Events

| Event                       | Topic Name                  | Payload Fields                                                                         | Fires When                                                                                 |
| --------------------------- | --------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------ |
| `InstallmentPaid`           | `InstallmentPaid`           | `payment_id`, `installment_number`, `amount`, `remaining`, `payer`, `paid_at`          | `pay_installment()` succeeds, records partial payment                                      |
| `PaymentFullyPaid`          | `PaymentFullyPaid`          | `payment_id`, `total_installments`, `completed_at`                                     | `finalize_installment_payment()` marks payment `Completed` after all installments received |
| `InstallmentScheduleSet`    | `InstallmentScheduleSet`    | `payment_id`, `installment_count`                                                      | `set_installment_schedule()` attaches a due-date schedule to a payment                     |
| `InstallmentOverdue`        | `InstallmentOverdue`        | `payment_id`, `installment_index`, `due_at`, `amount`, `late_fee`, `checked_at`        | `check_installment_overdue()` detects a schedule entry that is past its due date           |

### Escrowed Payment Events

| Event                      | Topic Name                 | Payload Fields                               | Fires When                                                                 |
| -------------------------- | -------------------------- | -------------------------------------------- | -------------------------------------------------------------------------- |
| `EscrowedPaymentCreated`   | `EscrowedPaymentCreated`   | `payment_id`, `escrow_id`, `escrow_contract` | `create_escrowed_payment()` succeeds, escrow contract address recorded     |
| `EscrowedPaymentCompleted` | `EscrowedPaymentCompleted` | `payment_id`, `escrow_id`                    | `complete_escrowed_payment()` or `auto_complete_escrowed_payment()` releases funds from escrow |
| `EscrowedPaymentCancelled` | `EscrowedPaymentCancelled` | `payment_id`, `escrow_id`                    | `cancel_escrowed_payment()` returns funds to customer                      |
| `EscrowedPaymentDisputed`  | `EscrowedPaymentDisputed`  | `payment_id`, `raised_by`                    | `dispute_escrowed_payment()` opens a dispute on escrowed payment           |
| `PaymentDisputeResolved`   | `PaymentDisputeResolved`   | `payment_id`, `favor_customer`               | `resolve_escrowed_payment_dispute()` settles dispute in favor of one party |

### Subscription Events

| Event                      | Topic Name                 | Payload Fields                                                  | Fires When                                              |
| -------------------------- | -------------------------- | --------------------------------------------------------------- | ------------------------------------------------------- |
| `SubscriptionCreated`      | `SubscriptionCreated`      | `subscription_id`, `customer`, `merchant`, `amount`, `interval` | `create_subscription()` succeeds                        |
| `RecurringPaymentExecuted` | `RecurringPaymentExecuted` | `subscription_id`, `payment_count`, `amount`, `next_payment_at` | `execute_recurring_payment()` completes a billing cycle |
| `RecurringPaymentFailed`   | `RecurringPaymentFailed`   | `subscription_id`, `retry_count`                                | `execute_recurring_payment()` fails and enters dunning  |
| `SubscriptionCancelled`    | `SubscriptionCancelled`    | `subscription_id`, `cancelled_by`                               | `cancel_subscription()` terminates subscription         |
| `SubscriptionQuantityChanged` | `subscription_quantity_changed` | `subscription_id`, `old_quantity`, `new_quantity`, `unit_amount`, `new_amount`, `proration_amount` | `update_subscription_quantity()` changes the seat count |
| `QuantityChangeScheduled` | `quantity_change_scheduled` | `subscription_id`, `current_quantity`, `new_quantity`, `effective_at` | `schedule_quantity_change()` queues a seat change for renewal |
| `QuantityChangeApplied` | `quantity_change_applied` | `subscription_id`, `old_quantity`, `new_quantity`, `new_amount` | A successful renewal applies a scheduled seat change |
| `EarlyCancellationFeeCharged` | `early_cancellation_fee_charged` | `subscription_id`, `customer`, `merchant`, `fee_amount` | The customer cancels inside the minimum term and pays the fee (#968) |

### Subscription Trial & Pause Events

| Event                         | Topic Name                    | Payload Fields                                                                  | Fires When                                                                      |
| ----------------------------- | ----------------------------- | ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `TrialStarted`                | `TrialStarted`                | `subscription_id`, `trial_ends_at`                                              | `create_subscription()` with `trial_period_seconds > 0`                         |
| `TrialConverted`              | `TrialConverted`              | `subscription_id`, `converted_at`                                               | Trial period ends and subscription begins billing                               |
| `TrialCancelled`              | `TrialCancelled`              | `subscription_id`, `cancelled_at`                                               | `cancel_subscription()` called during trial period                              |
| `SubscriptionPaused`          | `SubscriptionPaused`          | `subscription_id`                                                               | `pause_subscription()` pauses billing                                           |
| `SubscriptionResumed`         | `SubscriptionResumed`         | `subscription_id`, `next_payment_at`                                            | `resume_subscription()` resumes without proration                               |
| `SubscriptionCycleSkipped`    | `SubscriptionCycleSkipped`    | `subscription_id`, `customer`, `skipped_payment_at`, `next_payment_at`, `skips_used` | `skip_next_cycle()` skips one billing cycle                              |
| `SkipCapSet`                  | `SkipCapSet`                  | `merchant`, `max_skips_per_year`                                                | `set_skip_cap()` configures the merchant's skip cap                             |
| `SubscriptionResumedProrated` | `SubscriptionResumedProrated` | `subscription_id`, `pause_duration`, `new_next_billing_date`, `prorated_amount` | `resume_subscription()` with `proration_enabled=true` adjusts next billing date |

### Metered Billing Events

| Event                    | Topic Name               | Payload Fields                              | Fires When                                                  |
| ------------------------ | ------------------------ | ------------------------------------------- | ----------------------------------------------------------- |
| `UsageReported`          | `UsageReported`          | `subscription_id`, `units`, `accumulated`   | `report_usage()` records consumption                        |
| `MeteredBillingExecuted` | `MeteredBillingExecuted` | `subscription_id`, `amount`, `units_billed` | `execute_metered_billing()` charges for accumulated usage   |
| `BillingCapReached`      | `BillingCapReached`      | `subscription_id`, `cap`                    | `execute_metered_billing()` hits the configured billing cap |
| `MeteredPriceTiersSet`   | `MeteredPriceTiersSet`   | `subscription_id`, `tier_count`             | `set_metered_price_tiers()` stores graduated pricing        |

### Dunning Events

| Event                        | Topic Name                   | Payload Fields                                | Fires When                                          |
| ---------------------------- | ---------------------------- | --------------------------------------------- | --------------------------------------------------- |
| `SubscriptionEnteredDunning` | `SubscriptionEnteredDunning` | `subscription_id`, `attempt`, `next_retry_at` | Subscription enters dunning after payment failure   |
| `DunningRetryScheduled`      | `DunningRetryScheduled`      | `subscription_id`, `retry_at`                 | Dunning retry scheduled for a failed subscription   |
| `SubscriptionSuspended`      | `SubscriptionSuspended`      | `subscription_id`, `reason`                   | Subscription suspended due to max retries exceeded  |
| `DunningResolved`            | `DunningResolved`            | `subscription_id`, `resolved_at`              | `resolve_dunning()` manually resolves dunning state |

### Payment Channel Events

| Event                  | Topic Name             | Payload Fields                                     | Fires When                                                |
| ---------------------- | ---------------------- | -------------------------------------------------- | --------------------------------------------------------- |
| `ChannelOpened`        | `ChannelOpened`        | `channel_id`, `customer`, `merchant`, `amount`     | `open_channel()` creates a new off-chain channel          |
| `ChannelSettled`       | `ChannelSettled`       | `channel_id`, `merchant_amount`, `customer_refund` | `settle_channel()` finalizes settlement on-chain          |
| `ChannelExpiredClosed` | `ChannelExpiredClosed` | `channel_id`, `refunded_to`                        | `close_channel_expired()` refunds expired channel balance |
| `ChannelClosedCooperatively` | `ChannelClosedCooperatively` | `channel_id`, `merchant_amount`, `customer_refund`, `nonce` | `close_channel_cooperative()` settles a channel agreed by both parties (Issue #766) |
| `ChannelToppedUp` | `channel_topped_up` | `channel_id`, `amount`, `new_deposited` | `top_up_channel()` adds funds to an open channel |

### Split Payment Events

| Event                | Topic Name | Payload Fields | Fires When                                                                                |
| -------------------- | ---------- | -------------- | ----------------------------------------------------------------------------------------- |
| (No dedicated event) | —          | —              | Split payment events tracked via `PaymentCreated` + `execute_split_settlement()` via fees |

### Fee Events

| Event                  | Topic Name             | Payload Fields                                                      | Fires When                                                    |
| ---------------------- | ---------------------- | ------------------------------------------------------------------- | ------------------------------------------------------------- |
| `FeeCollected`         | `FeeCollected`         | `payment_id`, `fee_amount`, `merchant`                              | Fees deducted during `complete_payment()`                     |
| `FeesWithdrawn`        | `FeesWithdrawn`        | `amount`, `treasury`                                                | `withdraw_fees()` transfers accumulated fees                  |
| `MerchantTierUpgraded` | `MerchantTierUpgraded` | `merchant`, `old_tier`, `new_tier`                                  | Merchant's fee tier increases after reaching volume threshold |
| `FeeWaiverGranted`     | `FeeWaiverGranted`     | `merchant`, `waiver_bps`, `valid_until`                             | `grant_fee_waiver()` creates waiver record                    |
| `FeeWaiverRevoked`     | `FeeWaiverRevoked`     | `merchant`, `revoked_by`                                            | `revoke_fee_waiver()` removes waiver                          |
| `FeeWaiverExpired`     | `FeeWaiverExpired`     | `merchant`                                                          | Fee waiver validity period expires                            |
| `MerchantFeeOverrideSet` | `MerchantFeeOverrideSet` | `merchant`, `fee_bps`, `expires_at`                           | `set_merchant_fee_override()` sets a negotiated fee rate      |
| `TokenFeeBpsSet`       | `TokenFeeBpsSet`       | `token`, `fee_bps`                                                  | `set_token_fee_bps()` sets a per-token fee rate               |
| `TokenFeeBpsRemoved`   | `TokenFeeBpsRemoved`   | `token`                                                             | `remove_token_fee_bps()` clears a per-token fee rate          |
| `FeeConfigUpdated`     | `FeeConfigUpdated`     | `fee_bps`, `treasury`                                               | `set_fee_config()` updates fee structure                      |
| `FeePromotionScheduled` | `FeePromotionScheduled` | `fee_bps`, `starts_at`, `ends_at`, `scheduled_by`                  | `schedule_fee_promotion()` stores a promotion                 |
| `FeePromotionCancelled` | `FeePromotionCancelled` | `cancelled_by`                                                     | `cancel_fee_promotion()` removes the promotion                |
| `RiskFeeApplied`       | `RiskFeeApplied`       | `payment_id`, `base_fee_bps`, `risk_surcharge_bps`, `total_fee_bps` | `create_payment()` applies dynamic risk surcharge             |

### Fraud & Rate Limit Events

| Event               | Topic Name          | Payload Fields             | Fires When                                   |
| ------------------- | ------------------- | -------------------------- | -------------------------------------------- |
| `AddressFlagged`    | `AddressFlagged`    | `address`, `reason`        | `flag_address()` marks address as suspicious |
| `AddressUnflagged`  | `AddressUnflagged`  | `address`                  | `unflag_address()` removes fraud flag        |
| `RateLimitBreached` | `RateLimitBreached` | `address`, `payment_count` | Payment attempt blocked by rate limit        |

### Conditional Payment Events

| Event                       | Topic Name                  | Payload Fields                      | Fires When                                                                 |
| --------------------------- | --------------------------- | ----------------------------------- | -------------------------------------------------------------------------- |
| `ConditionalPaymentCreated` | `ConditionalPaymentCreated` | `payment_id`, `condition_type`      | `create_conditional_payment()` succeeds                                    |
| `ConditionEvaluated`        | `ConditionEvaluated`        | `payment_id`, `met`, `evaluated_at` | `evaluate_condition()` or `execute_if_condition_met()` evaluates condition |

### Auto-Escrow Events

| Event                 | Topic Name            | Payload Fields                                                   | Fires When                                                                 |
| --------------------- | --------------------- | ---------------------------------------------------------------- | -------------------------------------------------------------------------- |
| `AutoEscrowTriggered` | `AutoEscrowTriggered` | `payment_id`, `merchant`, `escrow_id`, `amount`, `escrow_amount` | `trigger_auto_escrow()` creates an escrow, normally from `complete_payment()` when the payment meets the merchant's auto-escrow rule |

### Large Payment Multi-sig Events

| Event                          | Topic Name                     | Payload Fields                                               | Fires When                                                      |
| ------------------------------ | ------------------------------ | ------------------------------------------------------------ | --------------------------------------------------------------- |
| `LargePaymentProposed`         | `LargePaymentProposed`         | `payment_id`, `proposer`, `required_approvals`, `expires_at` | Payment exceeds large-payment threshold in `complete_payment()` |
| `LargePaymentApproved`         | `LargePaymentApproved`         | `payment_id`, `approver`, `approval_count`                   | `approve_large_payment()` adds approval                         |
| `LargePaymentExecuted`         | `LargePaymentExecuted`         | `payment_id`                                                 | `execute_large_payment()` releases large payment                |
| `LargePaymentThresholdUpdated` | `LargePaymentThresholdUpdated` | `threshold`, `updated_by`                                    | `set_large_payment_threshold()` changes threshold               |

### Multi-sig Governance Events

| Event            | Topic Name       | Payload Fields                              | Fires When                                     |
| ---------------- | ---------------- | ------------------------------------------- | ---------------------------------------------- |
| `ActionProposed` | `ActionProposed` | `proposal_id`, `proposer`, `action_type`    | `propose_action()` creates governance proposal |
| `ActionApproved` | `ActionApproved` | `proposal_id`, `approver`, `approval_count` | `approve_action()` adds approval to proposal   |
| `ActionExecuted` | `ActionExecuted` | `proposal_id`                               | `execute_action()` executes approved proposal  |
| `ActionRejected` | `ActionRejected` | `proposal_id`, `rejected_by`                | `reject_action()` vetoes proposal              |
| `AdminAdded`     | `AdminAdded`     | `admin`                                     | `add_admin()` adds new admin to multi-sig list |
| `AdminRemoved`   | `AdminRemoved`   | `admin`                                     | `remove_admin()` removes admin from list       |

### Merchant Registry Events

| Event                           | Topic Name                      | Payload Fields                      | Fires When                                                      |
| ------------------------------- | ------------------------------- | ----------------------------------- | --------------------------------------------------------------- |
| `MerchantRegistered`            | `merchant_registered`           | `merchant`, `name`, `metadata_hash` | `register_merchant()` creates an active profile                 |
| `MerchantCategorySet`           | `merchant_category_set`         | `merchant`, `category`              | `set_merchant_category()` assigns a merchant's fee category     |
| `MerchantProfileUpdated`        | `merchant_profile_updated`      | `merchant`, `name`, `metadata_hash` | `update_merchant_profile()` changes the name or metadata hash   |
| `MerchantDeactivated`           | `merchant_deactivated`          | `merchant`, `admin`                 | `deactivate_merchant()` marks the merchant inactive             |
| `MerchantReactivated`           | `merchant_reactivated`          | `merchant`, `admin`                 | `reactivate_merchant()` marks the merchant active again         |
| `RequireRegisteredMerchantsSet` | `require_registered_merchants_set` | `required`, `admin`              | `set_require_registered_merchants()` toggles enforcement        |

### Rolling Reserve Events

| Event | Topic Name | Payload Fields | Fires When |
| --- | --- | --- | --- |
| `RollingReserveSet` | `rolling_reserve_set` | `merchant`, `bps`, `hold_seconds` | `set_rolling_reserve()` sets, changes or disables a reserve |
| `RollingReserveWithheld` | `rolling_reserve_withheld` | `merchant`, `token`, `amount`, `release_at` | A settlement is paid and part of it is withheld |
| `RollingReserveReleased` | `rolling_reserve_released` | `merchant`, `token`, `amount` | `release_rolling_reserve()` pays out held funds (once per token) |

### Merchant Payout Hold Events

| Event | Topic Name | Payload Fields | Fires When |
| --- | --- | --- | --- |
| `MerchantPayoutsHeld` | `merchant_payouts_held` | `merchant`, `admin`, `reason_code` | `hold_merchant_payouts()` places a payout hold |
| `MerchantPayoutsReleased` | `merchant_payouts_released` | `merchant`, `admin` | `release_merchant_payouts()` lifts a payout hold |

### Contract Control Events

| Event                   | Topic Name              | Payload Fields                         | Fires When                                             |
| ----------------------- | ----------------------- | -------------------------------------- | ------------------------------------------------------ |
| `ContractPausedEvent`   | `ContractPausedEvent`   | `paused_by`, `reason`, `paused_at`     | `pause_contract()` halts all state-changing operations |
| `ContractUnpausedEvent` | `ContractUnpausedEvent` | `unpaused_by`, `unpaused_at`           | `unpause_contract()` resumes operations                |
| `FunctionPausedEvent`   | `FunctionPausedEvent`   | `function_name`, `paused_by`, `reason` | `pause_function()` pauses specific function            |
| `FunctionUnpausedEvent` | `FunctionUnpausedEvent` | `function_name`, `unpaused_by`         | `unpause_function()` resumes function                  |

### Payment Metadata & Memo Events

| Event                         | Topic Name                    | Payload Fields                                           | Fires When                                                  |
| ----------------------------- | ----------------------------- | -------------------------------------------------------- | ----------------------------------------------------------- |
| `PaymentMetadataSet`          | `PaymentMetadataSet`          | `payment_id`, `content_ref`, `encrypted`, `set_by`       | `set_payment_metadata()` attaches structured metadata       |
| `PaymentMetadataUpdated`      | `PaymentMetadataUpdated`      | `payment_id`, `content_ref`, `updated_by`, `version`     | `set_payment_metadata()` updates existing metadata          |
| `PaymentMemoSet`              | `PaymentMemoSet`              | `payment_id`, `memo_ref`, `set_by`                       | `set_payment_memo()` attaches memo                          |
| `PaymentMemoUpdated`          | `PaymentMemoUpdated`          | `payment_id`, `memo_ref`, `updated_by`, `version`        | `set_payment_memo()` updates existing memo                  |
| `PaymentMemoVerified`         | `PaymentMemoVerified`         | `payment_id`, `memo_hash`, `verified_at`, `verified_by`  | `verify_memo_integrity()` confirms memo authenticity        |
| `PaymentForwardConfigSet`     | `PaymentForwardConfigSet`     | `merchant`, `forward_to`, `forward_bps`                  | `set_payment_forward()` configures forwarding               |
| `PaymentForwardConfigRemoved` | `PaymentForwardConfigRemoved` | `merchant`                                               | `remove_payment_forward()` removes forwarding               |
| `PaymentForwarded`            | `PaymentForwarded`            | `payment_id`, `merchant`, `forward_to`, `forward_amount` | `complete_payment()` forwards portion to configured address |

### Loyalty Events

| Event                 | Topic Name            | Payload Fields                                              | Fires When                                                                                  |
| --------------------- | --------------------- | ----------------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| `LoyaltyTierChanged`  | `LoyaltyTierChanged`  | `customer`, `old_tier`, `new_tier`, `lifetime_volume`       | `create_payment()` moves a customer into a different tier (`old_tier` / `new_tier` are indices, or `None` below the first threshold) |

---

### Referral Commission Events (Issue #961)

| Event                    | Topic Name               | Payload Fields                                                | Fires When                                                  |
| ------------------------ | ------------------------ | ------------------------------------------------------------- | ----------------------------------------------------------- |
| `ReferralCommissionPaid` | `ReferralCommissionPaid` | `payment_id`, `merchant`, `referrer`, `commission_amount`     | A payment with a referrer completes and commission is paid  |

---

## Error Codes

Errors are grouped into five ranges:

| Range   | Category                                                       |
| ------- | -------------------------------------------------------------- |
| 100–128 | `BasicError` — auth, metadata, rate limits, multi-sig setup, generic input errors |
| 200–249 | `PaymentError` — payment lifecycle, payment-request, payment-link, merchant-registry and refund-sync violations |
| 300–336 | `SubscriptionError` — subscription, dunning, skip-cap, pause-limit, mandate, seat, transfer and price-lock violations |
| 400–406 | `ProposalError` — multi-sig proposal violations                |
| 500–549 | `FeatureError` — channels, splits, loyalty, escrow, escrow auto-completion, forwarding |
| 550–557 | `FeatureExtError` — open payment request cap, rolling reserve, loyalty tiers, payout holds, payout thresholds |

See [`ERRORS.md`](./ERRORS.md) for the full list.

Errors returned by subscription transfers, batch recurring execution, channel top-ups, forward-depth configuration and auto-escrow:

| Error | Code | Returned by |
| --- | --- | --- |
| `BasicError::Unauthorized` | 100 | `transfer_subscription`, `top_up_channel`, `set_recurring_batch_limit`, `set_max_forward_depth` |
| `BasicError::MultiSigNotInitialized` | 111 | `set_recurring_batch_limit`, `set_max_forward_depth` |
| `BasicError::ContractPaused` / `FunctionPaused` | 116 / 117 | `top_up_channel`, `set_max_forward_depth` |
| `BasicError::InvalidAmount` | 121 | `top_up_channel` |
| `BasicError::InvalidInput` | 127 | `execute_recurring_payments_batch`, `set_recurring_batch_limit` |
| `PaymentError::NotFound` | 200 | `trigger_auto_escrow` |
| `PaymentError::InvalidStatus` | 201 | `transfer_subscription` |
| `SubscriptionError::NotFound` | 300 | `transfer_subscription` |
| `SubscriptionError::SubscriptionNotTransferable` | 329 | `transfer_subscription` (subscription is `InDunning` or `Suspended`) |
| `SubscriptionError::InvalidTransferRecipient` | 330 | `transfer_subscription` (`new_customer` is the current customer) |
| `FeatureError::AutoEscrowRuleNotFound` | 506 | `trigger_auto_escrow` |
| `FeatureError::AutoEscrowAlreadyTriggered` | 508 | `trigger_auto_escrow` |
| `FeatureError::ChannelNotFound` | 512 | `top_up_channel` |
| `FeatureError::ChannelClosed` | 515 | `top_up_channel` |
| `FeatureError::ChannelExpired` | 516 | `top_up_channel` |
| `FeatureError::ForwardLoop` | 536 | `set_payment_forward` (chain longer than `get_max_forward_depth()`) |

`execute_recurring_payments_batch` reports per-item failures as compact batch codes, not these numbers. See [Batch Recurring Execution](#batch-recurring-execution-issue-772).

---

## Usage Example

The example below shows the minimum steps to create and complete a payment using the [Stellar CLI](https://developers.stellar.org/docs/tools/cli).

```bash
# 1. Deploy and initialise
stellar contract invoke --id $CONTRACT_ID \
  -- initialize \
  --admin $ADMIN_ADDRESS

# 2. Add an allowed token (e.g. USDC)
stellar contract invoke --id $CONTRACT_ID \
  -- add_allowed_token \
  --admin $ADMIN_ADDRESS \
  --token $USDC_TOKEN_ADDRESS

# 3. Customer creates a payment
stellar contract invoke --id $CONTRACT_ID \
  --source $CUSTOMER_KEY \
  -- create_payment \
  --customer $CUSTOMER_ADDRESS \
  --merchant $MERCHANT_ADDRESS \
  --amount 10000000 \
  --token $USDC_TOKEN_ADDRESS \
  --currency USDC \
  --expiration_duration 86400 \
  --metadata '"order-42"'
# → Returns payment_id, e.g. 1

# 4. Admin completes the payment (releases funds to merchant)
stellar contract invoke --id $CONTRACT_ID \
  --source $ADMIN_KEY \
  -- complete_payment \
  --admin $ADMIN_ADDRESS \
  --payment_id 1

# 5. Query the payment
stellar contract invoke --id $CONTRACT_ID \
  -- get_payment \
  --payment_id 1
```

---

## See Also

- [Root README](../../README.md) — architecture overview and workspace setup
- [Escrow Contract](../escrow/README.md)
- [Refund Contract](../refund/README.md)

## Contract Upgrades

| Function | Parameters | Returns | Auth |
|---|---|---|---|
| `upgrade` | `admin: Address`, `new_wasm_hash: BytesN<32>` | `Result<(), Error>` | `admin` (multisig admin; only when `required_signatures == 1`) |

`upgrade` calls `update_current_contract_wasm(new_wasm_hash)`. The contract address and all stored data are kept; the new code runs from the next invocation. When the multisig threshold is above 1, the direct call returns `Unauthorized` — instead propose `ActionType::UpgradeContract` with the 32-byte WASM hash as `data` via `propose_action`, collect approvals with `approve_action`, then `execute_action`.

**Errors:** `Unauthorized` (caller is not a multisig admin, multisig not initialized, threshold > 1, or proposal `data` is not 32 bytes). The payment contract has no multi-step migration window, so no "migration in progress" check applies.

**Event:** `ContractUpgraded { old_schema_version, new_wasm_hash, upgraded_by }`.

**Upgrade sequence:**
1. Upload the new WASM (`stellar contract upload`) and note its hash.
2. Call `upgrade` (or execute an `UpgradeContract` proposal). Keep the storage layout compatible.
3. If the new code changes the storage layout, call `migrate_schema(admin, target_version)` from the new code.

## Solvency and Coordinator Fee Withdrawal

### `get_token_liabilities(token) -> i128`

Read-only. Returns what the contract records as owed in `token`: rolling reserve held for all merchants in `token`, plus accumulated platform fees when `token` is the configured `fee_token`. Used by the admin coordinator's `check_solvency`. Rolling reserve withheld before this total was introduced is not counted until it is released. No errors, no events.

### `withdraw_fees_to(admin, token, to) -> i128`

Withdraws all accumulated platform fees to `to` (unlike `withdraw_fees`, which always pays the configured treasury). Used by the coordinator's `AdminAction::WithdrawChildFees`.

| Parameter | Type | Description |
|---|---|---|
| `admin` | `Address` | A multisig admin; must authorize. |
| `token` | `Address` | Token to withdraw. Only the configured `fee_token` holds fees; any other token returns 0. |
| `to` | `Address` | Recipient. |

Returns the amount transferred (0 when nothing is due). Errors: `MultiSigNotInitialized`, `Unauthorized`, `FeeConfigNotFound` (existing codes). Event: `FeesWithdrawn { amount, treasury: to }` when an amount is transferred.
