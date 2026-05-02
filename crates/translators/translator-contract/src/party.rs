use domain::newtypes::PartyId;

/// The resolution state for a single raw identifier.
#[derive(Debug, Clone, PartialEq)]
pub enum PartyResolutionState {
    /// Resolved to a known canonical party with high confidence.
    Resolved {
        party_id: PartyId,
        confidence_bps: u16,
    },
    /// Provisional — no exact match, assigned a temporary ID for event flow.
    /// Events still emitted immediately; cash position stays complete.
    Provisional {
        provisional_id: PartyId,
        candidates: Vec<PartyCandidate>,
    },
    /// Cannot resolve — not enough information.
    Unresolvable { reason: String },
}

/// The outcome of attempting to resolve one raw identifier to a canonical party.
#[derive(Debug, Clone, PartialEq)]
pub struct PartyResolution {
    pub raw_identifier: String,
    pub state: PartyResolutionState,
}

/// A candidate match during provisional resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct PartyCandidate {
    pub party_id: PartyId,
    pub confidence_bps: u16,
    pub match_reason: String,
}

/// Errors that can occur during party resolution.
#[derive(Debug, thiserror::Error)]
pub enum PartyResolutionError {
    #[error("identity graph unavailable: {0}")]
    GraphUnavailable(String),
    #[error("upstream service error: {0}")]
    Upstream(String),
    #[error("ambiguous match: {count} candidates above threshold")]
    Ambiguous { count: usize },
}
