use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{delete, get},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::extract::SessionUser,
    error::{AppError, AppResult},
    models::ApiToken,
    service::tokens,
};

/// Token management for the logged-in user. Browser sessions only: a token
/// cannot mint or revoke tokens.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/me/tokens", get(list).post(create))
        .route("/api/me/tokens/{id}", delete(revoke))
}

async fn list(
    State(state): State<AppState>,
    SessionUser(current): SessionUser,
) -> AppResult<Json<Vec<ApiToken>>> {
    Ok(Json(tokens::list(&state.pool, &current.user.id).await?))
}

#[derive(Deserialize)]
struct CreateBody {
    name: String,
}

async fn create(
    State(state): State<AppState>,
    SessionUser(current): SessionUser,
    Json(body): Json<CreateBody>,
) -> AppResult<(StatusCode, Json<Value>)> {
    let (token, secret) = tokens::create(&state.pool, &current.user.id, &body.name).await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "token": token, "secret": secret })),
    ))
}

async fn revoke(
    State(state): State<AppState>,
    SessionUser(current): SessionUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    if tokens::revoke(&state.pool, Some(&current.user.id), &id).await? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(AppError::NotFound)
    }
}
