// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # bank8-branch-contracts
//!
//! Wire types for the Bank8:Branch HTTP API.
//!
//! The structural invariant here is that **a shift summary is computed from
//! recorded movements**, so `expected_cash` in the summary is reproducible at
//! any time rather than a cached client total. `variance` is always present:
//! a zero is an explicit assertion that the drawer balanced, not a default.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An office in the branch hierarchy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Office {
    /// Office id.
    pub id: Uuid,
    /// Short code (unique per environment).
    pub code: String,
    /// Display name.
    pub name: String,
    /// Dot-path hierarchy, e.g. `.0001.0007.`.
    pub hierarchy: String,
    /// Parent office.
    pub parent_id: Option<Uuid>,
    /// Whether the office may take new work.
    pub active: bool,
}

/// A teller with cash limits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Teller {
    /// Teller id.
    pub id: Uuid,
    /// Owning office.
    pub office_id: Uuid,
    /// Display name.
    pub name: String,
    /// Ledger account representing the drawer's cash.
    pub drawer_account_id: Option<Uuid>,
    /// Per-transaction limit (`0` = unlimited).
    pub txn_limit: Decimal,
    /// Per-shift limit (`0` = unlimited).
    pub shift_limit: Decimal,
    /// `active` | `inactive`.
    pub status: String,
}

/// A cashier session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashierSession {
    /// Session id.
    pub id: Uuid,
    /// Owning teller.
    pub teller_id: Uuid,
    /// `open` | `closed`.
    pub status: String,
    /// When the shift opened.
    pub opened_at: chrono::DateTime<chrono::Utc>,
    /// When the shift closed.
    pub closed_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Expected cash, computed from recorded movements.
    pub expected_cash: Option<Decimal>,
    /// Physical count supplied at close.
    pub counted_cash: Option<Decimal>,
    /// `counted - expected`; positive is a surplus.
    pub variance: Option<Decimal>,
}

/// One movement in a shift summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftMovement {
    /// `cash_deposit` | `cash_withdrawal` | `allocation` | `settlement` |
    /// `vault_out` | `vault_in`.
    pub kind: String,
    /// Amount moved.
    pub amount: Decimal,
    /// ISO 4217 code.
    pub denomination: String,
    /// The ledger posting that moved it.
    pub ledger_posting_id: Uuid,
}

/// A server-generated shift summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShiftSummary {
    /// Session id.
    pub session_id: Uuid,
    /// Owning teller.
    pub teller_id: Uuid,
    /// `open` | `closed`.
    pub status: String,
    /// Every recorded movement, in order.
    pub movements: Vec<ShiftMovement>,
    /// Expected cash, recomputed from the movements.
    pub expected_cash: Decimal,
    /// Physical count, once closed.
    pub counted_cash: Option<Decimal>,
    /// Variance, once closed (zero is an explicit assertion).
    pub variance: Option<Decimal>,
}

/// Acknowledgement of a cash movement.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashMovementAck {
    /// The local transaction row.
    pub transaction_id: Uuid,
    /// Owning session.
    pub session_id: Uuid,
    /// Movement kind.
    pub kind: String,
    /// Amount moved.
    pub amount: Decimal,
    /// The ledger posting that moved it.
    pub ledger_posting_id: Uuid,
    /// Expected cash after this movement.
    pub expected_cash_after: Decimal,
}

/// A vault transfer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultTransfer {
    /// Transfer id.
    pub id: Uuid,
    /// `internal` | `external`.
    pub kind: String,
    /// Amount in transit.
    pub amount: Decimal,
    /// ISO 4217 code.
    pub denomination: String,
    /// `in_transit` | `received` | `cancelled`.
    pub status: String,
    /// The posting that took the funds out of the source.
    pub out_posting_id: Option<Uuid>,
    /// The posting that landed them at the destination.
    pub in_posting_id: Option<Uuid>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_serialises_as_a_string() {
        let ack = CashMovementAck {
            transaction_id: Uuid::nil(),
            session_id: Uuid::nil(),
            kind: "cash_deposit".into(),
            amount: "250.00".parse().unwrap(),
            ledger_posting_id: Uuid::nil(),
            expected_cash_after: "1250.00".parse().unwrap(),
        };
        let json = serde_json::to_value(&ack).expect("serialise");
        assert_eq!(json["amount"], serde_json::Value::String("250.00".into()));
    }

    #[test]
    fn a_summary_round_trips_with_a_zero_variance() {
        let summary = ShiftSummary {
            session_id: Uuid::nil(),
            teller_id: Uuid::nil(),
            status: "closed".into(),
            movements: vec![],
            expected_cash: "1000.00".parse().unwrap(),
            counted_cash: Some("1000.00".parse().unwrap()),
            variance: Some(Decimal::ZERO),
        };
        let back: ShiftSummary =
            serde_json::from_str(&serde_json::to_string(&summary).unwrap()).unwrap();
        // A zero variance must survive the round trip as a present value -
        // it is an assertion that the drawer balanced.
        assert_eq!(back.variance, Some(Decimal::ZERO));
    }

    #[test]
    fn hierarchy_path_is_stable_on_the_wire() {
        let office = Office {
            id: Uuid::nil(),
            code: "0007".into(),
            name: "Downtown".into(),
            hierarchy: ".0001.0007.".into(),
            parent_id: None,
            active: true,
        };
        let json = serde_json::to_string(&office).unwrap();
        let back: Office = serde_json::from_str(&json).unwrap();
        assert_eq!(back.hierarchy, ".0001.0007.");
    }
}
