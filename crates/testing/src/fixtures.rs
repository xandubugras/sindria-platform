//! Common test data factories.
//!
//! These functions build deterministic or randomized test objects.
//! They are pure (no DB access) unless they take a pool argument.

use uuid::Uuid;

// ---------------------------------------------------------------------------
// ID generators
// ---------------------------------------------------------------------------

/// Generate a fresh UUID string (v4).
pub fn fresh_id() -> String {
    Uuid::new_v4().to_string()
}

/// Generate a deterministic UUID string from a human-readable seed label.
/// Useful for assertions where the exact ID must be known in advance.
pub fn labeled_id(label: &str) -> String {
    // UUID v5 in the DNS namespace gives a stable UUID for a given label.
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    label.hash(&mut hasher);
    let h = hasher.finish();

    // Build a pseudo-UUID from the hash (not crypto-safe, fine for tests).
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        h & 0xffff_ffff,
        (h >> 32) & 0xffff,
        (h >> 48) & 0x0fff,
        ((h >> 56) & 0x3fff) | 0x8000,
        h & 0x0000_ffff_ffff_ffff,
    )
}

// ---------------------------------------------------------------------------
// Source event / idempotency key factories
// ---------------------------------------------------------------------------

/// Build a source_event_id string suitable for `financial_events`.
pub fn source_event_id(label: &str) -> String {
    format!("src-test-{label}-{}", &Uuid::new_v4().to_string()[..8])
}

/// Build an idempotency_key string suitable for `financial_events` or
/// `ingestion_idempotency`.
pub fn idempotency_key(label: &str) -> String {
    format!("idem-test-{label}-{}", &Uuid::new_v4().to_string()[..8])
}

// ---------------------------------------------------------------------------
// Amount factories (minor units / BPS)
// ---------------------------------------------------------------------------

/// BRL minor units: R$100.00.
pub const BRL_100: i64 = 10_000;

/// USD minor units: $100.00.
pub const USD_100: i64 = 10_000;

/// EUR minor units: €100.00.
pub const EUR_100: i64 = 10_000;

/// Convert a decimal amount like 100.50 to minor units (×100).
pub fn to_minor_units(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labeled_id_is_stable() {
        let first = labeled_id("my-tenant");
        let second = labeled_id("my-tenant");
        assert_eq!(first, second, "labeled_id must be deterministic");
    }

    #[test]
    fn labeled_id_differs_across_labels() {
        assert_ne!(labeled_id("tenant-a"), labeled_id("tenant-b"));
    }

    #[test]
    fn to_minor_units_rounds_correctly() {
        assert_eq!(to_minor_units(100.50), 10_050);
        assert_eq!(to_minor_units(0.01), 1);
        assert_eq!(to_minor_units(1000.00), 100_000);
    }
}
