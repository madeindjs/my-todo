mod common;

use axum::http::{Method, StatusCode, header};
use common::{Auth, TestApp};
use serde_json::{Value, json};

const MCP_HEADERS: &[(&str, &str)] = &[
    ("accept", "application/json, text/event-stream"),
    ("mcp-protocol-version", "2025-06-18"),
];

async fn rpc(app: &TestApp, token: &str, method: &str, params: Value) -> common::Res {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    app.request_with(
        Method::POST,
        "/mcp",
        Auth::Bearer(token),
        Some(body),
        MCP_HEADERS,
    )
    .await
}

/// Calls a tool and returns its structured result (or panics with the error).
async fn call(app: &TestApp, token: &str, tool: &str, args: Value) -> Value {
    let res = rpc(
        app,
        token,
        "tools/call",
        json!({ "name": tool, "arguments": args }),
    )
    .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.json);
    let result = &res.json["result"];
    assert_ne!(result["isError"], true, "tool error: {result}");
    result["structuredContent"].clone()
}

async fn setup() -> (TestApp, String, String) {
    let app = common::test_app().await;
    app.user("alice").await;
    app.user("bob").await;
    let alice = app.token("alice").await;
    let bob = app.token("bob").await;
    (app, alice, bob)
}

#[tokio::test]
async fn requires_a_valid_bearer_token() {
    let app = common::test_app().await;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let res = app
        .request_with(
            Method::POST,
            "/mcp",
            Auth::None,
            Some(body.clone()),
            MCP_HEADERS,
        )
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    assert!(res.headers.get(header::WWW_AUTHENTICATE).is_some());
    let res = app
        .request_with(
            Method::POST,
            "/mcp",
            Auth::Bearer("mtd_nope"),
            Some(body),
            MCP_HEADERS,
        )
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn session_cookies_are_not_accepted_on_mcp() {
    let app = common::test_app().await;
    app.user("alice").await;
    let cookie = app.login("alice").await;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let res = app
        .request_with(
            Method::POST,
            "/mcp",
            Auth::Cookie(&cookie),
            Some(body),
            MCP_HEADERS,
        )
        .await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn lists_the_todo_tools() {
    let (app, alice, _) = setup().await;
    let res = rpc(&app, &alice, "tools/list", json!({})).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.json);
    let mut names: Vec<String> = res.json["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "add_task",
            "complete_task",
            "delete_task",
            "get_task",
            "get_task_history",
            "list_contexts",
            "list_projects",
            "list_tasks",
            "update_task"
        ]
    );
}

#[tokio::test]
async fn agent_acts_as_the_token_owner_and_history_says_mcp() {
    let (app, alice, bob) = setup().await;

    let task = call(
        &app,
        &alice,
        "add_task",
        json!({ "text": "(A) Buy milk +Groceries @shop due:2026-12-01" }),
    )
    .await;
    let id = task["id"].as_str().unwrap().to_string();
    assert_eq!(task["title"], "Buy milk");
    assert_eq!(task["due_date"], "2026-12-01");

    let updated = call(
        &app,
        &alice,
        "update_task",
        json!({ "id": id, "title": "Buy oat milk", "due_date": "", "description": "- 2 litres" }),
    )
    .await;
    assert_eq!(updated["title"], "Buy oat milk");
    assert_eq!(updated["description"], "- 2 litres");
    assert_eq!(updated["due_date"], Value::Null, "empty string clears");

    let done = call(&app, &bob, "complete_task", json!({ "id": id })).await;
    assert_eq!(done["done"], true);

    let history = call(&app, &alice, "get_task_history", json!({ "id": id })).await;
    let events = history["events"].as_array().unwrap();
    let summary: Vec<(String, String, String)> = events
        .iter()
        .map(|e| {
            (
                e["kind"].as_str().unwrap().into(),
                e["via"].as_str().unwrap().into(),
                e["actor_name"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("created".into(), "mcp".into(), "alice".into()),
            ("renamed".into(), "mcp".into(), "alice".into()),
            ("description_changed".into(), "mcp".into(), "alice".into()),
            ("dates_changed".into(), "mcp".into(), "alice".into()),
            ("completed".into(), "mcp".into(), "bob".into()),
        ]
    );
}

#[tokio::test]
async fn list_filters_and_privacy() {
    let (app, alice, bob) = setup().await;
    call(
        &app,
        &alice,
        "add_task",
        json!({ "text": "Milk +Groceries @shop" }),
    )
    .await;
    call(
        &app,
        &alice,
        "add_task",
        json!({ "text": "Gift for Bob @private" }),
    )
    .await;

    let all = call(&app, &alice, "list_tasks", json!({})).await;
    assert_eq!(all["tasks"].as_array().unwrap().len(), 2);
    let bobs = call(&app, &bob, "list_tasks", json!({})).await;
    assert_eq!(bobs["tasks"].as_array().unwrap().len(), 1);
    let filtered = call(
        &app,
        &alice,
        "list_tasks",
        json!({ "project": "groceries" }),
    )
    .await;
    assert_eq!(filtered["tasks"][0]["title"], "Milk");

    let projects = call(&app, &bob, "list_projects", json!({})).await;
    assert_eq!(
        projects,
        json!({ "projects": [{ "name": "Groceries", "count": 1 }] })
    );
    let contexts = call(&app, &bob, "list_contexts", json!({})).await;
    assert_eq!(
        contexts,
        json!({ "contexts": [{ "name": "shop", "count": 1 }] })
    );

    // A private task is invisible to other agents.
    let private_id = all["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["is_private"] == true)
        .unwrap()["id"]
        .clone();
    let res = rpc(
        &app,
        &bob,
        "tools/call",
        json!({ "name": "get_task", "arguments": { "id": private_id } }),
    )
    .await;
    assert_eq!(res.json["result"]["isError"], true, "{}", res.json);
}

#[tokio::test]
async fn delete_task() {
    let (app, alice, _) = setup().await;
    let task = call(&app, &alice, "add_task", json!({ "text": "Old" })).await;
    let deleted = call(&app, &alice, "delete_task", json!({ "id": task["id"] })).await;
    assert!(deleted["deleted_at"].is_string());
    let all = call(&app, &alice, "list_tasks", json!({})).await;
    assert_eq!(all["tasks"], json!([]));
}

#[tokio::test]
async fn only_known_hosts_are_served() {
    let tools = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let with_host = |host: &'static str| {
        let mut h = MCP_HEADERS.to_vec();
        h.push(("host", host));
        h
    };

    let app = common::test_app().await;
    app.user("alice").await;
    let token = app.token("alice").await;
    let res = app
        .request_with(
            Method::POST,
            "/mcp",
            Auth::Bearer(&token),
            Some(tools.clone()),
            &with_host("todo.example.com"),
        )
        .await;
    assert_ne!(
        res.status,
        StatusCode::OK,
        "unknown host rejected (DNS rebinding protection)"
    );

    let config = my_todo::config::Config {
        public_hosts: vec!["todo.example.com".into()],
        ..Default::default()
    };
    let app = common::test_app_with(config).await;
    app.user("alice").await;
    let token = app.token("alice").await;
    let res = app
        .request_with(
            Method::POST,
            "/mcp",
            Auth::Bearer(&token),
            Some(tools),
            &with_host("todo.example.com"),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.json);
}
