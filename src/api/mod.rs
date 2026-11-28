use axum::{Router, routing::get};

use crate::AppState;

mod auth;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .merge(auth::router())
}
