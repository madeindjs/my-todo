pub mod db;
pub mod static_files;
pub mod todotxt;

use axum::{Router, routing::get};

/// Builds the full HTTP application.
pub fn app() -> Router {
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .merge(static_files::router::<static_files::WebDist>())
}
