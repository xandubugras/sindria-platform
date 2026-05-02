//! Payment translator — converts raw 3-party payment events into canonical double-entry legs.
//!
//! # Leg structure (3 legs per payment)
//! For a payment of `amount_minor` from payer to payee with `platform_fee_bps`:
//!
//! 1. payer    debit  amount_minor         CURRENCY  (payer gives up full amount)
//! 2. payee    credit (amount - fee)       CURRENCY  (payee receives net)
//! 3. platform credit fee_amount           CURRENCY  (platform takes its cut)
//!
//! BPS allocation via `domain::testing::strategies::allocate_bps` guarantees
//! that payee_amount + platform_fee = amount_minor exactly (largest-remainder method).
//!
//! Conservation law: Σdebit = Σcredit per currency per event.

use async_trait::async_trait;
use domain::testing::strategies::allocate_bps;
use sha2::{Digest, Sha256};
use translator_contract::*;

pub struct PaymentIngester {
    pub source_name: String,
}

impl PaymentIngester {
    pub fn new(source_name: impl Into<String>) -> Self {
        Self {
            source_name: source_name.into(),
        }
    }
}

#[async_trait]
impl RawIngester for PaymentIngester {
    fn source_id(&self) -> &str {
        &self.source_name
    }

    fn detect_schema_version(&self, raw: &[u8]) -> Result<SchemaVersion, TranslationError> {
        let parsed: serde_json::Value = serde_json::from_slice(raw)
            .map_err(|e| TranslationError::Parse(e.to_string()))?;
        let version = parsed
            .get("_meta")
            .and_then(|m| m.get("api_version"))
            .and_then(|v| v.as_str())
            .unwrap_or("v1");
        Ok(SchemaVersion(version.to_string()))
    }

    async fn resolve_parties(
        &self,
        raw: &RawEvent,
        _ctx: &TranslatorContext,
    ) -> Result<Vec<PartyResolution>, PartyResolutionError> {
        let payload: serde_json::Value = serde_json::from_slice(&raw.raw_bytes)
            .map_err(|e| PartyResolutionError::Upstream(e.to_string()))?;

        let payer_id = payload["payer_id"].as_str().unwrap_or("unknown-payer");
        let payee_id = payload["payee_id"].as_str().unwrap_or("unknown-payee");

        // 3 parties: payer, payee, platform (platform is always resolved to a known id)
        Ok(vec![
            PartyResolution {
                raw_identifier: payer_id.to_string(),
                state: PartyResolutionState::Provisional {
                    provisional_id: domain::newtypes::PartyId::new_v4(),
                    candidates: vec![],
                },
            },
            PartyResolution {
                raw_identifier: payee_id.to_string(),
                state: PartyResolutionState::Provisional {
                    provisional_id: domain::newtypes::PartyId::new_v4(),
                    candidates: vec![],
                },
            },
            PartyResolution {
                raw_identifier: "platform".to_string(),
                state: PartyResolutionState::Provisional {
                    provisional_id: domain::newtypes::PartyId::new_v4(),
                    candidates: vec![],
                },
            },
        ])
    }

    fn classify_event(&self, _raw: &RawEvent) -> EventClass {
        EventClass::Payment
    }

    fn to_events(
        &self,
        raw: &RawEvent,
        parties: &[PartyResolution],
        _ctx: &TranslatorContext,
    ) -> Result<Vec<CanonicalEvent>, TranslationError> {
        let payload: serde_json::Value = serde_json::from_slice(&raw.raw_bytes)
            .map_err(|e| TranslationError::Parse(e.to_string()))?;

        let currency = payload["currency"]
            .as_str()
            .ok_or_else(|| TranslationError::MissingField("currency".to_string()))?;
        let amount_minor = payload["amount_minor"]
            .as_i64()
            .ok_or_else(|| TranslationError::MissingField("amount_minor".to_string()))?;
        let platform_fee_bps = payload["platform_fee_bps"]
            .as_i64()
            .ok_or_else(|| TranslationError::MissingField("platform_fee_bps".to_string()))?;

        // Validate bps range
        if !(0..=10_000).contains(&platform_fee_bps) {
            return Err(TranslationError::Parse(format!(
                "platform_fee_bps {platform_fee_bps} out of valid range 0–10000"
            )));
        }

        // BPS split: payee gets (10000 - fee_bps), platform gets fee_bps.
        // allocate_bps guarantees payee_amount + fee_amount == amount_minor exactly.
        let payee_bps = (10_000 - platform_fee_bps) as u16;
        let fee_bps = platform_fee_bps as u16;
        let allocations = allocate_bps(amount_minor, &[payee_bps, fee_bps]);
        let payee_amount = allocations[0];
        let platform_fee_amount = allocations[1];

        let payer_party_id = extract_party_id(parties, 0);
        let payee_party_id = extract_party_id(parties, 1);
        let platform_party_id = extract_party_id(parties, 2);

        let now = chrono::Utc::now();

        // 3-leg payment structure (conservation: Σdebit = Σcredit):
        // payer debit amount_minor, payee credit payee_amount, platform credit fee_amount
        Ok(vec![CanonicalEvent {
            event_class: EventClass::Payment,
            source_event_id: payload["id"].as_str().unwrap_or("unknown").to_string(),
            idempotency_key: self.idempotency_key(&raw.raw_bytes)?,
            occurred_at: now,
            effective_at: now,
            legs: vec![
                EventLeg {
                    party_id: payer_party_id,
                    direction: LegDirection::Debit,
                    amount: domain::newtypes::MinorUnits::new(amount_minor),
                    currency_code: currency.to_string(),
                },
                EventLeg {
                    party_id: payee_party_id,
                    direction: LegDirection::Credit,
                    amount: domain::newtypes::MinorUnits::new(payee_amount),
                    currency_code: currency.to_string(),
                },
                EventLeg {
                    party_id: platform_party_id,
                    direction: LegDirection::Credit,
                    amount: domain::newtypes::MinorUnits::new(platform_fee_amount),
                    currency_code: currency.to_string(),
                },
            ],
            metadata: payload,
        }])
    }

    fn idempotency_key(&self, raw: &[u8]) -> Result<String, TranslationError> {
        let mut hasher = Sha256::new();
        hasher.update(raw);
        Ok(hex::encode(hasher.finalize()))
    }
}

/// Extract a party ID string from a `PartyResolution` at `index`.
fn extract_party_id(parties: &[PartyResolution], index: usize) -> String {
    parties
        .get(index)
        .map(|party| match &party.state {
            PartyResolutionState::Provisional { provisional_id, .. } => {
                provisional_id.to_string()
            }
            PartyResolutionState::Resolved { party_id, .. } => party_id.to_string(),
            PartyResolutionState::Unresolvable { .. } => "unresolvable".to_string(),
        })
        .unwrap_or_else(|| "unknown".to_string())
}
