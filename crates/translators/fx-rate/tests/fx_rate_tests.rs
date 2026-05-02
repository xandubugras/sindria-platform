use fx_rate_translator::FxRateIngester;
use translator_contract::*;

fn make_fixture() -> Vec<u8> {
    serde_json::json!({
        "_meta": {"captured_at": "2026-05-02T00:00:00Z", "api_version": "v1"},
        "id": "fx-001",
        "from_currency": "USD",
        "to_currency": "BRL",
        "rate_bps": 50000,       // 5.0 BRL per USD (50000 bps = 5.0000x)
        "base_amount_minor": 10000  // $100.00
    })
    .to_string()
    .into_bytes()
}

#[test]
fn detects_schema_version() {
    let ingester = FxRateIngester::new("test");
    let raw = make_fixture();
    let version = ingester.detect_schema_version(&raw).unwrap();
    assert_eq!(version.0, "v1");
}

#[test]
fn detects_missing_meta_defaults_to_v1() {
    let ingester = FxRateIngester::new("test");
    let raw = serde_json::json!({
        "id": "fx-no-meta",
        "from_currency": "USD",
        "to_currency": "EUR",
        "rate_bps": 9500,
        "base_amount_minor": 1000
    })
    .to_string()
    .into_bytes();
    let version = ingester.detect_schema_version(&raw).unwrap();
    assert_eq!(version.0, "v1", "missing _meta should default to v1");
}

#[test]
fn classifies_as_fx_conversion() {
    let ingester = FxRateIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_fixture(),
        source_system: "test".to_string(),
    };
    assert_eq!(ingester.classify_event(&raw), EventClass::FxConversion);
}

#[test]
fn idempotency_key_is_deterministic() {
    let ingester = FxRateIngester::new("test");
    let raw = make_fixture();
    let key_a = ingester.idempotency_key(&raw).unwrap();
    let key_b = ingester.idempotency_key(&raw).unwrap();
    assert_eq!(key_a, key_b, "idempotency key must be deterministic");
}

#[test]
fn idempotency_key_differs_for_different_payloads() {
    let ingester = FxRateIngester::new("test");
    let raw_a = make_fixture();
    let raw_b = serde_json::json!({
        "_meta": {"api_version": "v1"},
        "id": "fx-002",
        "from_currency": "EUR",
        "to_currency": "BRL",
        "rate_bps": 55000,
        "base_amount_minor": 10000
    })
    .to_string()
    .into_bytes();
    assert_ne!(
        ingester.idempotency_key(&raw_a).unwrap(),
        ingester.idempotency_key(&raw_b).unwrap(),
        "different payloads must produce different keys"
    );
}

#[tokio::test]
async fn resolve_parties_returns_two_provisional_parties() {
    let ingester = FxRateIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    assert_eq!(parties.len(), 2);
    assert_eq!(parties[0].raw_identifier, "currency:USD");
    assert_eq!(parties[1].raw_identifier, "currency:BRL");
    // Both should be provisional
    assert!(
        matches!(parties[0].state, PartyResolutionState::Provisional { .. }),
        "from-currency party must be provisional"
    );
    assert!(
        matches!(parties[1].state, PartyResolutionState::Provisional { .. }),
        "to-currency party must be provisional"
    );
}

#[tokio::test]
async fn produces_four_legs() {
    let ingester = FxRateIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].legs.len(), 4, "FX event must produce exactly 4 legs");
}

#[tokio::test]
async fn produces_balanced_event() {
    let ingester = FxRateIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();

    assert_eq!(events.len(), 1);
    let event = &events[0];

    // Conservation law: net per currency = 0
    for currency in ["USD", "BRL"] {
        let net: i64 = event
            .legs
            .iter()
            .filter(|leg| leg.currency_code == currency)
            .map(|leg| match leg.direction {
                LegDirection::Credit => leg.amount.raw(),
                LegDirection::Debit => -leg.amount.raw(),
            })
            .sum();
        assert_eq!(
            net, 0,
            "Conservation law violated for {currency}: net={net}"
        );
    }
}

#[tokio::test]
async fn rate_calculation_is_correct() {
    let ingester = FxRateIngester::new("test");
    // $100.00 USD at 5.0x rate → R$500.00 BRL
    // rate_bps=50000 means 50000/10000 = 5.0x
    // base_amount_minor=10000 ($100.00) × 50000 / 10000 = 50000 (R$500.00)
    let raw = RawEvent {
        raw_bytes: make_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();

    let brl_credit_leg = events[0]
        .legs
        .iter()
        .find(|leg| leg.currency_code == "BRL" && leg.direction == LegDirection::Credit)
        .expect("must have a BRL credit leg");

    assert_eq!(
        brl_credit_leg.amount.raw(),
        50000,
        "BRL credit must be 50000 minor units (R$500.00)"
    );
}

#[tokio::test]
async fn source_event_id_is_captured() {
    let ingester = FxRateIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();
    assert_eq!(events[0].source_event_id, "fx-001");
}

#[test]
fn dyn_compatible() {
    let _: Box<dyn RawIngester + Send + Sync> = Box::new(FxRateIngester::new("test"));
}
