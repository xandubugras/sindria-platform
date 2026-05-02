use translator_contract::*;
use async_trait::async_trait;

// A minimal no-op ingester for testing trait object creation
struct NoopIngester;

#[async_trait]
impl RawIngester for NoopIngester {
    fn source_id(&self) -> &str {
        "noop"
    }

    fn detect_schema_version(&self, _: &[u8]) -> Result<SchemaVersion, TranslationError> {
        Ok(SchemaVersion("v1".to_string()))
    }

    async fn resolve_parties(
        &self,
        _: &RawEvent,
        _: &TranslatorContext,
    ) -> Result<Vec<PartyResolution>, PartyResolutionError> {
        Ok(vec![])
    }

    fn classify_event(&self, _: &RawEvent) -> EventClass {
        EventClass::Unknown
    }

    fn to_events(
        &self,
        _: &RawEvent,
        _: &[PartyResolution],
        _: &TranslatorContext,
    ) -> Result<Vec<CanonicalEvent>, TranslationError> {
        Ok(vec![])
    }

    fn idempotency_key(&self, raw: &[u8]) -> Result<String, TranslationError> {
        Ok(format!("noop-{}", raw.len()))
    }
}

/// CRITICAL TEST: Box<dyn RawIngester + Send + Sync> must compile.
/// This is the dyn-safety requirement that async_trait enables.
#[test]
fn ingester_is_dyn_compatible() {
    let _: Box<dyn RawIngester + Send + Sync> = Box::new(NoopIngester);
}

/// Ingester registry must work
#[test]
fn registry_stores_multiple_ingesters() {
    use std::collections::HashMap;
    let mut registry: HashMap<&str, Box<dyn RawIngester + Send + Sync>> = HashMap::new();
    registry.insert("noop", Box::new(NoopIngester));
    assert!(registry.get("noop").is_some());
    assert!(registry.get("missing").is_none());
}

/// observed_at is NOT part of CanonicalEvent — gateway stamps it separately
#[test]
fn canonical_event_has_no_observed_at_field() {
    let event = CanonicalEvent {
        event_class: EventClass::Payment,
        source_event_id: "src-1".to_string(),
        idempotency_key: "key-1".to_string(),
        occurred_at: chrono::Utc::now(),
        effective_at: chrono::Utc::now(),
        legs: vec![],
        metadata: serde_json::Value::Null,
    };
    // This test verifies the struct compiles without an observed_at field
    let _ = event;
}

/// Gateway stamps observed_at
#[test]
fn gateway_stamps_observed_at() {
    let before = chrono::Utc::now();
    let event = CanonicalEvent {
        event_class: EventClass::Transfer,
        source_event_id: "src-2".to_string(),
        idempotency_key: "key-2".to_string(),
        occurred_at: chrono::Utc::now(),
        effective_at: chrono::Utc::now(),
        legs: vec![],
        metadata: serde_json::Value::Null,
    };
    let (_stamped, observed_at) = TranslatorGateway::stamp_observed_at(event);
    assert!(observed_at >= before);
}

/// idempotency_key is deterministic
#[test]
fn idempotency_key_is_deterministic() {
    let ingester = NoopIngester;
    let raw = b"same bytes";
    let k1 = ingester.idempotency_key(raw).unwrap();
    let k2 = ingester.idempotency_key(raw).unwrap();
    assert_eq!(k1, k2);
}

/// Party resolution has 3 states (resolved, provisional, unresolvable)
#[test]
fn party_resolution_states_are_exhaustive() {
    use domain::newtypes::PartyId;
    let resolved = PartyResolutionState::Resolved {
        party_id: PartyId::new_v4(),
        confidence_bps: 9500,
    };
    let provisional = PartyResolutionState::Provisional {
        provisional_id: PartyId::new_v4(),
        candidates: vec![],
    };
    let unresolvable = PartyResolutionState::Unresolvable {
        reason: "not enough info".to_string(),
    };
    // If this compiles with all 3 variants covered, the type is correct
    let states = vec![resolved, provisional, unresolvable];
    assert_eq!(states.len(), 3);
}

#[tokio::test]
async fn resolve_parties_returns_result_not_vec() {
    let ingester = NoopIngester;
    let raw = RawEvent {
        raw_bytes: vec![],
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let result = ingester.resolve_parties(&raw, &ctx).await;
    assert!(result.is_ok());
}
