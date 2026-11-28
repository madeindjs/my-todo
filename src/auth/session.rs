//! Browser sessions: a random cookie whose SHA-256 is stored in `sessions`.

use sqlx::SqlitePool;

use crate::{auth::secret, clock, error::AppResult, models::User};

pub const COOKIE_NAME: &str = "my_todo_session";
/// Long-lived: the PWA may stay offline for weeks.
pub const TTL_DAYS: i64 = 180;

pub async fn create(pool: &SqlitePool, user_id: &str) -> AppResult<String> {
    let plain = secret::generate("");
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(secret::hash(&plain))
    .bind(user_id)
    .bind(clock::now_plus(time::Duration::days(TTL_DAYS)))
    .bind(clock::now())
    .execute(pool)
    .await?;
    Ok(plain)
}

/// Resolves a session cookie to its enabled, unexpired user.
pub async fn resolve(pool: &SqlitePool, plain: &str) -> AppResult<Option<User>> {
    Ok(sqlx::query_as(
        "SELECT u.id, u.username, u.display_name, u.disabled_at, u.created_at
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > ? AND u.disabled_at IS NULL",
    )
    .bind(secret::hash(plain))
    .bind(clock::now())
    .fetch_optional(pool)
    .await?)
}

pub async fn delete(pool: &SqlitePool, plain: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(secret::hash(plain))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn purge_expired(pool: &SqlitePool) -> AppResult<u64> {
    Ok(sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(clock::now())
        .execute(pool)
        .await?
        .rows_affected())
}
