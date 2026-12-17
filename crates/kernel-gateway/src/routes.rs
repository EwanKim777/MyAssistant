use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::config::Settings;

/// Shared application state injected into Axum route handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    pub settings: Arc<Settings>,
    pub created_paths: Arc<Vec<PathBuf>>,
}

#[derive(Debug, Serialize)]
struct RootResponse {
    name: String,
    environment: String,
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
    app_name: String,
    environment: String,
    host: String,
    port: u16,
}

/// Builds the Phase 0 Axum router exposing `/` and `/health`.
pub fn create_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(root_handler))
        .route("/health", get(health_handler))
        .with_state(state)
}

async fn root_handler(State(state): State<AppState>) -> Json<RootResponse> {
    Json(RootResponse {
        name: state.settings.app_name.clone(),
        environment: state.settings.environment.clone(),
        status: "running",
    })
}

async fn health_handler(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        app_name: state.settings.app_name.clone(),
        environment: state.settings.environment.clone(),
        host: state.settings.host.clone(),
        port: state.settings.port,
    })
}
