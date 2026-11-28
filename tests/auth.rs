mod common;

use axum::http::{Method, StatusCode, header};
use common::Auth;
use serde_json::json;

#[tokio::test]
async fn login_sets_an_http_only_session_cookie() {
    let app = common::test_app().await;
    app.user("alice").await;

    let res = app
        .request(
            Method::POST,
            "/api/auth/login",
            Auth::None,
            Some(json!({ "username": "alice", "password": "correct horse" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json["user"]["username"], "alice");
    let cookie = res.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.starts_with("my_todo_session="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
}

#[tokio::test]
async fn wrong_credentials_are_rejected() {
    let app = common::test_app().await;
    app.user("alice").await;
    for (u, p) in [("alice", "nope nope"), ("nobody", "correct horse")] {
        let res = app
            .request(
                Method::POST,
                "/api/auth/login",
                Auth::None,
                Some(json!({ "username": u, "password": p })),
            )
            .await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED);
        assert!(res.headers.get(header::SET_COOKIE).is_none());
    }
}

#[tokio::test]
async fn me_reports_user_and_channel() {
    let app = common::test_app().await;
    app.user("alice").await;

    assert_eq!(
        app.request(Method::GET, "/api/me", Auth::None, None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );

    let cookie = app.login("alice").await;
    let res = app
        .request(Method::GET, "/api/me", Auth::Cookie(&cookie), None)
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json["user"]["username"], "alice");
    assert_eq!(res.json["via"], "web");

    let token = app.token("alice").await;
    let res = app
        .request(Method::GET, "/api/me", Auth::Bearer(&token), None)
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json["via"], "api");

    let res = app
        .request(Method::GET, "/api/me", Auth::Bearer("mtd_bogus"), None)
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_invalidates_the_session() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;

    let res = app
        .request(
            Method::POST,
            "/api/auth/logout",
            Auth::Cookie(&cookie),
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let res = app
        .request(Method::GET, "/api/me", Auth::Cookie(&cookie), None)
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn disabled_users_lose_access() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;
    let token = app.token("alice").await;
    my_todo::service::users::set_disabled(&app.db.pool, "alice", true)
        .await
        .unwrap();

    assert_eq!(
        app.request(Method::GET, "/api/me", Auth::Cookie(&cookie), None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.request(Method::GET, "/api/me", Auth::Bearer(&token), None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn password_change_requires_a_session_not_a_token() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;
    let token = app.token("alice").await;
    let body = json!({ "current_password": "correct horse", "new_password": "brand new pass" });

    let res = app
        .request(
            Method::PUT,
            "/api/me/password",
            Auth::Bearer(&token),
            Some(body.clone()),
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);

    let res = app
        .request(
            Method::PUT,
            "/api/me/password",
            Auth::Cookie(&cookie),
            Some(body),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert!(
        my_todo::service::users::verify_login(&app.db.pool, "alice", "brand new pass")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn cookie_requests_from_a_foreign_origin_are_rejected() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;

    let res = app
        .request_with(
            Method::POST,
            "/api/auth/logout",
            Auth::Cookie(&cookie),
            None,
            &[("origin", "https://evil.example")],
        )
        .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN);

    let res = app
        .request_with(
            Method::POST,
            "/api/auth/logout",
            Auth::Cookie(&cookie),
            None,
            &[("origin", "http://localhost")],
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn repeated_login_failures_are_rate_limited() {
    let app = common::test_app().await;
    app.user("alice").await;
    let wrong = json!({ "username": "alice", "password": "nope nope" });
    for _ in 0..5 {
        let res = app
            .request(
                Method::POST,
                "/api/auth/login",
                Auth::None,
                Some(wrong.clone()),
            )
            .await;
        assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    }
    let right = json!({ "username": "ALICE", "password": "correct horse" });
    let res = app
        .request(Method::POST, "/api/auth/login", Auth::None, Some(right))
        .await;
    assert_eq!(
        res.status,
        StatusCode::TOO_MANY_REQUESTS,
        "locked even with the right password"
    );

    // Other accounts are unaffected.
    app.user("bob").await;
    app.login("bob").await;
}
