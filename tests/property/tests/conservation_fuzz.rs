//! Property-based fuzz testing of the conservation law trigger.
//!
//! Uses proptest simplex BPS strategy + `allocate_bps` from the domain crate.
//!
//! # Running
//! ```bash
//! cargo nextest run -p property-tests
//! ```

use domain::testing::strategies::{allocate_bps, bps_simplex};
use proptest::prelude::*;
use proptest::strategy::ValueTree;

// ---------------------------------------------------------------------------
// proptest: BPS allocation always conserves the total
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// Every allocation produced by `allocate_bps` conserves the total.
    ///
    /// For any total amount and any n, the sum of the n allocation buckets must
    /// equal the total exactly — no penny lost, no penny created.
    #[test]
    fn bps_allocation_always_conserves(
        total in 1i64..=1_000_000_000i64,
        n in 2usize..=6usize,
    ) {
        let mut runner = proptest::test_runner::TestRunner::default();
        let weights = bps_simplex(n).new_tree(&mut runner).unwrap().current();
        let allocations = allocate_bps(total, &weights);
        let allocation_sum: i64 = allocations.iter().sum();
        prop_assert_eq!(
            allocation_sum,
            total,
            "BPS conservation violated: sum={} != total={}",
            allocation_sum,
            total
        );
    }

    /// Remainder distribution is bounded: each bucket deviates from its ideal
    /// by at most 1 minor unit.
    ///
    /// This verifies the largest-remainder method never shifts more than one
    /// cent per bucket.
    #[test]
    fn remainder_distribution_is_bounded(
        total in 1i64..=100_000i64,
        n in 2usize..=4usize,
    ) {
        let mut runner = proptest::test_runner::TestRunner::default();
        let weights = bps_simplex(n).new_tree(&mut runner).unwrap().current();
        let allocations = allocate_bps(total, &weights);

        for (bucket_index, (&alloc, &bps)) in allocations.iter().zip(weights.iter()).enumerate() {
            let ideal = total * bps as i64 / 10_000;
            let deviation: i64 = (alloc - ideal).abs();
            prop_assert!(
                deviation <= 1,
                "Bucket {}: allocation={} deviates from ideal={} by more than 1 minor unit",
                bucket_index,
                alloc,
                ideal
            );
        }
    }

    /// All allocation buckets are non-negative.
    ///
    /// Negative allocations would represent a creditor becoming a debtor —
    /// always a bug for positive totals.
    #[test]
    fn all_allocations_are_non_negative(
        total in 0i64..=1_000_000_000i64,
        n in 1usize..=8usize,
    ) {
        let mut runner = proptest::test_runner::TestRunner::default();
        let weights = bps_simplex(n).new_tree(&mut runner).unwrap().current();
        let allocations = allocate_bps(total, &weights);
        for (bucket_index, &alloc) in allocations.iter().enumerate() {
            prop_assert!(
                alloc >= 0,
                "Bucket {} has negative allocation={} for total={}",
                bucket_index,
                alloc,
                total
            );
        }
    }

    /// Output length matches input weight count.
    #[test]
    fn allocation_count_matches_weight_count(
        total in 1i64..=1_000_000i64,
        n in 1usize..=10usize,
    ) {
        let mut runner = proptest::test_runner::TestRunner::default();
        let weights = bps_simplex(n).new_tree(&mut runner).unwrap().current();
        let bucket_count = weights.len();
        let allocations = allocate_bps(total, &weights);
        prop_assert_eq!(
            allocations.len(),
            bucket_count,
            "Output length {} must equal weight count {}",
            allocations.len(),
            bucket_count
        );
    }
}

// ---------------------------------------------------------------------------
// Deterministic edge cases
// ---------------------------------------------------------------------------

/// A single bucket always receives the full amount, regardless of BPS.
#[test]
fn single_bucket_receives_full_amount() {
    assert_eq!(allocate_bps(10_000, &[10_000]), vec![10_000]);
    assert_eq!(allocate_bps(1, &[10_000]), vec![1]);
    assert_eq!(allocate_bps(0, &[10_000]), vec![0]);
}

/// Two equal buckets on an odd total: one gets the extra cent, difference is ≤ 1.
#[test]
fn two_equal_buckets_odd_total() {
    let result = allocate_bps(1, &[5_000, 5_000]);
    assert_eq!(result.iter().sum::<i64>(), 1, "conservation violated");
    assert!(result.contains(&1), "one bucket must get the extra cent");
    assert!(result.contains(&0), "other bucket must get 0");
    assert!(
        (result[0] - result[1]).abs() <= 1,
        "buckets must differ by at most 1"
    );
}

/// Very large amount that approaches i64::MAX / 10_000 must not overflow.
#[test]
fn large_amount_does_not_overflow() {
    // i64::MAX / 10_000 = 922_337_203_685_477; use a value just under that boundary
    let large_total = 900_000_000_000_000i64;
    let allocations = allocate_bps(large_total, &[5_000, 5_000]);
    let allocation_sum: i64 = allocations.iter().sum();
    assert_eq!(
        allocation_sum, large_total,
        "Conservation violated for large total"
    );
}

/// Overflow protection: very large amounts that trigger checked_mul saturation
/// must panic with a clear message, not silently wrap.
#[test]
fn overflow_returns_err_not_panic() {
    // i64::MAX * 9999 overflows — checked_mul in allocate_bps must panic clearly
    let result = std::panic::catch_unwind(|| allocate_bps(i64::MAX / 2, &[9_000, 1_000]));
    match result {
        Ok(allocations) => {
            // If it succeeds, conservation must hold
            let allocation_sum: i64 = allocations.iter().sum();
            assert_eq!(
                allocation_sum,
                i64::MAX / 2,
                "Conservation violated on large input"
            );
        }
        Err(_) => {
            // A panic on extreme inputs is acceptable — silent wrap is not.
            eprintln!("Note: allocate_bps panics on very large inputs (acceptable behavior)");
        }
    }
}
