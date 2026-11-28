#![allow(dead_code)]

use sqlx::SqlitePool;
use tempfile::TempDir;

pub struct TestDb {
    pub pool: SqlitePool,
    pub path: std::path::PathBuf,
    _dir: TempDir,
}

pub async fn test_db() -> TestDb {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("todo.db");
    let pool = my_todo::db::connect(&path).await.unwrap();
    TestDb {
        pool,
        path,
        _dir: dir,
    }
}

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

pub struct TestApp {
    pub db: TestDb,
    pub router: Router,
}

pub async fn test_app() -> TestApp {
    test_app_with(my_todo::config::Config::default()).await
}

pub async fn test_app_with(config: my_todo::config::Config) -> TestApp {
    let db = test_db().await;
    let state = my_todo::AppState::new(db.pool.clone(), config);
    let router = my_todo::app(state);
    TestApp { db, router }
}

pub struct Res {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
}

/// How a test request authenticates.
#[derive(Clone, Copy)]
pub enum Auth<'a> {
    None,
    Cookie(&'a str),
    Bearer(&'a str),
}

impl TestApp {
    pub async fn user(&self, username: &str) -> my_todo::models::User {
        my_todo::service::users::create(&self.db.pool, username, "", "correct horse")
            .await
            .unwrap()
    }

    pub async fn token(&self, username: &str) -> String {
        let id: String = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
            .bind(username)
            .fetch_one(&self.db.pool)
            .await
            .unwrap();
        my_todo::service::tokens::create(&self.db.pool, &id, "test")
            .await
            .unwrap()
            .1
    }

    /// Logs in and returns the session cookie (`name=value`).
    pub async fn login(&self, username: &str) -> String {
        let res = self
            .request(
                Method::POST,
                "/api/auth/login",
                Auth::None,
                Some(serde_json::json!({ "username": username, "password": "correct horse" })),
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "login failed: {}", res.json);
        let set_cookie = res.headers[header::SET_COOKIE].to_str().unwrap();
        set_cookie.split(';').next().unwrap().to_string()
    }

    pub async fn request(
        &self,
        method: Method,
        uri: &str,
        auth: Auth<'_>,
        body: Option<Value>,
    ) -> Res {
        self.request_with(method, uri, auth, body, &[]).await
    }

    pub async fn request_with(
        &self,
        method: Method,
        uri: &str,
        auth: Auth<'_>,
        body: Option<Value>,
        extra_headers: &[(&str, &str)],
    ) -> Res {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "localhost");
        match auth {
            Auth::None => {}
            Auth::Cookie(c) => req = req.header(header::COOKIE, c),
            Auth::Bearer(t) => req = req.header(header::AUTHORIZATION, format!("Bearer {t}")),
        }
        let mut req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string()))
                .unwrap(),
            None => req.body(Body::empty()).unwrap(),
        };
        for (k, v) in extra_headers {
            req.headers_mut().insert(
                header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                header::HeaderValue::from_str(v).unwrap(),
            );
        }
        let res = self.router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
        Res {
            status,
            headers,
            json,
        }
    }
}
