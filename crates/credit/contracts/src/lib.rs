// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # bank8-credit-contracts
//!
//! Generic credit-line wire types for bank8: the PUBLIC contract a
//! credit-decisioning service implements.
//!
//! bank8 publishes the interface, not the implementation. The contract
//! carries no policy, no pricing and no loan-to-value arithmetic - the
//! engine that computes a limit is the implementing service's product,
//! and it stays server-side. What the contract fixes is the SHAPE a
//! customer surface may render:
//!
//! - a **line** (the facility binding: what the customer may draw);
//! - a **certificate** (today's limit with a plain-language breakdown -
//!   the transparency rows a customer must be able to read: what
//!   collateral is counted, what is lendable against it, what is drawn,
//!   what is available);
//! - a **draw** (one purchase's funding attribution, with its
//!   cost-to-date and the counterfactual cost of having paid cash
//!   instead).
//!
//! Three invariants are structural and must survive any change here:
//!
//! 1. **Money is never a float.** Every amount is a decimal value on the
//!    wire (serde-with-str), the same posture as every bank8 contract.
//! 2. **The certificate is immutable per day.** A client may render a
//!    certificate without re-deriving anything: the breakdown rows sum
//!    to `available`, and `as_of` is the day the certificate is truth.
//! 3. **Attribution is explainable.** Every draw names its funding
//!    tranche and its cost rows, so a per-purchase view can always
//!    answer "what did this cost me so far".

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A credit line: the facility binding a customer's spending instrument
/// (card) to the credit a service has decided to extend.
///
/// The line is the customer-visible object; the decisioning engine that
/// computes its limit is the implementing service's. This shape carries
/// no policy data - the LTV ladder, the freeze bands and the sweep
/// waterfall all live behind the certificate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreditLine {
    /// Line id.
    pub id: Uuid,
    /// The customer who may draw on this line.
    pub customer_id: Uuid,
    /// The payments card instrument drawing on this line, when bound.
    pub card_id: Option<Uuid>,
    /// `active` | `frozen` | `closed`.
    pub status: String,
    /// The currency the line is denominated in.
    pub denomination: String,
}

/// One plain-language breakdown row of a certificate: a labelled step
/// from collateral to spendable credit.
///
/// The rows are ordered and the FINAL row's amount equals
/// [`Certificate::available`] - a client may verify the arithmetic by
/// walking them, but must never need to recompute it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertificateRow {
    /// Machine key, e.g. `collateral_total`, `lendable`, `drawn`,
    /// `held`, `available`.
    pub key: String,
    /// What the customer reads, e.g. "Portfolio counted",
    /// "Lendable against collateral", "Already drawn", "Held for pending
    /// purchases", "Available to spend".
    pub label: String,
    /// The row's amount (money is a decimal value, never a float).
    pub amount: Decimal,
}

/// A borrowing-base certificate: today's limit, computed by the
/// decisioning engine, immutable for the day.
///
/// The certificate is the transparency object. A customer surface
/// renders `rows` as-is - the engine decides what the rows are (a
/// portfolio-backed line shows collateral steps; a property-backed line
/// shows valuation steps) - and the contract guarantees only that they
/// end at `available`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Certificate {
    /// Certificate id (one per line per day).
    pub id: Uuid,
    /// The line this certificate prices.
    pub line_id: Uuid,
    /// The day this certificate is truth (date-only; the day, not a
    /// timestamp - intraday swings never re-price a certificate).
    pub as_of: chrono::NaiveDate,
    /// The credit the engine has decided to extend today.
    pub limit: Decimal,
    /// Drawn so far (reduces availability; a repayment restores it).
    pub drawn: Decimal,
    /// Held for pending authorizations (the ledger holds - reservations
    /// against the balance, never a second spend of the same money).
    pub held: Decimal,
    /// What may be drawn right now: `limit - drawn - held`, floored at
    /// zero. The final breakdown row equals this amount.
    pub available: Decimal,
    /// The plain-language breakdown, ordered, ending at `available`.
    pub rows: Vec<CertificateRow>,
}

/// One purchase's funding attribution: which tranche funded it and what
/// it has cost so far.
///
/// The counterfactual is the transparency feature: what the same
/// purchase would have cost had the customer paid cash (the spread +
/// fees forgone), rendered next to the actual cost.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawCostRow {
    /// Machine key, e.g. `interest_accrued`, `fees`, `total`.
    pub key: String,
    /// What the customer reads.
    pub label: String,
    pub amount: Decimal,
}

/// A draw: one purchase (or cash advance) funded by the line.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Draw {
    /// Draw id.
    pub id: Uuid,
    /// The line it drew on.
    pub line_id: Uuid,
    /// The purchase amount.
    pub amount: Decimal,
    /// When the draw happened.
    pub at: chrono::DateTime<chrono::Utc>,
    /// The funding tranche, e.g. `grace`, `dividends`, `securities`,
    /// `heloc`. The engine's waterfall decides; the client renders the
    /// label as-is.
    pub tranche: String,
    /// Cost-to-date rows (interest accrued, fees, total).
    pub cost_rows: Vec<DrawCostRow>,
    /// What the same purchase would have cost paid in cash - the
    /// counterfactual a transparency view renders next to the actual.
    pub cash_equivalent_cost: Decimal,
    /// The merchant name or description, when the instrument carried it.
    pub description: Option<String>,
}

/// A sweep setting: the customer's configuration of the asynchronous
/// repayment waterfall - which sources may repay, in what order.
///
/// The ORDER is the engine's policy; the customer chooses which sources
/// participate (opt-in only: a source not enabled never sweeps).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SweepSetting {
    /// Machine key, e.g. `dividends`, `linked_account`, `payroll`.
    pub source: String,
    /// What the customer reads.
    pub label: String,
    /// Whether the source participates in the sweep.
    pub enabled: bool,
    /// An optional per-sweep cap (money as a decimal value).
    pub cap: Option<Decimal>,
}
