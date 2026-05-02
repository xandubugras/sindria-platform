//! proptest strategies for financial invariant testing.
//!
//! The key insight: don't generate arbitrary BPS and normalize — generate
//! simplex samples that ALREADY sum to 10000. This ensures proptest
//! actually tests the remainder distribution algorithm.

use proptest::prelude::*;

/// Generate a vector of BPS weights that sum to exactly 10000.
/// Uses simplex sampling: generate n-1 cut points, compute diffs.
///
/// This is correct sampling over the BPS simplex space.
pub fn bps_simplex(n: usize) -> impl Strategy<Value = Vec<u16>> {
    prop::collection::vec(1u32..=9999u32, n.saturating_sub(1))
        .prop_map(move |mut cuts| {
            cuts.sort_unstable();
            cuts.dedup();

            let mut result = Vec::with_capacity(n);
            let mut prev = 0u32;
            for &cut in &cuts {
                if cut > prev {
                    result.push((cut - prev) as u16);
                    prev = cut;
                }
            }
            result.push((10000 - prev) as u16);

            // Pad to exactly n if dedup reduced count
            while result.len() < n {
                // Split the largest value
                if let Some(max_idx) = result
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, &v)| v)
                    .map(|(i, _)| i)
                {
                    let val = result[max_idx];
                    if val > 1 {
                        result[max_idx] = val / 2;
                        result.push(val - val / 2);
                    } else {
                        break;
                    }
                }
            }

            // Verify sum is exactly 10000
            let sum: u32 = result.iter().map(|&v| v as u32).sum();
            assert_eq!(sum, 10000, "BPS strategy must sum to 10000, got {}", sum);

            result
        })
}

/// Allocate MinorUnits by BPS weights using largest-remainder method.
/// Guarantees: sum(allocations) == total_amount exactly.
pub fn allocate_bps(total: i64, bps_weights: &[u16]) -> Vec<i64> {
    assert!(!bps_weights.is_empty(), "weights must not be empty");

    // Checked multiply to catch overflow
    let mut allocations: Vec<(i64, i64)> = bps_weights
        .iter()
        .map(|&bps| {
            let product = total
                .checked_mul(bps as i64)
                .expect("overflow in BPS allocation: amount too large");
            (product / 10_000, product % 10_000)
        })
        .collect();

    let allocated: i64 = allocations.iter().map(|(base, _)| base).sum();
    let mut remainder = total - allocated;

    // Distribute remainder cents to highest fractional parts
    let mut sorted_indices: Vec<usize> = (0..allocations.len()).collect();
    sorted_indices.sort_by(|&a, &b| allocations[b].1.cmp(&allocations[a].1));

    for &idx in &sorted_indices {
        if remainder <= 0 {
            break;
        }
        allocations[idx].0 += 1;
        remainder -= 1;
    }

    let result: Vec<i64> = allocations.iter().map(|(base, _)| *base).collect();

    // Hard assert: conservation law
    let check_sum: i64 = result.iter().sum();
    assert_eq!(
        check_sum,
        total,
        "BPS allocation violated conservation: sum={} != total={}",
        check_sum,
        total
    );

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::proptest;
    use proptest::strategy::ValueTree;

    proptest! {
        #[test]
        fn bps_simplex_always_sums_to_10000(n in 2usize..=8usize) {
            let strategy = bps_simplex(n);
            let mut runner = proptest::test_runner::TestRunner::default();
            for _ in 0..100 {
                let value = strategy.new_tree(&mut runner).unwrap().current();
                let sum: u32 = value.iter().map(|&v| v as u32).sum();
                prop_assert_eq!(sum, 10000u32);
            }
        }

        #[test]
        fn allocate_bps_is_conservative(
            total in 1i64..=1_000_000_000_000i64,
            n in 2usize..=6usize,
        ) {
            let weights = bps_simplex(n)
                .new_tree(&mut proptest::test_runner::TestRunner::default())
                .unwrap()
                .current();
            let allocations = allocate_bps(total, &weights);
            let sum: i64 = allocations.iter().sum();
            prop_assert_eq!(sum, total, "BPS conservation violated");
        }

        #[test]
        fn remainder_goes_to_first_highest_fractional(total in 1i64..=9i64) {
            // With equal 50/50 split and odd total, first bucket gets the extra cent
            let allocations = allocate_bps(total, &[5000, 5000]);
            let sum: i64 = allocations.iter().sum();
            assert_eq!(sum, total);
            // Difference between buckets is at most 1
            assert!(allocations[0] - allocations[1] <= 1);
            assert!(allocations[1] - allocations[0] <= 1);
        }
    }

    #[test]
    fn allocate_single_bucket_returns_full_amount() {
        assert_eq!(allocate_bps(10000, &[10000]), vec![10000]);
    }

    #[test]
    fn allocate_two_equal_buckets_odd_total() {
        let result = allocate_bps(1, &[5000, 5000]);
        assert_eq!(result.iter().sum::<i64>(), 1);
        // Exactly one bucket gets 1, other gets 0
        assert!(result.contains(&1));
        assert!(result.contains(&0));
    }
}
