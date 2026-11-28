//! Request authentication.
//!
//! * session cookie on `/api/*`  -> `Via::Web`
//! * bearer token on `/api/*`    -> `Via::Api`
//! * bearer token on `/mcp`      -> `Via::Mcp` (the MCP router marks requests with [`McpChannel`])

use axum::{
    extract::FromRequestParts,
    http::{Method, header, request::Parts},
};
use axum_extra::extract::cookie::CookieJar;

use crate::{
    AppState,
    auth::session,
    error::AppError,
    models::{Actor, User, Via},
    service::tokens,
};

/// Request extension set by the MCP router so bearer tokens map to `Via::Mcp`.
#[derive(Clone, Copy, Debug)]
pub struct McpChannel;

/// The authenticated user and the channel they act through.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub user: User,
    pub actor: Actor,
}

/// Like [`CurrentUser`] but only accepts a browser session (not API tokens).
/// Used for sensitive routes: password change and token management.
#[derive(Debug, Clone)]
pub struct SessionUser(pub CurrentUser);

fn bearer(parts: &Parts) -> Option<&str> {
    parts
        .headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

/// Rejects cookie-authenticated state-changing requests from another origin.
fn check_origin(parts: &Parts) -> Result<(), AppError> {
    if matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return Ok(());
    }
    let Some(origin) = parts.headers.get(header::ORIGIN) else {
        return Ok(());
    };
    let origin = origin.to_str().unwrap_or_default();
    let origin_authority = origin.split_once("://").map(|(_, a)| a).unwrap_or(origin);
    let host = parts
        .headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if !host.is_empty() && origin_authority.eq_ignore_ascii_case(host) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        if let Some(token) = bearer(parts) {
            let user = tokens::authenticate(&state.pool, token)
                .await?
                .ok_or(AppError::Unauthorized)?;
            let via = if parts.extensions.get::<McpChannel>().is_some() {
                Via::Mcp
            } else {
                Via::Api
            };
            return Ok(CurrentUser {
                actor: Actor {
                    user_id: user.id.clone(),
                    via,
                },
                user,
            });
        }
        let jar = CookieJar::from_headers(&parts.headers);
        let cookie = jar
            .get(session::COOKIE_NAME)
            .ok_or(AppError::Unauthorized)?;
        let user = session::resolve(&state.pool, cookie.value())
            .await?
            .ok_or(AppError::Unauthorized)?;
        check_origin(parts)?;
        Ok(CurrentUser {
            actor: Actor {
                user_id: user.id.clone(),
                via: Via::Web,
            },
            user,
        })
    }
}

impl FromRequestParts<AppState> for SessionUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let current = CurrentUser::from_request_parts(parts, state).await?;
        if current.actor.via == Via::Web {
            Ok(SessionUser(current))
        } else {
            Err(AppError::Forbidden)
        }
    }
}
