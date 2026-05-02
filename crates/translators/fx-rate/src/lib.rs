//! FX Rate translator — converts raw currency exchange events into canonical double-entry legs.
//!
//! # Leg structure (4 legs per FX event)
//! For an exchange of `base_amount` FROM → TO at `rate_bps`:
//!
//! 1. from_party  debit  base_amount  FROM_CURRENCY   (from-party gives up FROM)
//! 2. to_party    credit base_amount  FROM_CURRENCY   (to-party receives FROM)
//! 3. from_party  credit quote_amount TO_CURRENCY     (from-party receives TO)
//! 4. market      debit  quote_amount TO_CURRENCY     (market gives up TO)
//!
//! Conservation law: Σdebit = Σcredit per currency per event.

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use translator_contract::*;

pub struct FxRateIngester {
    pub source_name: String,
}

impl FxRateIngester {
    pub fn new(source_name: impl Into<String>) -> Self {
        Self {
            source_name: source_name.into(),
        }
    }
}

#[async_trait]
impl RawIngester for FxRateIngester {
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

        let from_currency = payload["from_currency"].as_str().unwrap_or("UNKNOWN");
        let to_currency = payload["to_currency"].as_str().unwrap_or("UNKNOWN");

        // FX events have two parties: the two currency sides.
        Ok(vec![
            PartyResolution {
                raw_identifier: format!("currency:{from_currency}"),
                state: PartyResolutionState::Provisional {
                    provisional_id: domain::newtypes::PartyId::new_v4(),
                    candidates: vec![],
                },
            },
            PartyResolution {
                raw_identifier: format!("currency:{to_currency}"),
                state: PartyResolutionState::Provisional {
                    provisional_id: domain::newtypes::PartyId::new_v4(),
                    candidates: vec![],
                },
            },
        ])
    }

    fn classify_event(&self, _raw: &RawEvent) -> EventClass {
        EventClass::FxConversion
    }

    fn to_events(
        &self,
        raw: &RawEvent,
        parties: &[PartyResolution],
        _ctx: &TranslatorContext,
    ) -> Result<Vec<CanonicalEvent>, TranslationError> {
        let payload: serde_json::Value = serde_json::from_slice(&raw.raw_bytes)
            .map_err(|e| TranslationError::Parse(e.to_string()))?;

        let from_currency = payload["from_currency"]
            .as_str()
            .ok_or_else(|| TranslationError::MissingField("from_currency".to_string()))?;
        let to_currency = payload["to_currency"]
            .as_str()
            .ok_or_else(|| TranslationError::MissingField("to_currency".to_string()))?;
        let rate_bps = payload["rate_bps"]
            .as_i64()
            .ok_or_else(|| TranslationError::MissingField("rate_bps".to_string()))?;
        let base_amount_minor = payload["base_amount_minor"]
            .as_i64()
            .ok_or_else(|| TranslationError::MissingField("base_amount_minor".to_string()))?;

        let quote_amount_minor = base_amount_minor
            .checked_mul(rate_bps)
            .ok_or_else(|| {
                TranslationError::Parse("overflow in FX rate calculation".to_string())
            })?
            / 10_000;

        let from_party_id = extract_party_id(parties, 0);
        let to_party_id = extract_party_id(parties, 1);

        let now = chrono::Utc::now();

        // 4-leg FX structure (conservation per currency):
        // FROM currency: from_party debit + to_party credit (both base_amount_minor)
        // TO currency:   from_party credit + market debit (both quote_amount_minor)
        Ok(vec![CanonicalEvent {
            event_class: EventClass::FxConversion,
            source_event_id: payload["id"].as_str().unwrap_or("unknown").to_string(),
            idempotency_key: self.idempotency_key(&raw.raw_bytes)?,
            occurred_at: now,
            effective_at: now,
            legs: vec![
                EventLeg {
                    party_id: from_party_id.clone(),
                    direction: LegDirection::Debit,
                    amount: domain::newtypes::MinorUnits::new(base_amount_minor),
                    currency_code: from_currency.to_string(),
                },
                EventLeg {
                    party_id: to_party_id.clone(),
                    direction: LegDirection::Credit,
                    amount: domain::newtypes::MinorUnits::new(base_amount_minor),
                    currency_code: from_currency.to_string(),
                },
                EventLeg {
                    party_id: from_party_id,
                    direction: LegDirection::Credit,
                    amount: domain::newtypes::MinorUnits::new(quote_amount_minor),
                    currency_code: to_currency.to_string(),
                },
                EventLeg {
                    party_id: "market".to_string(),
                    direction: LegDirection::Debit,
                    amount: domain::newtypes::MinorUnits::new(quote_amount_minor),
                    currency_code: to_currency.to_string(),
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
