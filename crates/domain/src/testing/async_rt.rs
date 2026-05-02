//! Async runtime for proptest (proptest is sync, Tokio is async).
//! Use thread_local to avoid creating a new Runtime per proptest iteration.

use std::future::Future;

thread_local! {
    static RT: tokio::runtime::Runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("Failed to create proptest async runtime");
}

/// Run an async block inside proptest.
/// Uses thread-local runtime to avoid Runtime creation overhead per iteration.
pub fn block_on<F: Future>(f: F) -> F::Output {
    RT.with(|rt| rt.block_on(f))
}
