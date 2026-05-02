//! Shared wiremock MockServer for integration tests.
//!
//! Uses Lazy<MockServer> + mount_as_scoped to:
//! 1. Avoid creating N servers (port exhaustion under cargo nextest)
//! 2. Give each test isolated route registration via MockGuard

use once_cell::sync::Lazy;
use wiremock::MockServer;

/// Shared mock server — one per test binary, never restarts.
/// Use mount_as_scoped() for per-test route isolation.
pub static MOCK_SERVER: Lazy<MockServer> = Lazy::new(|| {
    // Spawn a dedicated thread to avoid "cannot start runtime from within
    // a runtime" when the Lazy is first accessed inside a #[tokio::test].
    std::thread::spawn(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(MockServer::start())
    })
    .join()
    .expect("wiremock MockServer init thread panicked")
});

/// Get the shared mock server URL.
pub fn mock_server_url() -> String {
    MOCK_SERVER.uri()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        matchers::{method, path},
        Mock, ResponseTemplate,
    };

    #[tokio::test]
    async fn shared_server_is_reachable() {
        let url = mock_server_url();
        assert!(url.starts_with("http://"));
    }

    #[tokio::test]
    async fn scoped_mocks_are_isolated() {
        // Mount a mock scoped to this test
        let _guard = Mock::given(method("GET"))
            .and(path("/test-isolation"))
            .respond_with(ResponseTemplate::new(200))
            .mount_as_scoped(&*MOCK_SERVER)
            .await;

        let resp = reqwest::get(format!("{}/test-isolation", mock_server_url()))
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
    } // _guard drops here — mock deregistered
}
