use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Batches pending ledger entries for the same account within a time window.
/// This reduces Postgres advisory lock acquisitions (Cala locks per account).
#[derive(Clone, Default)]
pub struct AccountBatchQueue {
    queues: Arc<Mutex<HashMap<String, Vec<PendingEntry>>>>,
}

#[derive(Debug, Clone)]
pub struct PendingEntry {
    pub tx_id: String,
    pub template_code: String,
    pub params: serde_json::Value,
}

impl AccountBatchQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn enqueue(&self, account_id: &str, entry: PendingEntry) {
        let mut queues = self.queues.lock().await;
        queues
            .entry(account_id.to_string())
            .or_default()
            .push(entry);
    }

    pub async fn drain(&self, account_id: &str) -> Vec<PendingEntry> {
        let mut queues = self.queues.lock().await;
        queues.remove(account_id).unwrap_or_default()
    }

    pub async fn pending_count(&self) -> usize {
        let queues = self.queues.lock().await;
        queues.values().map(|v| v.len()).sum()
    }
}
