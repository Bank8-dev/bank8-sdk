// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # bank8-accounting-contracts
//!
//! Wire types for the Bank8:Accounting HTTP API. See the crate `README.md`
//! for the design overview and the wire-format invariants.
//!
//! Two invariants are structural and must survive any change here:
//!
//! 1. **Money is never a float.** Every amount is a decimal string on the
//!    wire (`rust_decimal` with `serde-with-str`), because a trial balance
//!    that rounds differently in transit cannot be reconciled.
//! 2. **A book that does not balance is an error, not a value.** The
//!    statement types carry `balanced: bool`, but a consumer must treat
//!    `false` as a failure; the service itself returns `409` rather than
//!    serving one.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A chart-of-accounts node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlAccount {
    /// Account id (unique within the environment).
    pub id: Uuid,
    /// Short accounting code (e.g. `1000`).
    pub code: String,
    /// Display name.
    pub name: String,
    /// `asset` | `liability` | `equity` | `income` | `expense`.
    pub account_type: String,
    /// `debit` | `credit` - the side that increases this account.
    pub normal_balance: String,
    /// Parent node, if any.
    pub parent_id: Option<Uuid>,
    /// Whether the account may receive new lines.
    pub active: bool,
    /// Optional description.
    pub description: Option<String>,
}

/// A product→GL activity mapping rule.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MappingRule {
    /// Rule id.
    pub id: Uuid,
    /// Ledger product type this rule applies to.
    pub product_type: String,
    /// Ledger instruction type (uppercase convention).
    pub instruction_type: String,
    /// Debit side.
    pub debit_gl_account_id: Uuid,
    /// Credit side.
    pub credit_gl_account_id: Uuid,
    /// Specificity; higher wins when several rules match.
    pub priority: i32,
}

/// One journal line.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalLine {
    /// GL account the line posts to.
    pub gl_account_id: Uuid,
    /// Debit amount (zero when the line is a credit).
    pub debit: Decimal,
    /// Credit amount (zero when the line is a debit).
    pub credit: Decimal,
    /// ISO 4217 code.
    pub denomination: String,
}

/// One projected journal entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    /// Entry id.
    pub id: Uuid,
    /// The ledger posting this entry projects (idempotency key).
    pub ledger_posting_id: Uuid,
    /// Accounting period label `YYYY-MM`.
    pub period: String,
    /// Value date.
    pub value_date: chrono::NaiveDate,
    /// `posted` | `unmapped` | `reversed`.
    pub status: String,
    /// Balanced debit/credit lines.
    pub lines: Vec<JournalLine>,
}

/// A trial-balance row.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialBalanceRow {
    /// GL account.
    pub gl_account_id: Uuid,
    /// Accounting code.
    pub code: String,
    /// Display name.
    pub name: String,
    /// `asset` | `liability` | `equity` | `income` | `expense`.
    pub account_type: String,
    /// Period debit total.
    pub period_debit: Decimal,
    /// Period credit total.
    pub period_credit: Decimal,
}

/// A period trial balance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialBalance {
    /// `YYYY-MM`.
    pub period: String,
    /// Whether debits equal credits. A `false` here is a failed book - the
    /// HTTP layer returns `409` rather than this body.
    pub balanced: bool,
    /// Rows, ordered by accounting code.
    pub lines: Vec<TrialBalanceRow>,
    /// Sum of period debits.
    pub total_debit: Decimal,
    /// Sum of period credits.
    pub total_credit: Decimal,
}

/// A profit-and-loss row.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfitLossRow {
    /// GL account.
    pub gl_account_id: Uuid,
    /// Accounting code.
    pub code: String,
    /// Display name.
    pub name: String,
    /// `income` | `expense`.
    pub account_type: String,
    /// Net movement in the account's normal direction.
    pub net: Decimal,
}

/// Profit-and-loss for a period.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfitLoss {
    /// `YYYY-MM`.
    pub period: String,
    /// Income rows.
    pub income_lines: Vec<ProfitLossRow>,
    /// Expense rows.
    pub expense_lines: Vec<ProfitLossRow>,
    /// Total income.
    pub total_income: Decimal,
    /// Total expense.
    pub total_expense: Decimal,
    /// Income minus expense.
    pub net_result: Decimal,
}

/// A balance-sheet row.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceSheetRow {
    /// GL account.
    pub gl_account_id: Uuid,
    /// Accounting code.
    pub code: String,
    /// Display name.
    pub name: String,
    /// `asset` | `liability` | `equity`.
    pub account_type: String,
    /// Net movement in the account's normal direction.
    pub net: Decimal,
}

/// A balance sheet as of a period end.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BalanceSheet {
    /// `YYYY-MM`.
    pub period: String,
    /// Asset rows.
    pub asset_lines: Vec<BalanceSheetRow>,
    /// Liability rows.
    pub liability_lines: Vec<BalanceSheetRow>,
    /// Equity rows.
    pub equity_lines: Vec<BalanceSheetRow>,
    /// Total assets.
    pub total_assets: Decimal,
    /// Total liabilities.
    pub total_liabilities: Decimal,
    /// Total equity.
    pub total_equity: Decimal,
    /// Net result not yet rolled into retained earnings.
    pub accumulated_result: Decimal,
    /// Whether assets equal liabilities + equity + accumulated result.
    pub balanced: bool,
}

/// An accounting period.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlPeriod {
    /// Period id.
    pub id: Uuid,
    /// `YYYY-MM`.
    pub period: String,
    /// First day of the period.
    pub period_start: chrono::NaiveDate,
    /// Last day of the period.
    pub period_end: chrono::NaiveDate,
    /// `open` | `closed`.
    pub status: String,
}

/// An effective-dated FX rate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FxRate {
    /// Rate id.
    pub id: Uuid,
    /// Base currency.
    pub base_currency: String,
    /// Quote currency.
    pub quote_currency: String,
    /// Units of quote per one unit of base.
    pub rate: Decimal,
    /// Date the rate becomes effective.
    pub effective_from: chrono::NaiveDate,
}

/// Revaluation outcome for one position.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevaluationLine {
    /// Ledger account (as projected into the GL).
    pub ledger_account_id: Uuid,
    /// Position currency.
    pub denomination: String,
    /// Rate applied.
    pub rate_used: Decimal,
    /// Gain (positive) or loss (negative) in the reporting currency.
    pub revaluation_amount: Decimal,
}

/// A revaluation run result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevaluationRun {
    /// `YYYY-MM`.
    pub period: String,
    /// Whether money was moved or the run was a preview.
    pub dry_run: bool,
    /// Per-position outcomes.
    pub lines: Vec<RevaluationLine>,
    /// Total gain/loss.
    pub total: Decimal,
}

/// Derive the accounting period label (`YYYY-MM`) for a date.
///
/// Mirrors the service's own derivation so clients can key requests without
/// guessing - a mismatch here would ask for a period the book never wrote.
pub fn period_for(date: chrono::NaiveDate) -> String {
    use chrono::Datelike as _;
    format!("{:04}-{:02}", date.year(), date.month())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_for_matches_the_service_convention() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        assert_eq!(period_for(d), "2026-11");
        let d = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert_eq!(
            period_for(d),
            "2026-01",
            "single-digit months stay zero-padded"
        );
    }

    #[test]
    fn money_serialises_as_a_string() {
        let line = JournalLine {
            gl_account_id: Uuid::nil(),
            debit: "10.50".parse().unwrap(),
            credit: Decimal::ZERO,
            denomination: "CAD".into(),
        };
        let json = serde_json::to_value(&line).expect("serialise");
        assert_eq!(
            json["debit"],
            serde_json::Value::String("10.50".into()),
            "money must never become a JSON number"
        );
    }

    #[test]
    fn trial_balance_round_trips() {
        let tb = TrialBalance {
            period: "2026-11".into(),
            balanced: true,
            lines: vec![TrialBalanceRow {
                gl_account_id: Uuid::nil(),
                code: "1000".into(),
                name: "Cash".into(),
                account_type: "asset".into(),
                period_debit: "100.00".parse().unwrap(),
                period_credit: Decimal::ZERO,
            }],
            total_debit: "100.00".parse().unwrap(),
            total_credit: "100.00".parse().unwrap(),
        };
        let json = serde_json::to_string(&tb).expect("serialise");
        let back: TrialBalance = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back.period, tb.period);
        assert!(back.balanced);
        assert_eq!(back.lines.len(), 1);
    }
}
