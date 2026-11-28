// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # bank8-lending-contracts
//!
//! Wire types for the Bank8:Lending HTTP API.
//!
//! Two invariants are structural and must survive any change here:
//!
//! 1. **A schedule closes to zero.** `SchedulePreview::principal_total` is
//!    the sum of the principal installments, and the service refuses to emit
//!    a schedule whose final period cannot absorb the residual. A client may
//!    therefore assert `principal_total == requested_principal`.
//! 2. **Money is never a float.** Every amount is a decimal string on the
//!    wire; an amortization rounded differently in transit cannot close.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A lending product.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoanProduct {
    /// Product id.
    pub id: Uuid,
    /// Display name.
    pub name: String,
    /// The ledger product accounts bind to, if any.
    pub ledger_product_id: Option<Uuid>,
    /// `draft` | `active` | `deprecated`.
    pub status: String,
    /// Optional description.
    pub description: Option<String>,
}

/// A pinned set of lending terms.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoanProductVersion {
    /// Version id.
    pub id: Uuid,
    /// Owning product.
    pub loan_product_id: Uuid,
    /// Monotonic version number.
    pub version: i32,
    /// `equal_installment` | `equal_principal`.
    pub amortization_method: String,
    /// `declining_balance` | `flat`.
    pub interest_method: String,
    /// `30_360` | `actual_365`.
    pub day_count: String,
    /// Annual nominal rate as a fraction.
    pub annual_rate: Decimal,
    /// Minimum term in months.
    pub min_term_months: i32,
    /// Maximum term in months.
    pub max_term_months: i32,
    /// Repayment precedence, e.g. `penalty,fee,interest,principal`.
    pub allocation_order: String,
    /// Grace days before an installment is delinquent.
    pub grace_days: i32,
}

/// One previewed installment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulePeriod {
    /// 1-based installment number.
    pub period_no: i32,
    /// Due date.
    pub due_date: chrono::NaiveDate,
    /// Principal due.
    pub principal_due: Decimal,
    /// Interest due.
    pub interest_due: Decimal,
    /// Fee due.
    pub fee_due: Decimal,
}

/// A schedule preview (writes nothing).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulePreview {
    /// Sum of principal installments - equals the requested principal.
    pub principal_total: Decimal,
    /// Total interest over the term.
    pub interest_total: Decimal,
    /// Total fees over the term.
    pub fee_total: Decimal,
    /// Whether the schedule amortizes exactly.
    pub closes_to_zero: bool,
    /// The installments.
    pub periods: Vec<SchedulePeriod>,
}

/// A loan application.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoanApplication {
    /// Application id.
    pub id: Uuid,
    /// Applicant.
    pub customer_id: Uuid,
    /// Requested product.
    pub loan_product_id: Uuid,
    /// Requested amount.
    pub requested_amount: Decimal,
    /// Requested term in months.
    pub requested_term_months: i32,
    /// ISO 4217 code.
    pub denomination: String,
    /// `draft` | `submitted` | `approved` | `rejected`.
    pub status: String,
    /// Decision rationale, when recorded.
    pub decision_reason: Option<String>,
}

/// A loan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Loan {
    /// Loan id.
    pub id: Uuid,
    /// Borrower.
    pub customer_id: Uuid,
    /// The ledger asset account the loan draws against.
    pub ledger_account_id: Option<Uuid>,
    /// ISO 4217 code.
    pub denomination: String,
    /// Amount granted.
    pub commitment: Decimal,
    /// Amount actually disbursed.
    pub principal_disbursed: Decimal,
    /// Annual rate pinned at opening.
    pub annual_rate: Decimal,
    /// Term in months.
    pub term_months: i32,
    /// Opening date.
    pub start_date: chrono::NaiveDate,
    /// `opened` | `disbursed` | `restructured` | `written_off` | `closed`.
    pub status: String,
    /// Current schedule revision.
    pub schedule_revision: i32,
}

/// A schedule period with its paid state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoanSchedulePeriod {
    /// 1-based installment number.
    pub period_no: i32,
    /// Due date.
    pub due_date: chrono::NaiveDate,
    /// Principal due.
    pub principal_due: Decimal,
    /// Interest due.
    pub interest_due: Decimal,
    /// Fee due.
    pub fee_due: Decimal,
    /// Principal paid so far.
    pub principal_paid: Decimal,
    /// Interest paid so far.
    pub interest_paid: Decimal,
    /// Fees paid so far.
    pub fee_paid: Decimal,
    /// `unpaid` | `partial` | `paid` | `waived`.
    pub status: String,
}

/// Acknowledgement of a money movement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MovementAck {
    /// Loan the movement belongs to.
    pub loan_id: Uuid,
    /// The local transaction row.
    pub loan_transaction_id: Uuid,
    /// The ledger posting that moved the money.
    pub ledger_posting_id: Uuid,
    /// `disbursement` | `repayment` | `write_off` | `charge_off`.
    pub kind: String,
    /// Amount moved.
    pub amount: Decimal,
    /// Movement status.
    pub status: String,
}

/// Arrears for a loan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Arrears {
    /// Loan id.
    pub loan_id: Uuid,
    /// Days past the oldest unpaid due date.
    pub days_overdue: i32,
    /// Total outstanding across unpaid installments.
    pub amount: Decimal,
    /// The oldest unpaid due date, if any.
    pub oldest_due_date: Option<chrono::NaiveDate>,
}

/// A collections-queue entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionsEntry {
    /// Loan id.
    pub loan_id: Uuid,
    /// Borrower.
    pub customer_id: Uuid,
    /// Delinquency state.
    pub state: String,
    /// Days overdue.
    pub days_overdue: i32,
    /// Outstanding amount.
    pub arrears_amount: Decimal,
    /// ISO 4217 code.
    pub denomination: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_serialises_as_a_string() {
        let ack = MovementAck {
            loan_id: Uuid::nil(),
            loan_transaction_id: Uuid::nil(),
            ledger_posting_id: Uuid::nil(),
            kind: "repayment".into(),
            amount: "1250.75".parse().unwrap(),
            status: "completed".into(),
        };
        let json = serde_json::to_value(&ack).expect("serialise");
        assert_eq!(json["amount"], serde_json::Value::String("1250.75".into()));
    }

    #[test]
    fn a_preview_round_trips_with_its_close_flag() {
        let p = SchedulePreview {
            principal_total: "12000.00".parse().unwrap(),
            interest_total: "480.00".parse().unwrap(),
            fee_total: "0".parse().unwrap(),
            closes_to_zero: true,
            periods: vec![SchedulePeriod {
                period_no: 1,
                due_date: chrono::NaiveDate::from_ymd_opt(2027, 1, 15).unwrap(),
                principal_due: "1000.00".parse().unwrap(),
                interest_due: "40.00".parse().unwrap(),
                fee_due: Decimal::ZERO,
            }],
        };
        let back: SchedulePreview =
            serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert!(back.closes_to_zero);
        assert_eq!(back.periods.len(), 1);
        assert_eq!(back.principal_total, p.principal_total);
    }

    #[test]
    fn a_loan_round_trips() {
        let json = r#"{
            "id":"00000000-0000-0000-0000-000000000001",
            "customer_id":"00000000-0000-0000-0000-000000000002",
            "ledger_account_id":null,
            "denomination":"CAD",
            "commitment":"25000.00",
            "principal_disbursed":"25000.00",
            "annual_rate":"0.075",
            "term_months":36,
            "start_date":"2026-12-01",
            "status":"disbursed",
            "schedule_revision":1
        }"#;
        let loan: Loan = serde_json::from_str(json).expect("deserialise");
        assert_eq!(loan.status, "disbursed");
        assert_eq!(loan.term_months, 36);
        assert!(loan.ledger_account_id.is_none());
    }
}
