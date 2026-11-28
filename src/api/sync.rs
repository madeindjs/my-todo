use axum::{
    Json, Router,
    extract::{Query, State},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::extract::CurrentUser,
    error::AppResult,
    service::sync::{self, Op, PullPage},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/sync/push", post(push))
        .route("/api/sync/pull", get(pull))
}

#[derive(Deserialize)]
struct PushBody {
    ops: Vec<Op>,
}

async fn push(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(body): Json<PushBody>,
) -> AppResult<Json<Value>> {
    let results = sync::push(&state.pool, &current.actor, body.ops).await?;
    Ok(Json(json!({ "results": results })))
}

#[derive(Deserialize)]
struct PullQuery {
    #[serde(default)]
    since: i64,
    limit: Option<i64>,
}

async fn pull(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(q): Query<PullQuery>,
) -> AppResult<Json<PullPage>> {
    Ok(Json(
        sync::pull(&state.pool, &current.user.id, q.since, q.limit).await?,
    ))
}
