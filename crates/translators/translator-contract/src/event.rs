use domain::newtypes::MinorUnits;

/// A raw payload from an upstream source system, before any parsing.
#[derive(Debug, Clone)]
pub struct RawEvent {
    pub raw_bytes: Vec<u8>,
    pub source_system: String,
}

/// The schema version detected in a raw payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaVersion(pub String);

/// Top-level classification of what kind of financial event this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventClass {
    Payment,
    Refund,
    Transfer,
    FxConversion,
    Fee,
    Accrual,
    BalanceAdjustment,
    Unknown,
}

/// A canonical financial event emitted by a translator.
///
/// # observed_at invariant
/// `observed_at` is intentionally absent from this struct.
/// It is stamped by `TranslatorGateway::stamp_observed_at` — never by translators.
#[derive(Debug, Clone)]
pub struct CanonicalEvent {
    pub event_class: EventClass,
    pub source_event_id: String,
    pub idempotency_key: String,
    /// When the event occurred in the source system.
    pub occurred_at: chrono::DateTime<chrono::Utc>,
    /// When the event takes financial effect.
    pub effective_at: chrono::DateTime<chrono::Utc>,
    /// Double-entry legs (Σdebit = Σcredit per currency enforced downstream).
    pub legs: Vec<EventLeg>,
    pub metadata: serde_json::Value,
}

/// One side of a double-entry financial leg.
#[derive(Debug, Clone)]
pub struct EventLeg {
    /// Canonical party ID sourced from `PartyResolution`.
    pub party_id: String,
    pub direction: LegDirection,
    pub amount: MinorUnits,
    pub currency_code: String,
}

/// Whether this leg debits or credits the party's account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegDirection {
    Debit,
    Credit,
}
