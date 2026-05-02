use payment_translator::PaymentIngester;
use translator_contract::*;

fn make_payment_fixture() -> Vec<u8> {
    serde_json::json!({
        "_meta": {"captured_at": "2026-05-02T00:00:00Z", "api_version": "v1"},
        "id": "pay-001",
        "currency": "BRL",
        "amount_minor": 10000,        // R$100.00
        "payer_id": "user-abc",
        "payee_id": "merchant-xyz",
        "platform_fee_bps": 150       // 1.5% fee
    })
    .to_string()
    .into_bytes()
}

#[test]
fn detects_schema_version() {
    let ingester = PaymentIngester::new("test");
    let raw = make_payment_fixture();
    let version = ingester.detect_schema_version(&raw).unwrap();
    assert_eq!(version.0, "v1");
}

#[test]
fn classifies_as_payment() {
    let ingester = PaymentIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_payment_fixture(),
        source_system: "test".to_string(),
    };
    assert_eq!(ingester.classify_event(&raw), EventClass::Payment);
}

#[test]
fn idempotency_key_is_deterministic() {
    let ingester = PaymentIngester::new("test");
    let raw = make_payment_fixture();
    assert_eq!(
        ingester.idempotency_key(&raw).unwrap(),
        ingester.idempotency_key(&raw).unwrap()
    );
}

#[tokio::test]
async fn resolve_parties_returns_three_parties() {
    let ingester = PaymentIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_payment_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    assert_eq!(parties.len(), 3, "payment must resolve 3 parties");
    assert_eq!(parties[0].raw_identifier, "user-abc");
    assert_eq!(parties[1].raw_identifier, "merchant-xyz");
    assert_eq!(parties[2].raw_identifier, "platform");
}

#[tokio::test]
async fn produces_three_balanced_legs() {
    let ingester = PaymentIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_payment_fixture(),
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

    assert_eq!(event.legs.len(), 3, "payment event must produce exactly 3 legs");

    // Verify conservation: net per currency = 0
    let net_brl: i64 = event
        .legs
        .iter()
        .filter(|leg| leg.currency_code == "BRL")
        .map(|leg| match leg.direction {
            LegDirection::Credit => leg.amount.raw(),
            LegDirection::Debit => -leg.amount.raw(),
        })
        .sum();
    assert_eq!(net_brl, 0, "BPS allocation invariant violated: net_brl={net_brl}");
}

#[tokio::test]
async fn bps_allocation_sums_correctly() {
    // R$100.00 with 1.5% fee = R$1.50 platform + R$98.50 payee = R$100.00 payer debit
    let ingester = PaymentIngester::new("test");
    let raw = RawEvent {
        raw_bytes: make_payment_fixture(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();
    let event = &events[0];

    let payer_debit = event
        .legs
        .iter()
        .find(|l| l.direction == LegDirection::Debit)
        .expect("must have payer debit leg");

    let total_credits: i64 = event
        .legs
        .iter()
        .filter(|l| l.direction == LegDirection::Credit)
        .map(|l| l.amount.raw())
        .sum();

    assert_eq!(
        payer_debit.amount.raw(),
        total_credits,
        "sum of credits must equal payer debit: {} vs {}",
        payer_debit.amount.raw(),
        total_credits
    );

    // With 150 bps fee on 10000 minor units:
    // platform fee = 10000 * 150 / 10000 = 150 (R$1.50)
    // payee gets = 10000 - 150 = 9850 (R$98.50)
    let platform_credit = event
        .legs
        .iter()
        .find(|l| l.direction == LegDirection::Credit && l.amount.raw() < payer_debit.amount.raw() / 2)
        .map(|l| l.amount.raw());
    // Platform gets the smaller credit (the fee)
    assert!(
        platform_credit.is_some(),
        "must have a platform fee credit leg"
    );
    let fee = platform_credit.unwrap();
    assert_eq!(fee, 150, "platform fee must be 150 minor units (1.5% of 10000)");
}

#[tokio::test]
async fn zero_fee_is_valid() {
    let ingester = PaymentIngester::new("test");
    let raw = RawEvent {
        raw_bytes: serde_json::json!({
            "_meta": {"api_version": "v1"},
            "id": "pay-zero-fee",
            "currency": "USD",
            "amount_minor": 5000,
            "payer_id": "user-a",
            "payee_id": "merchant-b",
            "platform_fee_bps": 0
        })
        .to_string()
        .into_bytes(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();
    let event = &events[0];

    // Net USD must be 0
    let net_usd: i64 = event
        .legs
        .iter()
        .map(|leg| match leg.direction {
            LegDirection::Credit => leg.amount.raw(),
            LegDirection::Debit => -leg.amount.raw(),
        })
        .sum();
    assert_eq!(net_usd, 0, "zero-fee payment must still be balanced");
}

#[tokio::test]
async fn full_fee_bps_is_valid() {
    // 100% fee: platform takes everything
    let ingester = PaymentIngester::new("test");
    let raw = RawEvent {
        raw_bytes: serde_json::json!({
            "_meta": {"api_version": "v1"},
            "id": "pay-full-fee",
            "currency": "BRL",
            "amount_minor": 1000,
            "payer_id": "user-a",
            "payee_id": "merchant-b",
            "platform_fee_bps": 10000  // 100% — edge case
        })
        .to_string()
        .into_bytes(),
        source_system: "test".to_string(),
    };
    let ctx = TranslatorContext {
        tenant_id: "t1".to_string(),
        source_system: "test".to_string(),
    };
    let parties = ingester.resolve_parties(&raw, &ctx).await.unwrap();
    let events = ingester.to_events(&raw, &parties, &ctx).unwrap();
    let event = &events[0];

    let net: i64 = event
        .legs
        .iter()
        .map(|leg| match leg.direction {
            LegDirection::Credit => leg.amount.raw(),
            LegDirection::Debit => -leg.amount.raw(),
        })
        .sum();
    assert_eq!(net, 0, "100%% fee payment must still be balanced");
}

#[test]
fn dyn_compatible() {
    let _: Box<dyn RawIngester + Send + Sync> = Box::new(PaymentIngester::new("test"));
}
