use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post, put},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::{
        extract::{CurrentUser, SessionUser},
        session,
    },
    error::{AppError, AppResult},
    service::users,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/me/password", put(change_password))
}

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    Json(body): Json<LoginBody>,
) -> AppResult<(CookieJar, Json<Value>)> {
    let username = body.username.trim();
    if state.login_limiter.is_locked(username) {
        return Err(AppError::TooManyRequests);
    }
    let Some(user) = users::verify_login(&state.pool, username, &body.password).await? else {
        state.login_limiter.record_failure(username);
        return Err(AppError::Unauthorized);
    };
    state.login_limiter.reset(username);
    let secret = session::create(&state.pool, &user.id).await?;
    let cookie = Cookie::build((session::COOKIE_NAME, secret))
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(state.config.secure_cookies)
        .path("/")
        .max_age(time::Duration::days(session::TTL_DAYS))
        .build();
    Ok((jar.add(cookie), Json(json!({ "user": user }))))
}

async fn logout(
    State(state): State<AppState>,
    SessionUser(_): SessionUser,
    jar: CookieJar,
) -> AppResult<(CookieJar, StatusCode)> {
    if let Some(c) = jar.get(session::COOKIE_NAME) {
        session::delete(&state.pool, c.value()).await?;
    }
    let removal = Cookie::build((session::COOKIE_NAME, "")).path("/").build();
    Ok((jar.remove(removal), StatusCode::NO_CONTENT))
}

async fn me(current: CurrentUser) -> Json<Value> {
    Json(json!({ "user": current.user, "via": current.actor.via }))
}

#[derive(Deserialize)]
struct PasswordBody {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(state): State<AppState>,
    SessionUser(current): SessionUser,
    Json(body): Json<PasswordBody>,
) -> AppResult<StatusCode> {
    users::change_own_password(
        &state.pool,
        &current.user.id,
        &body.current_password,
        &body.new_password,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
