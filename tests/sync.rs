mod common;

use axum::http::{Method, StatusCode};
use common::{Auth, TestApp};
use serde_json::{Value, json};

const ID: &str = "01JDQ7Z3K8M9N0P1Q2R3S4T5V6";

fn upsert(op_id: &str, task: Value, updated_at: &str) -> Value {
    json!({ "op_id": op_id, "type": "upsert", "task": task, "updated_at": updated_at })
}

fn task_body(title: &str, contexts: &[&str]) -> Value {
    json!({
        "id": ID, "title": title, "priority": null, "done": false, "completed_at": null,
        "created_at": "2026-11-20T10:00:00.000Z", "start_date": null, "due_date": "2026-12-01",
        "projects": ["Home"], "contexts": contexts, "extra": {}
    })
}

async fn push(app: &TestApp, auth: Auth<'_>, ops: Vec<Value>) -> Vec<Value> {
    let res = app
        .request(
            Method::POST,
            "/api/sync/push",
            auth,
            Some(json!({ "ops": ops })),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.json);
    res.json["results"].as_array().unwrap().clone()
}

async fn pull(app: &TestApp, auth: Auth<'_>, since: i64) -> Value {
    let res = app
        .request(
            Method::GET,
            &format!("/api/sync/pull?since={since}"),
            auth,
            None,
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.json);
    res.json
}

async fn setup() -> (TestApp, String, String) {
    let app = common::test_app().await;
    app.user("alice").await;
    app.user("bob").await;
    let alice = app.login("alice").await;
    let bob = app.login("bob").await;
    (app, alice, bob)
}

#[tokio::test]
async fn offline_creation_keeps_client_id_and_times() {
    let (app, alice, _) = setup().await;
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op1",
            task_body("Buy milk", &[]),
            "2026-11-20T10:05:00.000Z",
        )],
    )
    .await;
    assert_eq!(results[0]["op_id"], "op1");
    assert_eq!(results[0]["status"], "applied", "{}", results[0]);
    assert_eq!(results[0]["task"]["id"], ID);
    assert_eq!(results[0]["task"]["created_at"], "2026-11-20T10:00:00.000Z");
    assert_eq!(results[0]["task"]["updated_at"], "2026-11-20T10:05:00.000Z");

    let history = app
        .request(
            Method::GET,
            &format!("/api/tasks/{ID}/history"),
            Auth::Cookie(&alice),
            None,
        )
        .await
        .json;
    assert_eq!(history[0]["kind"], "created");
    assert_eq!(history[0]["via"], "web");
    assert_eq!(
        history[0]["occurred_at"], "2026-11-20T10:05:00.000Z",
        "client time of the edit"
    );
}

#[tokio::test]
async fn last_write_wins_and_stale_ops_leave_no_history() {
    let (app, alice, bob) = setup().await;
    push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op1",
            task_body("Buy milk", &[]),
            "2026-11-20T10:00:00.000Z",
        )],
    )
    .await;
    // Bob edits later (server time = now, far after 2026-11-20).
    let res = app
        .request(
            Method::PATCH,
            &format!("/api/tasks/{ID}"),
            Auth::Cookie(&bob),
            Some(json!({ "title": "Buy oat milk" })),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);

    // Alice's offline edit from before Bob's edit loses.
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op2",
            task_body("Buy soy milk", &[]),
            "2026-11-20T11:00:00.000Z",
        )],
    )
    .await;
    assert_eq!(results[0]["status"], "rejected");
    assert_eq!(results[0]["reason"], "stale");
    assert_eq!(
        results[0]["task"]["title"], "Buy oat milk",
        "current server row returned"
    );
    let history = app
        .request(
            Method::GET,
            &format!("/api/tasks/{ID}/history"),
            Auth::Cookie(&alice),
            None,
        )
        .await
        .json;
    assert_eq!(
        history.as_array().unwrap().len(),
        2,
        "created + renamed only"
    );

    // A newer edit wins (timestamps in the future are clamped to now + 1 min).
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op3",
            task_body("Buy soy milk", &[]),
            "2999-01-01T00:00:00.000Z",
        )],
    )
    .await;
    assert_eq!(results[0]["status"], "applied", "{}", results[0]);
    let updated_at = results[0]["task"]["updated_at"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(updated_at.as_str() < "2100-01-01", "clamped: {updated_at}");
}

#[tokio::test]
async fn pull_streams_changes_since_the_cursor() {
    let (app, alice, bob) = setup().await;
    let first = pull(&app, Auth::Cookie(&bob), 0).await;
    assert_eq!(first["tasks"], json!([]));
    let cursor = first["cursor"].as_i64().unwrap();

    push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op1",
            task_body("Buy milk", &[]),
            "2026-11-20T10:00:00.000Z",
        )],
    )
    .await;
    let page = pull(&app, Auth::Cookie(&bob), cursor).await;
    assert_eq!(page["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(page["tasks"][0]["title"], "Buy milk");
    assert_eq!(page["removed"], json!([]));
    let cursor = page["cursor"].as_i64().unwrap();
    assert!(cursor > 0);
    assert_eq!(page["more"], false);

    let again = pull(&app, Auth::Cookie(&bob), cursor).await;
    assert_eq!(again["tasks"], json!([]));
    assert_eq!(again["cursor"].as_i64().unwrap(), cursor);
}

#[tokio::test]
async fn deletes_and_privacy_changes_become_tombstones() {
    let (app, alice, bob) = setup().await;
    push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op1",
            task_body("Gift", &[]),
            "2026-11-20T10:00:00.000Z",
        )],
    )
    .await;
    let cursor = pull(&app, Auth::Cookie(&bob), 0).await["cursor"]
        .as_i64()
        .unwrap();

    // Alice makes it private: Bob must drop it, Alice keeps it.
    push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op2",
            task_body("Gift", &["private"]),
            "2026-11-20T10:01:00.000Z",
        )],
    )
    .await;
    let bob_page = pull(&app, Auth::Cookie(&bob), cursor).await;
    assert_eq!(bob_page["tasks"], json!([]));
    assert_eq!(bob_page["removed"], json!([ID]));
    let alice_page = pull(&app, Auth::Cookie(&alice), cursor).await;
    assert_eq!(alice_page["tasks"][0]["is_private"], true);

    // Bob cannot write to it.
    let results = push(
        &app,
        Auth::Cookie(&bob),
        vec![upsert(
            "op3",
            task_body("Hacked", &[]),
            "2999-01-01T00:00:00.000Z",
        )],
    )
    .await;
    assert_eq!(results[0]["status"], "rejected");
    assert_eq!(results[0]["reason"], "not_found");
    assert_eq!(results[0].get("task"), None, "no data leaked");

    // Delete op.
    let cursor = alice_page["cursor"].as_i64().unwrap();
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![json!({ "op_id": "op4", "type": "delete", "task_id": ID, "updated_at": "2026-11-20T10:02:00.000Z" })],
    )
    .await;
    assert_eq!(results[0]["status"], "applied", "{}", results[0]);
    let page = pull(&app, Auth::Cookie(&alice), cursor).await;
    assert_eq!(page["removed"], json!([ID]));
}

#[tokio::test]
async fn non_owner_cannot_change_privacy_through_sync() {
    let (app, alice, bob) = setup().await;
    push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op1",
            task_body("Chore", &[]),
            "2026-11-20T10:00:00.000Z",
        )],
    )
    .await;
    let results = push(
        &app,
        Auth::Cookie(&bob),
        vec![upsert(
            "op2",
            task_body("Chore", &["private"]),
            "2999-01-01T00:00:00.000Z",
        )],
    )
    .await;
    assert_eq!(results[0]["status"], "rejected");
    assert_eq!(results[0]["reason"], "forbidden");
    assert_eq!(results[0]["task"]["is_private"], false);
}

#[tokio::test]
async fn invalid_ops_are_rejected_individually() {
    let (app, alice, _) = setup().await;
    let mut bad = task_body("Bad", &[]);
    bad["due_date"] = json!("soon");
    let mut other = task_body("Good", &[]);
    other["id"] = json!("01JDQ7Z3K8M9N0P1Q2R3S4T5V7");
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![
            upsert("bad", bad, "2026-11-20T10:00:00.000Z"),
            upsert("good", other, "2026-11-20T10:00:00.000Z"),
        ],
    )
    .await;
    assert_eq!(results[0]["status"], "rejected");
    assert_eq!(results[0]["reason"], "invalid");
    assert_eq!(results[1]["status"], "applied");
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert("ts", task_body("x", &[]), "yesterday")],
    )
    .await;
    assert_eq!(results[0]["reason"], "invalid");
}

#[tokio::test]
async fn description_syncs_and_older_clients_do_not_erase_it() {
    let (app, alice, _) = setup().await;
    let mut body = task_body("Plan trip", &[]);
    body["description"] = json!("**Train** at 9");
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert("op1", body, "2026-11-20T10:00:00.000Z")],
    )
    .await;
    assert_eq!(results[0]["task"]["description"], "**Train** at 9");

    // A client that does not know about descriptions omits the field.
    let results = push(
        &app,
        Auth::Cookie(&alice),
        vec![upsert(
            "op2",
            task_body("Plan the trip", &[]),
            "2026-11-20T11:00:00.000Z",
        )],
    )
    .await;
    assert_eq!(results[0]["status"], "applied");
    assert_eq!(results[0]["task"]["title"], "Plan the trip");
    assert_eq!(results[0]["task"]["description"], "**Train** at 9");

    let page = pull(&app, Auth::Cookie(&alice), 0).await;
    assert_eq!(page["tasks"][0]["description"], "**Train** at 9");
}
