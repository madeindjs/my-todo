use axum::{Router, routing::get};

use crate::AppState;

mod auth;
mod sync;
pub mod tasks;
mod tokens;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(|| async { "ok" }))
        .merge(auth::router())
        .merge(tasks::router())
        .merge(tokens::router())
        .merge(sync::router())
}
