mod common;

use axum::http::{Method, StatusCode, header};
use common::Auth;
use serde_json::json;

#[tokio::test]
async fn task_crud_over_rest() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;
    let auth = Auth::Cookie(&cookie);

    let res = app
        .request(
            Method::POST,
            "/api/tasks",
            auth,
            Some(json!({ "text": "(A) Buy milk +Groceries @shop due:2026-12-01" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.json);
    let id = res.json["id"].as_str().unwrap().to_string();
    assert_eq!(res.json["title"], "Buy milk");
    assert_eq!(res.json["projects"], json!(["Groceries"]));

    let res = app.request(Method::GET, "/api/tasks", auth, None).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json.as_array().unwrap().len(), 1);

    let res = app
        .request(
            Method::GET,
            "/api/tasks?project=groceries&done=false",
            auth,
            None,
        )
        .await;
    assert_eq!(res.json.as_array().unwrap().len(), 1);
    let res = app
        .request(Method::GET, "/api/tasks?context=phone", auth, None)
        .await;
    assert_eq!(res.json.as_array().unwrap().len(), 0);

    let res = app
        .request(
            Method::PATCH,
            &format!("/api/tasks/{id}"),
            auth,
            Some(json!({ "due_date": null, "title": "Buy oat milk" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.json);
    assert_eq!(res.json["title"], "Buy oat milk");
    assert_eq!(res.json["due_date"], json!(null));

    let res = app
        .request(
            Method::POST,
            &format!("/api/tasks/{id}/complete"),
            auth,
            None,
        )
        .await;
    assert_eq!(res.json["done"], true);
    let res = app
        .request(
            Method::POST,
            &format!("/api/tasks/{id}/complete"),
            auth,
            Some(json!({ "done": false })),
        )
        .await;
    assert_eq!(res.json["done"], false);

    let res = app
        .request(Method::DELETE, &format!("/api/tasks/{id}"), auth, None)
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.json["deleted_at"].is_string());
    let res = app.request(Method::GET, "/api/tasks", auth, None).await;
    assert_eq!(res.json.as_array().unwrap().len(), 0);
    let res = app
        .request(
            Method::POST,
            &format!("/api/tasks/{id}/restore"),
            auth,
            None,
        )
        .await;
    assert_eq!(res.json["deleted_at"], json!(null));

    let res = app
        .request(Method::GET, &format!("/api/tasks/{id}"), auth, None)
        .await;
    assert_eq!(res.status, StatusCode::OK);
}

#[tokio::test]
async fn validation_errors_are_400() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;
    let res = app
        .request(
            Method::POST,
            "/api/tasks",
            Auth::Cookie(&cookie),
            Some(json!({ "text": "milk", "due_date": "soon" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    assert!(res.json["error"].as_str().unwrap().contains("due_date"));
    let res = app
        .request(
            Method::GET,
            "/api/tasks/01JDQ7Z3K8M9N0P1Q2R3S4T5V6",
            Auth::Cookie(&cookie),
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn history_records_the_rest_channel() {
    let app = common::test_app().await;
    app.user("alice").await;
    app.user("bob").await;
    let cookie = app.login("alice").await;
    let bob_token = app.token("bob").await;

    let res = app
        .request(
            Method::POST,
            "/api/tasks",
            Auth::Cookie(&cookie),
            Some(json!({ "text": "milk" })),
        )
        .await;
    let id = res.json["id"].as_str().unwrap().to_string();
    app.request(
        Method::PATCH,
        &format!("/api/tasks/{id}"),
        Auth::Bearer(&bob_token),
        Some(json!({ "title": "Buy milk" })),
    )
    .await;

    let res = app
        .request(
            Method::GET,
            &format!("/api/tasks/{id}/history"),
            Auth::Cookie(&cookie),
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let events = res.json.as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["kind"], "created");
    assert_eq!(events[0]["via"], "web");
    assert_eq!(events[1]["kind"], "renamed");
    assert_eq!(events[1]["via"], "api");
    assert_eq!(events[1]["actor_name"], "bob");
}

#[tokio::test]
async fn private_tasks_are_404_for_others() {
    let app = common::test_app().await;
    app.user("alice").await;
    app.user("bob").await;
    let alice = app.token("alice").await;
    let bob = app.token("bob").await;

    let res = app
        .request(
            Method::POST,
            "/api/tasks",
            Auth::Bearer(&alice),
            Some(json!({ "text": "gift @private" })),
        )
        .await;
    let id = res.json["id"].as_str().unwrap().to_string();
    for (method, path) in [
        (Method::GET, format!("/api/tasks/{id}")),
        (Method::GET, format!("/api/tasks/{id}/history")),
        (Method::PATCH, format!("/api/tasks/{id}")),
        (Method::DELETE, format!("/api/tasks/{id}")),
    ] {
        let body = (method == Method::PATCH).then(|| json!({ "title": "x" }));
        assert_eq!(
            app.request(method, &path, Auth::Bearer(&bob), body)
                .await
                .status,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    let res = app
        .request(Method::GET, "/api/tasks", Auth::Bearer(&bob), None)
        .await;
    assert_eq!(res.json, json!([]));
}

#[tokio::test]
async fn projects_and_contexts() {
    let app = common::test_app().await;
    app.user("alice").await;
    let t = app.token("alice").await;
    app.request(
        Method::POST,
        "/api/tasks",
        Auth::Bearer(&t),
        Some(json!({ "text": "a +Home @phone" })),
    )
    .await;
    let res = app
        .request(Method::GET, "/api/projects", Auth::Bearer(&t), None)
        .await;
    assert_eq!(res.json, json!([{ "name": "Home", "count": 1 }]));
    let res = app
        .request(Method::GET, "/api/contexts", Auth::Bearer(&t), None)
        .await;
    assert_eq!(res.json, json!([{ "name": "phone", "count": 1 }]));
}

#[tokio::test]
async fn export_as_todotxt() {
    let app = common::test_app().await;
    app.user("alice").await;
    let t = app.token("alice").await;
    app.request(
        Method::POST,
        "/api/tasks",
        Auth::Bearer(&t),
        Some(json!({ "text": "(A) Buy milk +Groceries" })),
    )
    .await;
    app.request(
        Method::POST,
        "/api/tasks",
        Auth::Bearer(&t),
        Some(json!({ "text": "Pay rent" })),
    )
    .await;
    let res = app
        .request(Method::GET, "/api/export.txt", Auth::Bearer(&t), None)
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(
        res.headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/plain")
    );
    let body = res.json.as_str().unwrap();
    let lines: Vec<&str> = body.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("(A) ") && l.ends_with("Buy milk +Groceries"))
    );
}

#[tokio::test]
async fn token_management_is_session_only_and_owner_scoped() {
    let app = common::test_app().await;
    app.user("alice").await;
    app.user("bob").await;
    let alice = app.login("alice").await;
    let bob = app.login("bob").await;
    let alice_token = app.token("alice").await;

    let res = app
        .request(
            Method::POST,
            "/api/me/tokens",
            Auth::Cookie(&alice),
            Some(json!({ "name": "claude" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.json);
    let secret = res.json["secret"].as_str().unwrap().to_string();
    let id = res.json["token"]["id"].as_str().unwrap().to_string();
    assert!(secret.starts_with("mtd_"));

    let res = app
        .request(Method::GET, "/api/me/tokens", Auth::Cookie(&alice), None)
        .await;
    let names: Vec<_> = res
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["test", "claude"]);
    assert!(
        !res.json.to_string().contains("mtd_"),
        "secrets are never listed"
    );

    // Tokens cannot manage tokens.
    assert_eq!(
        app.request(
            Method::GET,
            "/api/me/tokens",
            Auth::Bearer(&alice_token),
            None
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.request(
            Method::POST,
            "/api/me/tokens",
            Auth::Bearer(&alice_token),
            Some(json!({ "name": "x" }))
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );
    // Bob cannot revoke Alice's token.
    assert_eq!(
        app.request(
            Method::DELETE,
            &format!("/api/me/tokens/{id}"),
            Auth::Cookie(&bob),
            None
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.request(
            Method::DELETE,
            &format!("/api/me/tokens/{id}"),
            Auth::Cookie(&alice),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.request(Method::GET, "/api/me", Auth::Bearer(&secret), None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}
