//! Ingester registry — central registry for all `RawIngester` implementations.
//!
//! # Design
//! - Keyed by `source_id()` — must be unique per ingester.
//! - Thread-safe via `Arc<dyn RawIngester + Send + Sync>`.
//! - `register` fails with `RegistryError::Duplicate` if a source_id is already registered.
//!
//! # Usage
//! ```rust
//! use ingester_registry::IngestersRegistry;
//! use fx_rate_translator::FxRateIngester;
//!
//! let mut registry = IngestersRegistry::new();
//! registry.register("hyperswitch-fx", FxRateIngester::new("hyperswitch-fx")).unwrap();
//! let ingester = registry.get("hyperswitch-fx").unwrap();
//! ```

use std::collections::HashMap;
use std::sync::Arc;
use translator_contract::RawIngester;

/// Central registry for all `RawIngester` implementations.
///
/// Ingesters are stored as `Arc<dyn RawIngester + Send + Sync>` so callers
/// can clone the Arc without taking a lock.
pub struct IngestersRegistry {
    ingesters: HashMap<String, Arc<dyn RawIngester + Send + Sync>>,
}

impl IngestersRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self {
            ingesters: HashMap::new(),
        }
    }

    /// Register an ingester under its `source_id`.
    ///
    /// Returns `RegistryError::Duplicate` if the source_id is already registered.
    /// The source_id is derived from `ingester.source_id()` — callers should
    /// ensure the ingester's source_id matches the key they intend to register under.
    pub fn register(
        &mut self,
        source_id: impl Into<String>,
        ingester: impl RawIngester + 'static,
    ) -> Result<(), RegistryError> {
        let key = source_id.into();
        if self.ingesters.contains_key(&key) {
            return Err(RegistryError::Duplicate(key));
        }
        self.ingesters.insert(key, Arc::new(ingester));
        Ok(())
    }

    /// Look up an ingester by source_id.
    ///
    /// Returns `None` if no ingester is registered for the given source_id.
    pub fn get(&self, source_id: &str) -> Option<Arc<dyn RawIngester + Send + Sync>> {
        self.ingesters.get(source_id).cloned()
    }

    /// Return all registered source IDs, sorted for deterministic output.
    pub fn source_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.ingesters.keys().map(|k| k.as_str()).collect();
        ids.sort_unstable();
        ids
    }

    /// Return the number of registered ingesters.
    pub fn len(&self) -> usize {
        self.ingesters.len()
    }

    /// Return `true` if no ingesters are registered.
    pub fn is_empty(&self) -> bool {
        self.ingesters.is_empty()
    }
}

impl Default for IngestersRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Errors that can occur when interacting with `IngestersRegistry`.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("duplicate ingester: '{0}' is already registered")]
    Duplicate(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use translator_contract::*;

    struct NoopIngester {
        id: String,
    }

    impl NoopIngester {
        fn new(id: impl Into<String>) -> Self {
            Self { id: id.into() }
        }
    }

    #[async_trait]
    impl RawIngester for NoopIngester {
        fn source_id(&self) -> &str {
            &self.id
        }

        fn detect_schema_version(&self, _raw: &[u8]) -> Result<SchemaVersion, TranslationError> {
            Ok(SchemaVersion("v1".to_string()))
        }

        async fn resolve_parties(
            &self,
            _raw: &RawEvent,
            _ctx: &TranslatorContext,
        ) -> Result<Vec<PartyResolution>, PartyResolutionError> {
            Ok(vec![])
        }

        fn classify_event(&self, _raw: &RawEvent) -> EventClass {
            EventClass::Unknown
        }

        fn to_events(
            &self,
            _raw: &RawEvent,
            _parties: &[PartyResolution],
            _ctx: &TranslatorContext,
        ) -> Result<Vec<CanonicalEvent>, TranslationError> {
            Ok(vec![])
        }

        fn idempotency_key(&self, raw: &[u8]) -> Result<String, TranslationError> {
            Ok(format!("noop-{}", raw.len()))
        }
    }

    #[test]
    fn new_registry_is_empty() {
        let registry = IngestersRegistry::new();
        assert!(registry.is_empty());
        assert_eq!(registry.len(), 0);
        assert!(registry.source_ids().is_empty());
    }

    #[test]
    fn register_and_get_roundtrip() {
        let mut registry = IngestersRegistry::new();
        registry
            .register("noop-source", NoopIngester::new("noop-source"))
            .unwrap();

        let ingester = registry.get("noop-source");
        assert!(ingester.is_some(), "registered ingester must be retrievable");
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn get_unknown_source_returns_none() {
        let registry = IngestersRegistry::new();
        assert!(registry.get("nonexistent").is_none());
    }

    #[test]
    fn duplicate_registration_returns_error() {
        let mut registry = IngestersRegistry::new();
        registry
            .register("source-a", NoopIngester::new("source-a"))
            .unwrap();

        let result = registry.register("source-a", NoopIngester::new("source-a"));
        assert!(
            result.is_err(),
            "duplicate registration must return RegistryError::Duplicate"
        );

        let err = result.unwrap_err();
        assert!(
            matches!(err, RegistryError::Duplicate(ref id) if id == "source-a"),
            "error must be Duplicate(source-a), got: {err}"
        );
    }

    #[test]
    fn source_ids_are_sorted() {
        let mut registry = IngestersRegistry::new();
        registry
            .register("source-z", NoopIngester::new("source-z"))
            .unwrap();
        registry
            .register("source-a", NoopIngester::new("source-a"))
            .unwrap();
        registry
            .register("source-m", NoopIngester::new("source-m"))
            .unwrap();

        let ids = registry.source_ids();
        assert_eq!(ids, vec!["source-a", "source-m", "source-z"]);
    }

    #[test]
    fn multiple_ingesters_are_independent() {
        let mut registry = IngestersRegistry::new();
        registry
            .register("source-1", NoopIngester::new("source-1"))
            .unwrap();
        registry
            .register("source-2", NoopIngester::new("source-2"))
            .unwrap();

        assert_eq!(registry.len(), 2);
        assert!(registry.get("source-1").is_some());
        assert!(registry.get("source-2").is_some());
        assert!(registry.get("source-3").is_none());
    }

    #[test]
    fn arc_clone_works() {
        let mut registry = IngestersRegistry::new();
        registry
            .register("cloneable", NoopIngester::new("cloneable"))
            .unwrap();

        let arc_a = registry.get("cloneable").unwrap();
        let arc_b = arc_a.clone();
        assert_eq!(Arc::strong_count(&arc_a), 3); // registry + arc_a + arc_b
        drop(arc_b);
        assert_eq!(Arc::strong_count(&arc_a), 2); // registry + arc_a
    }
}
