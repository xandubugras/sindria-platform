//! Translator contract — the interface every data-source connector must implement.
//!
//! # Design constraints
//! - Must be dyn-safe: Box<dyn RawIngester + Send + Sync> must compile
//! - async_trait is required (RPITIT futures are not dyn-safe)
//! - observed_at is NEVER set by the translator — stamped by TranslatorGateway
//! - resolve_parties returns Result (hits DB/HTTP, can fail)

pub mod context;
pub mod error;
pub mod event;
pub mod gateway;
pub mod party;
pub mod telemetry;

pub use context::TranslatorContext;
pub use error::TranslationError;
pub use event::{CanonicalEvent, EventClass, EventLeg, LegDirection, RawEvent, SchemaVersion};
pub use gateway::TranslatorGateway;
pub use party::{PartyCandidate, PartyResolution, PartyResolutionError, PartyResolutionState};
pub use telemetry::{PartyResolutionStats, TranslatorTelemetry};

use async_trait::async_trait;

/// The core trait every translator must implement.
///
/// # Dyn-safety
/// This trait uses `async_trait` which boxes futures, making it dyn-safe.
/// `Box<dyn RawIngester + Send + Sync>` compiles correctly.
///
/// # observed_at
/// Translators NEVER set `observed_at`. The `TranslatorGateway` stamps it
/// at ingestion time. Any translator that tries to set `observed_at` is a bug.
#[async_trait]
pub trait RawIngester: Send + Sync {
    /// Unique identifier for this translator (e.g. "hyperswitch", "belvo:itau")
    fn source_id(&self) -> &str;

    /// Detect the schema version of a raw payload BEFORE parsing.
    /// Returns Err if the version cannot be determined.
    /// Never silently defaults to the nearest version.
    fn detect_schema_version(&self, raw: &[u8]) -> Result<SchemaVersion, TranslationError>;

    /// Resolve external identifiers to canonical Party IDs.
    /// Returns Result — party resolution hits DB or HTTP and can fail.
    /// Returns provisional parties when no exact match found (never blocks).
    async fn resolve_parties(
        &self,
        raw: &RawEvent,
        ctx: &TranslatorContext,
    ) -> Result<Vec<PartyResolution>, PartyResolutionError>;

    /// Classify the event type from the raw payload.
    fn classify_event(&self, raw: &RawEvent) -> EventClass;

    /// Emit canonical events. observed_at is NOT set here.
    /// Conservation law (Σdebit = Σcredit per currency) is enforced downstream.
    fn to_events(
        &self,
        raw: &RawEvent,
        parties: &[PartyResolution],
        ctx: &TranslatorContext,
    ) -> Result<Vec<CanonicalEvent>, TranslationError>;

    /// Deterministic idempotency key. Same input ALWAYS produces same key.
    fn idempotency_key(&self, raw: &[u8]) -> Result<String, TranslationError>;
}
