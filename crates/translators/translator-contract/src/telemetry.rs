/// Per-batch telemetry emitted after every translation run.
///
/// `failed_amount_minor_units` is the most important metric —
/// alert if it exceeds 1% of daily volume.
#[derive(Debug, Clone)]
pub struct TranslatorTelemetry {
    pub source_id: String,
    pub batch_id: uuid::Uuid,
    pub input_count: usize,
    pub output_event_count: usize,
    /// How many minor units of value failed to parse?
    /// Alert if this exceeds 1% of daily volume.
    pub failed_amount_minor_units: i64,
    pub party_stats: PartyResolutionStats,
    pub duration_ms: u64,
}

/// Breakdown of party resolution outcomes for a translation batch.
#[derive(Debug, Clone, Default)]
pub struct PartyResolutionStats {
    pub resolved: usize,
    pub provisional: usize,
    pub unresolvable: usize,
}
