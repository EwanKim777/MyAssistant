//! HTTP/WebSocket gateway library and bootstrap entry point for MyAssistant.

pub mod config;
pub mod routes;
pub mod runtime;

use std::sync::Arc;

use axum::Router;

use crate::config::Settings;
use crate::routes::{AppState, create_router};
use crate::runtime::ensure_runtime_directories;

/// Canonical crate identifier used to verify workspace wiring in Phase 0.
pub const CRATE_NAME: &str = "kernel-gateway";

/// Returns the core crate names wired into `kernel-gateway`.
pub fn workspace_crates() -> [&'static str; 5] {
    [
        kernel_domain::CRATE_NAME,
        kernel_runtime::CRATE_NAME,
        kernel_harness::CRATE_NAME,
        kernel_agents::CRATE_NAME,
        CRATE_NAME,
    ]
}

/// Ensures runtime directories exist and builds the Axum router + application state.
pub fn bootstrap(settings: Settings) -> std::io::Result<(Router, AppState)> {
    let created_paths = ensure_runtime_directories(&settings)?;
    let state = AppState {
        settings: Arc::new(settings),
        created_paths: Arc::new(created_paths),
    };
    let router = create_router(state.clone());
    Ok((router, state))
}
