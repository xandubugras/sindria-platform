use crate::CanonicalEvent;

/// Stamps `observed_at` on canonical events — translators never set it.
///
/// This is the single point where ingestion time is recorded, ensuring
/// the invariant that translators cannot forge the observation timestamp.
pub struct TranslatorGateway;

impl TranslatorGateway {
    /// Stamp the current wall-clock time as `observed_at` and return it
    /// alongside the event. `observed_at` is returned separately — not stored
    /// on `CanonicalEvent` — to enforce the invariant that translators can't set it.
    pub fn stamp_observed_at(
        event: CanonicalEvent,
    ) -> (CanonicalEvent, chrono::DateTime<chrono::Utc>) {
        let observed_at = chrono::Utc::now();
        (event, observed_at)
    }
}
