pub mod auth;
pub mod cli;
pub mod clock;
pub mod config;
pub mod db;
pub mod error;
pub mod models;
pub mod service;
pub mod static_files;
pub mod todotxt;

use axum::{Router, routing::get};

/// Builds the full HTTP application.
pub fn app() -> Router {
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .merge(static_files::router::<static_files::WebDist>())
}
