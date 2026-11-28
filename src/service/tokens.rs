//! Personal API tokens. A token acts as its owner (REST `api` or MCP `mcp`).

use sqlx::SqlitePool;

use crate::{
    auth::secret,
    clock,
    error::{AppError, AppResult},
    models::{ApiToken, User},
    service::users,
};

pub const TOKEN_PREFIX: &str = "mtd_";

/// Creates a token and returns it with its secret, which is never stored.
pub async fn create(pool: &SqlitePool, user_id: &str, name: &str) -> AppResult<(ApiToken, String)> {
    let name = name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err(AppError::BadRequest(
            "token name must be 1-64 characters".into(),
        ));
    }
    let id = ulid::Ulid::generate().to_string();
    let plain = secret::generate(TOKEN_PREFIX);
    sqlx::query(
        "INSERT INTO api_tokens (id, user_id, name, token_hash, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(name)
    .bind(secret::hash(&plain))
    .bind(clock::now())
    .execute(pool)
    .await?;
    let token = sqlx::query_as(
        "SELECT id, user_id, name, last_used_at, created_at FROM api_tokens WHERE id = ?",
    )
    .bind(&id)
    .fetch_one(pool)
    .await?;
    Ok((token, plain))
}

pub async fn list(pool: &SqlitePool, user_id: &str) -> AppResult<Vec<ApiToken>> {
    Ok(sqlx::query_as(
        "SELECT id, user_id, name, last_used_at, created_at FROM api_tokens WHERE user_id = ? ORDER BY created_at",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

/// Revokes a token. With `Some(user_id)`, only that user's tokens can be revoked.
pub async fn revoke(pool: &SqlitePool, user_id: Option<&str>, token_id: &str) -> AppResult<bool> {
    let result = sqlx::query("DELETE FROM api_tokens WHERE id = ? AND (? IS NULL OR user_id = ?)")
        .bind(token_id)
        .bind(user_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Resolves a bearer token to its (enabled) owner.
pub async fn authenticate(pool: &SqlitePool, plain: &str) -> AppResult<Option<User>> {
    if !plain.starts_with(TOKEN_PREFIX) {
        return Ok(None);
    }
    let row: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT id, user_id, last_used_at FROM api_tokens WHERE token_hash = ?")
            .bind(secret::hash(plain))
            .fetch_optional(pool)
            .await?;
    let Some((token_id, user_id, last_used_at)) = row else {
        return Ok(None);
    };
    let user = users::get(pool, &user_id).await?;
    if user.disabled_at.is_some() {
        return Ok(None);
    }
    // Throttle writes: refresh last_used_at at most once a minute.
    let stale = last_used_at
        .as_deref()
        .and_then(clock::parse)
        .is_none_or(|t| time::OffsetDateTime::now_utc() - t > time::Duration::minutes(1));
    if stale {
        sqlx::query("UPDATE api_tokens SET last_used_at = ? WHERE id = ?")
            .bind(clock::now())
            .bind(&token_id)
            .execute(pool)
            .await?;
    }
    Ok(Some(user))
}
