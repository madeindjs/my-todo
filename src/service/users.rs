//! User accounts. Accounts are created from the CLI only; the web app can
//! only change the current user's own password.

use sqlx::SqlitePool;

use crate::{
    auth::password,
    clock,
    error::{AppError, AppResult},
    models::User,
};

pub const MIN_PASSWORD_LEN: usize = 8;

fn validate_username(username: &str) -> AppResult<()> {
    let ok = (1..=32).contains(&username.len())
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if ok {
        Ok(())
    } else {
        Err(AppError::BadRequest(
            "username must be 1-32 characters: letters, digits, '_', '-' or '.'".into(),
        ))
    }
}

fn validate_password(password: &str) -> AppResult<()> {
    if password.chars().count() >= MIN_PASSWORD_LEN {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        )))
    }
}

async fn hash_password(password: &str) -> AppResult<String> {
    let password = password.to_owned();
    Ok(
        tokio::task::spawn_blocking(move || password::hash(&password))
            .await
            .map_err(anyhow::Error::from)??,
    )
}

async fn verify_password(password: &str, phc: String) -> bool {
    let password = password.to_owned();
    tokio::task::spawn_blocking(move || password::verify(&password, &phc))
        .await
        .unwrap_or(false)
}

pub async fn create(
    pool: &SqlitePool,
    username: &str,
    display_name: &str,
    password: &str,
) -> AppResult<User> {
    validate_username(username)?;
    validate_password(password)?;
    let display_name = match display_name.trim() {
        "" => username,
        name => name,
    };
    let hash = hash_password(password).await?;
    let id = ulid::Ulid::generate().to_string();
    let result = sqlx::query(
        "INSERT INTO users (id, username, display_name, password_hash, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(username)
    .bind(display_name)
    .bind(&hash)
    .bind(clock::now())
    .execute(pool)
    .await;
    match result {
        Ok(_) => get(pool, &id).await,
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Err(AppError::Conflict(
            format!("username '{username}' is already taken"),
        )),
        Err(e) => Err(e.into()),
    }
}

pub async fn list(pool: &SqlitePool) -> AppResult<Vec<User>> {
    Ok(sqlx::query_as(
        "SELECT id, username, display_name, disabled_at, created_at FROM users ORDER BY username",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &SqlitePool, id: &str) -> AppResult<User> {
    Ok(sqlx::query_as(
        "SELECT id, username, display_name, disabled_at, created_at FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_one(pool)
    .await?)
}

/// Returns the user if the credentials are valid and the account is enabled.
pub async fn verify_login(
    pool: &SqlitePool,
    username: &str,
    password: &str,
) -> AppResult<Option<User>> {
    let row: Option<(String, String, Option<String>)> =
        sqlx::query_as("SELECT id, password_hash, disabled_at FROM users WHERE username = ?")
            .bind(username)
            .fetch_optional(pool)
            .await?;
    let Some((id, hash, disabled_at)) = row else {
        // Same cost as a real check, so usernames cannot be probed by timing.
        verify_password(password, password::dummy_hash().to_owned()).await;
        return Ok(None);
    };
    if !verify_password(password, hash).await || disabled_at.is_some() {
        return Ok(None);
    }
    get(pool, &id).await.map(Some)
}

/// Resets a password (CLI). Also logs the user out everywhere.
pub async fn set_password(pool: &SqlitePool, username: &str, password: &str) -> AppResult<()> {
    validate_password(password)?;
    let hash = hash_password(password).await?;
    let mut tx = pool.begin().await?;
    let id: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(username)
        .fetch_optional(&mut *tx)
        .await?;
    let id = id.ok_or(AppError::NotFound)?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(&hash)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Changes the current user's password after checking the old one.
pub async fn change_own_password(
    pool: &SqlitePool,
    user_id: &str,
    old: &str,
    new: &str,
) -> AppResult<()> {
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    if !verify_password(old, hash).await {
        return Err(AppError::BadRequest("current password is incorrect".into()));
    }
    validate_password(new)?;
    let hash = hash_password(new).await?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(&hash)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Disables or re-enables an account. Disabling ends its sessions; the user
/// row is kept so task history still shows who did what.
pub async fn set_disabled(pool: &SqlitePool, username: &str, disabled: bool) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let id: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(username)
        .fetch_optional(&mut *tx)
        .await?;
    let id = id.ok_or(AppError::NotFound)?;
    sqlx::query("UPDATE users SET disabled_at = ? WHERE id = ?")
        .bind(disabled.then(clock::now))
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    if disabled {
        sqlx::query("DELETE FROM sessions WHERE user_id = ?")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
