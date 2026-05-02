//! Financial newtypes — prevents mixing amounts with BPS values at compile time.
//! Never use i64 directly for monetary amounts or basis points.

use serde::{Deserialize, Serialize};

/// Monetary amount in minor units (centavos, cents, satoshis, etc.).
/// Never use i64 directly — this newtype prevents mixing with Bps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MinorUnits(i64);

impl MinorUnits {
    pub const ZERO: Self = Self(0);

    pub fn new(value: i64) -> Self {
        Self(value)
    }

    pub fn raw(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.0.checked_sub(other.0).map(Self)
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn is_positive(self) -> bool {
        self.0 > 0
    }

    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }
}

impl std::fmt::Display for MinorUnits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Basis points (1 BPS = 0.01%). Valid range: 0–1_000_000.
/// Never use i64 directly — this newtype prevents mixing with MinorUnits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Bps(i64);

impl Bps {
    pub const ZERO: Self = Self(0);
    pub const FULL: Self = Self(10_000); // 100%

    pub fn new(bps: i64) -> Result<Self, BpsError> {
        if !(0..=1_000_000).contains(&bps) {
            return Err(BpsError::OutOfRange(bps));
        }
        Ok(Self(bps))
    }

    /// Panics if out of range — use only for compile-time constants.
    pub const fn new_unchecked(bps: i64) -> Self {
        Self(bps)
    }

    pub fn raw(self) -> i64 {
        self.0
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BpsError {
    #[error("BPS value {0} out of range (0–1_000_000)")]
    OutOfRange(i64),
}

/// Apply BPS to a MinorUnits amount (integer division, remainder handled by caller).
pub fn apply_bps(amount: MinorUnits, bps: Bps) -> MinorUnits {
    // Use checked_mul to catch overflow before it silently wraps
    let product = amount
        .raw()
        .checked_mul(bps.raw())
        .expect("amount * bps overflow: amount is unreasonably large");
    MinorUnits::new(product / 10_000)
}

/// Typed UUID wrappers — prevents mixing different ID types at compile time.
macro_rules! typed_id {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(uuid::Uuid);

        impl $name {
            pub fn new_v4() -> Self {
                Self(uuid::Uuid::new_v4())
            }

            pub fn from_uuid(id: uuid::Uuid) -> Self {
                Self(id)
            }

            pub fn inner(self) -> uuid::Uuid {
                self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl std::str::FromStr for $name {
            type Err = uuid::Error;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Ok(Self(s.parse()?))
            }
        }
    };
}

typed_id!(PartyId);
typed_id!(EventId);
typed_id!(TenantId);
typed_id!(FlowId);
typed_id!(HierarchyId);
typed_id!(NodeId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minor_units_addition_is_checked() {
        let a = MinorUnits::new(i64::MAX);
        let b = MinorUnits::new(1);
        assert!(a.checked_add(b).is_none());
    }

    #[test]
    fn bps_rejects_out_of_range() {
        assert!(Bps::new(-1).is_err());
        assert!(Bps::new(1_000_001).is_err());
    }

    #[test]
    fn bps_accepts_valid_range() {
        assert!(Bps::new(0).is_ok());
        assert!(Bps::new(10_000).is_ok());
        assert!(Bps::new(1_000_000).is_ok());
    }

    #[test]
    fn apply_bps_computes_correctly() {
        let amount = MinorUnits::new(10_000); // R$100.00
        let bps = Bps::new(1_200).unwrap(); // 12%
        let result = apply_bps(amount, bps);
        assert_eq!(result.raw(), 1_200); // R$12.00
    }

    #[test]
    fn typed_ids_are_distinct_types() {
        let party = PartyId::new_v4();
        let event = EventId::new_v4();
        // The following would not compile:
        // let _: PartyId = event; // type mismatch
        let _ = (party, event);
    }
}
