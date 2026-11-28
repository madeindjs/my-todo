pub mod api;
pub mod auth;
pub mod cli;
pub mod clock;
pub mod config;
pub mod db;
pub mod error;
pub mod mcp;
pub mod models;
pub mod service;
pub mod static_files;
pub mod todotxt;

use std::sync::Arc;

use axum::Router;
use sqlx::SqlitePool;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<config::Config>,
    pub login_limiter: Arc<auth::limiter::LoginLimiter>,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: config::Config) -> Self {
        AppState {
            pool,
            config: Arc::new(config),
            login_limiter: Arc::default(),
        }
    }
}

/// Builds the full HTTP application.
pub fn app(state: AppState) -> Router {
    api::router()
        .with_state(state.clone())
        .merge(mcp::router(state))
        .merge(static_files::router::<static_files::WebDist>())
        .layer(tower_http::compression::CompressionLayer::new())
        .layer(tower_http::trace::TraceLayer::new_for_http())
}
