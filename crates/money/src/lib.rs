// SPDX-FileCopyrightText: Copyright Logically Magic Inc. <hello@logicallymagic.com>
// SPDX-FileCopyrightText: Copyright Hamid Jahanzad <Hamid@Jahanzad.com>
// SPDX-FileCopyrightText: Copyright Contributors to the Bank8:SDK
// SPDX-License-Identifier: Apache-2.0

//! # Exact allocation of money between weighted parties
//!
//! Banking repeatedly divides a fixed sum: a dividend across shareholders, a
//! repayment across syndication participants, a fee across products, interest
//! across accounts. Every one of those is the same problem, and it has exactly
//! one correct answer.
//!
//! # The problem
//!
//! A declared amount is a fixed sum of money. Dividing it by weights produces
//! fractions of a currency unit, and rounding each party independently loses or
//! creates money:
//!
//! * **Round down each share** - three equal holders of 100.00 are owed
//!   33.333 each; rounding gives 33.33 three times, so 99.99 is distributed and a
//!   cent is stranded. Every period. Forever. The declaration never discharges.
//! * **Round up each share** - the same case pays 100.02, more than was declared.
//! * **Round half-up** - is not a floor at all: it can round a share UP, and
//!   clamping that with `.min(exact)` returns the *unrounded* value, leaving a
//!   party with more decimal places than the currency has.
//! * **Divide with a float** - a `double` holding money cannot reliably reproduce
//!   the amount it was given, so the parts drift even before rounding.
//!
//! # The answer: largest remainder
//!
//! Floor every share at the currency scale, then hand the leftover units of
//! currency to the parties with the largest fractional parts. The parts sum to
//! the whole exactly, by construction, and the tie-break is deterministic so two
//! runs over the same inputs allocate identically.
//!
//! This is the single implementation for the whole vertical. A second copy is how
//! one gets fixed and the other does not - and the failure mode is money.
//!
//! ```
//! use bank8_money::allocate;
//! use rust_decimal::Decimal;
//!
//! // 100.00 across three equal weights: 33.34 + 33.33 + 33.33, not 99.99.
//! let out = allocate(
//!     "100".parse::<Decimal>().unwrap(),
//!     &["1".parse().unwrap(), "1".parse().unwrap(), "1".parse().unwrap()],
//!     2,
//! )
//! .unwrap();
//! let total: Decimal = out.iter().map(|a| a.amount).sum();
//! assert_eq!(total, "100".parse::<Decimal>().unwrap());
//! ```

use rust_decimal::{Decimal, RoundingStrategy};

/// Why an allocation could not be performed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocationError {
    /// Nothing to allocate to. Refusing beats returning an empty result that a
    /// caller treats as "paid nothing" while the money stays unaccounted for.
    NoParties,
    /// The amount must be positive: zero is not a distribution, and a negative
    /// amount is a clawback, which is a different event with different rules.
    NonPositiveAmount { amount: Decimal },
    /// A negative weight would divert another party's share.
    NegativeWeight { index: usize, weight: Decimal },
    /// Every weight is zero, so there is nothing to divide by. Paying out in this
    /// state would hand the whole amount to whoever sorted first.
    ZeroTotalWeight,
}

impl std::fmt::Display for AllocationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoParties => write!(f, "there is nothing to allocate to"),
            Self::NonPositiveAmount { amount } => {
                write!(f, "amount to allocate must be positive, got {amount}")
            }
            Self::NegativeWeight { index, weight } => write!(
                f,
                "weight at index {index} is {weight}; weights are proportions, not signed positions"
            ),
            Self::ZeroTotalWeight => write!(
                f,
                "every weight is zero, so the amount has no proportions to divide by"
            ),
        }
    }
}

impl std::error::Error for AllocationError {}

/// One party's share of the allocated amount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
    /// Position in the input slice, so a caller can map back without relying on
    /// amounts being unique.
    pub index: usize,
    /// This party's part of the amount, at the requested currency scale. The
    /// shares sum to the input amount exactly.
    pub amount: Decimal,
}

/// Split `amount` between `weights` in proportion, at `scale` decimal places.
///
/// Weights may be fractional and are only ever proportions: 1:3 and 10:30
/// allocate identically. The returned shares sum to `amount` **exactly**.
///
/// A zero weight is legitimate and receives zero: a participant who holds
/// nothing in a period is still a participant. Negative weights are refused.
///
/// # Errors
///
/// [`AllocationError`] when there is nothing to allocate to, the amount is not
/// positive, a weight is negative, or all weights are zero.
pub fn allocate(
    amount: Decimal,
    weights: &[Decimal],
    scale: u32,
) -> Result<Vec<Share>, AllocationError> {
    if weights.is_empty() {
        return Err(AllocationError::NoParties);
    }
    if amount <= Decimal::ZERO {
        return Err(AllocationError::NonPositiveAmount { amount });
    }

    let mut total_weight = Decimal::ZERO;
    for (index, w) in weights.iter().enumerate() {
        if *w < Decimal::ZERO {
            return Err(AllocationError::NegativeWeight { index, weight: *w });
        }
        total_weight += *w;
    }
    if total_weight <= Decimal::ZERO {
        return Err(AllocationError::ZeroTotalWeight);
    }

    // The smallest unit of currency at this scale, e.g. 0.01 at scale 2.
    let step = Decimal::new(1, scale);

    // Floor each exact share, remembering what flooring dropped. A TRUE floor is
    // `RoundingStrategy::ToZero`: `round_dp` is half-up and can round a share UP,
    // and clamping that with `.min(exact)` returns the unrounded value - which
    // leaves the party holding more decimal places than the currency has.
    let mut amounts: Vec<Decimal> = Vec::with_capacity(weights.len());
    let mut fractions: Vec<Decimal> = Vec::with_capacity(weights.len());
    let mut distributed = Decimal::ZERO;
    for w in weights {
        let exact = amount * *w / total_weight;
        let floored = exact.round_dp_with_strategy(scale, RoundingStrategy::ToZero);
        distributed += floored;
        amounts.push(floored);
        fractions.push(exact - floored);
    }

    // Hand out what flooring left behind, largest fractional part first.
    //
    // Quantised to the currency step so the loop always terminates: a caller whose
    // `amount` carries more precision than `scale` would otherwise leave a
    // leftover that is not a whole number of steps, and decrementing it by `step`
    // forever would hang a scheduled job rather than fail.
    let mut leftover =
        (amount - distributed).round_dp_with_strategy(scale, RoundingStrategy::ToZero);
    if !leftover.is_zero() {
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_by(|&a, &b| {
            // Largest fractional part first; index is the deterministic tie-break
            // so the same register allocates identically on a rerun.
            fractions[b].cmp(&fractions[a]).then_with(|| a.cmp(&b))
        });
        // Bounded by construction (the leftover cannot exceed `amount`), but
        // capped so a future change to the quantisation cannot spin inside COB.
        let max_steps = (amount / step)
            .trunc()
            .to_string()
            .parse::<usize>()
            .unwrap_or(usize::MAX);
        let mut guard = 0usize;
        while leftover > Decimal::ZERO && guard <= max_steps {
            amounts[order[guard % order.len()]] += step;
            leftover -= step;
            guard += 1;
        }
    }

    Ok(amounts
        .into_iter()
        .enumerate()
        .map(|(index, amount)| Share { index, amount })
        .collect())
}

/// Split `amount` between weighted parties and return only the amounts, in input
/// order.
///
/// Convenience for callers that index their own parties positionally - the common
/// case, since a caller usually has the weights and the identities in the same
/// vector.
pub fn allocate_amounts(
    amount: Decimal,
    weights: &[Decimal],
    scale: u32,
) -> Result<Vec<Decimal>, AllocationError> {
    Ok(allocate(amount, weights, scale)?
        .into_iter()
        .map(|s| s.amount)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Decimal {
        s.parse().expect("decimal literal")
    }

    fn sum(shares: &[Share]) -> Decimal {
        shares.iter().map(|s| s.amount).sum()
    }

    #[test]
    fn an_even_split_is_exact() {
        let out = allocate(d("300"), &[d("100"), d("100"), d("100")], 2).expect("ok");
        assert_eq!(out.len(), 3);
        for s in &out {
            assert_eq!(s.amount, d("100.00"));
        }
        assert_eq!(sum(&out), d("300"));
    }

    #[test]
    fn an_indivisible_amount_still_sums_to_the_whole() {
        // The case that motivates largest remainder: 100.00 across three equal
        // parties. Naive rounding leaves a cent behind.
        let out = allocate(d("100"), &[d("1"), d("1"), d("1")], 2).expect("ok");
        assert_eq!(sum(&out), d("100"), "the parts must sum to the whole");
    }

    #[test]
    fn no_cent_is_created_or_destroyed_across_many_shapes() {
        // Property sweep: every amount must be distributed exactly, whatever the
        // weights look like. A stranded cent per period is invisible in a single
        // case, which is why this is a sweep.
        let sets: &[&[&str]] = &[
            &["1", "1", "1"],
            &["1", "3"],
            &["0.5", "1.25", "13.7"],
            &["1", "1", "1", "1", "1", "1", "1"],
            &["7", "11", "13"],
            &["0.000001", "1000000"],
        ];
        for ws in sets {
            let weights: Vec<Decimal> = ws.iter().map(|w| d(w)).collect();
            for amount in ["0.01", "0.02", "1", "99.99", "1234.56", "1000000.00"] {
                let out = allocate(d(amount), &weights, 2).expect("ok");
                assert_eq!(
                    sum(&out),
                    d(amount),
                    "weights {ws:?} amount {amount} must distribute exactly"
                );
            }
        }
    }

    #[test]
    fn every_share_is_at_the_currency_scale() {
        // No party may end up with more decimal places than the currency has.
        let out = allocate(d("100"), &[d("1"), d("1"), d("1")], 2).expect("ok");
        for s in &out {
            assert_eq!(
                s.amount.round_dp(2),
                s.amount,
                "share {} carries more precision than the currency",
                s.amount
            );
        }
    }

    #[test]
    fn allocation_is_proportional_to_weights() {
        let out = allocate(d("400"), &[d("100"), d("300")], 2).expect("ok");
        assert_eq!(out[0].amount, d("100.00"));
        assert_eq!(out[1].amount, d("300.00"));
    }

    #[test]
    fn weights_are_proportions_not_absolute_values() {
        // 1:3 and 10:30 must allocate identically.
        let a = allocate(d("400"), &[d("1"), d("3")], 2).expect("ok");
        let b = allocate(d("400"), &[d("10"), d("30")], 2).expect("ok");
        assert_eq!(a, b);
    }

    #[test]
    fn the_result_is_stable_within_a_run() {
        // Same inputs, same allocation - including the tie-break.
        let w = [d("1"), d("1"), d("1")];
        let a = allocate(d("10"), &w, 2).expect("ok");
        let b = allocate(d("10"), &w, 2).expect("ok");
        assert_eq!(a, b);
    }

    #[test]
    fn an_empty_party_set_is_refused() {
        assert_eq!(
            allocate(d("100"), &[], 2).expect_err("must refuse"),
            AllocationError::NoParties
        );
    }

    #[test]
    fn a_non_positive_amount_is_refused() {
        let w = [d("10")];
        assert!(matches!(
            allocate(Decimal::ZERO, &w, 2).expect_err("must refuse"),
            AllocationError::NonPositiveAmount { .. }
        ));
        assert!(matches!(
            allocate(d("-5"), &w, 2).expect_err("must refuse"),
            AllocationError::NonPositiveAmount { .. }
        ));
    }

    #[test]
    fn a_negative_weight_is_refused() {
        // A negative weight would divert another party's share.
        let err = allocate(d("100"), &[d("10"), d("-2")], 2).expect_err("must refuse");
        assert!(matches!(
            err,
            AllocationError::NegativeWeight { index: 1, .. }
        ));
    }

    #[test]
    fn a_zero_weight_is_legitimate_and_receives_nothing() {
        // A participant who holds nothing this period is still a participant.
        let out = allocate(d("100"), &[d("1"), d("0")], 2).expect("ok");
        assert_eq!(out[0].amount, d("100.00"));
        assert_eq!(out[1].amount, Decimal::ZERO);
    }

    #[test]
    fn all_weights_zero_is_refused() {
        let err = allocate(d("100"), &[d("0"), d("0")], 2).expect_err("must refuse");
        assert_eq!(err, AllocationError::ZeroTotalWeight);
    }

    #[test]
    fn a_tiny_amount_still_reaches_one_party() {
        // One cent among many cannot be split, but it must not vanish.
        let out = allocate(d("0.01"), &[d("1"), d("1"), d("1")], 2).expect("ok");
        assert_eq!(sum(&out), d("0.01"));
        assert_eq!(
            out.iter().filter(|s| !s.amount.is_zero()).count(),
            1,
            "exactly one party receives the indivisible cent"
        );
    }

    #[test]
    fn a_scale_of_zero_allocates_whole_units() {
        // A zero-decimal currency (e.g. JPY) must still distribute exactly.
        let out = allocate(d("100"), &[d("1"), d("1"), d("1")], 0).expect("ok");
        assert_eq!(sum(&out), d("100"));
        for s in &out {
            assert!(s.amount.fract().is_zero(), "JPY shares are whole units");
        }
    }

    #[test]
    fn an_over_precise_amount_does_not_hang() {
        // `allocate` is public and a caller could pass more precision than the
        // currency has. The remainder loop must still terminate - a hang inside a
        // scheduled job would stop the whole run.
        let out = allocate(d("100.005"), &[d("1"), d("1")], 2).expect("ok");
        let total = sum(&out);
        assert!(total <= d("100.01"), "must never distribute more");
        assert!(total >= d("100.00"), "and must not lose a whole cent");
    }

    #[test]
    fn allocate_amounts_preserves_input_order() {
        let out = allocate_amounts(d("100"), &[d("1"), d("3")], 2).expect("ok");
        assert_eq!(out, vec![d("25.00"), d("75.00")]);
    }
}
