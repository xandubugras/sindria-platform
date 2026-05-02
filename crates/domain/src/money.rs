use serde::{Deserialize, Serialize};
use crate::{errors::DomainError, newtypes::MinorUnits};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Money {
    pub amount: MinorUnits,
    pub currency: Currency,
}

impl Money {
    pub fn new(amount: i64, currency: Currency) -> Self {
        Self { amount: MinorUnits::new(amount), currency }
    }

    pub fn zero(currency: Currency) -> Self {
        Self { amount: MinorUnits::ZERO, currency }
    }

    #[allow(clippy::should_implement_trait)] // returns Result<Self, DomainError> — cannot implement std::ops::Add
    pub fn add(self, other: Self) -> Result<Self, DomainError> {
        if self.currency != other.currency {
            return Err(DomainError::CurrencyMismatch {
                expected: format!("{:?}", self.currency),
                got: format!("{:?}", other.currency),
            });
        }
        let amount = self.amount.checked_add(other.amount)
            .ok_or(DomainError::AmountOverflow)?;
        Ok(Self { amount, currency: self.currency })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Currency {
    BRL,
    USD,
    EUR,
    GBP,
    // Crypto
    BTC,
    ETH,
    USDC,
    // Extensible via string for less common currencies
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_same_currency_works() {
        let a = Money::new(100, Currency::BRL);
        let b = Money::new(200, Currency::BRL);
        let result = a.add(b).unwrap();
        assert_eq!(result.amount.raw(), 300);
    }

    #[test]
    fn adding_different_currencies_fails() {
        let a = Money::new(100, Currency::BRL);
        let b = Money::new(100, Currency::USD);
        assert!(a.add(b).is_err());
    }
}
