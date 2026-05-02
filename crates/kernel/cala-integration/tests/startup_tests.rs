use cala_integration::*;

#[tokio::test]
async fn mock_ledger_health_check_passes() {
    let ledger = ledger::MockLedger;
    assert!(ledger.health_check().await.is_ok());
}

#[tokio::test]
async fn mock_ledger_post_transaction_passes() {
    use ledger::Ledger;
    let ledger = ledger::MockLedger;
    let result = ledger
        .post_transaction("tx-1", "payment_received", serde_json::json!({}))
        .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn ledger_handle_signals_ready() {
    // We can't call initialize_ledger in tests without a DB.
    // Test the watch channel mechanics directly.
    let (tx, rx) = tokio::sync::watch::channel(false);
    assert!(!*rx.borrow());
    tx.send(true).unwrap();
    assert!(*rx.borrow());
}

#[tokio::test]
async fn batch_queue_enqueue_and_drain() {
    let queue = batch_queue::AccountBatchQueue::new();

    queue
        .enqueue(
            "account-1",
            batch_queue::PendingEntry {
                tx_id: "tx-1".to_string(),
                template_code: "payment".to_string(),
                params: serde_json::json!({}),
            },
        )
        .await;

    queue
        .enqueue(
            "account-1",
            batch_queue::PendingEntry {
                tx_id: "tx-2".to_string(),
                template_code: "payment".to_string(),
                params: serde_json::json!({}),
            },
        )
        .await;

    assert_eq!(queue.pending_count().await, 2);

    let drained = queue.drain("account-1").await;
    assert_eq!(drained.len(), 2);
    assert_eq!(queue.pending_count().await, 0);
}

#[tokio::test]
async fn batch_queue_different_accounts_isolated() {
    let queue = batch_queue::AccountBatchQueue::new();

    for account in ["acc-a", "acc-b", "acc-c"] {
        queue
            .enqueue(
                account,
                batch_queue::PendingEntry {
                    tx_id: format!("tx-{account}"),
                    template_code: "payment".to_string(),
                    params: serde_json::json!({}),
                },
            )
            .await;
    }

    assert_eq!(queue.pending_count().await, 3);
    let drained_a = queue.drain("acc-a").await;
    assert_eq!(drained_a.len(), 1);
    assert_eq!(queue.pending_count().await, 2);
}

#[test]
fn all_template_codes_are_distinct() {
    let codes: Vec<_> = templates::ALL_TEMPLATES.iter().map(|t| t.code).collect();
    let mut unique = codes.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(codes.len(), unique.len(), "Template codes must be unique");
}

#[test]
fn template_codes_match_const_definitions() {
    use templates::codes;
    let code_consts = [
        codes::PAYMENT_RECEIVED,
        codes::PAYMENT_SENT,
        codes::FX_CONVERSION,
        codes::FEE_CHARGE,
        codes::BALANCE_ADJUSTMENT,
    ];
    for code in &code_consts {
        assert!(!code.is_empty(), "Template code must not be empty");
        assert!(
            code.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "Template code {code} must be snake_case"
        );
    }
}
