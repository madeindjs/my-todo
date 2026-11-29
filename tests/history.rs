mod common;

use my_todo::{
    error::AppError,
    models::{Actor, Via},
    service::tasks::{self, NewTask, TaskPatch},
};
use serde_json::json;

async fn users(db: &common::TestDb) -> (String, String) {
    let a = my_todo::service::users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();
    let b = my_todo::service::users::create(&db.pool, "bob", "Bob", "correct horse")
        .await
        .unwrap();
    (a.id, b.id)
}

fn kinds(events: &[tasks::TaskEvent]) -> Vec<&str> {
    events.iter().map(|e| e.kind.as_str()).collect()
}

#[tokio::test]
async fn each_logical_change_is_one_event_with_actor_and_channel() {
    let db = common::test_db().await;
    let (alice, bob) = users(&db).await;
    let web = Actor {
        user_id: alice.clone(),
        via: Via::Web,
    };
    let mcp = Actor {
        user_id: bob.clone(),
        via: Via::Mcp,
    };
    let api = Actor {
        user_id: alice.clone(),
        via: Via::Api,
    };
    let p = &db.pool;

    let t = tasks::create(
        p,
        &web,
        NewTask {
            text: Some("milk +Groceries".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::update(
        p,
        &mcp,
        &t.id,
        TaskPatch {
            title: Some("Buy milk".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::set_done(p, &api, &t.id, true).await.unwrap();
    tasks::set_done(p, &web, &t.id, false).await.unwrap();
    tasks::update(
        p,
        &web,
        &t.id,
        TaskPatch {
            due_date: Some(Some("2026-12-01".into())),
            start_date: Some(Some("2026-11-30".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::update(
        p,
        &web,
        &t.id,
        TaskPatch {
            priority: Some(Some("A".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::update(
        p,
        &web,
        &t.id,
        TaskPatch {
            contexts: Some(vec!["shop".into()]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::update(
        p,
        &web,
        &t.id,
        TaskPatch {
            contexts: Some(vec!["shop".into(), "private".into()]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::delete(p, &web, &t.id).await.unwrap();
    tasks::restore(p, &web, &t.id).await.unwrap();

    let events = tasks::history(p, &alice, &t.id).await.unwrap();
    assert_eq!(
        kinds(&events),
        [
            "created",
            "renamed",
            "completed",
            "reopened",
            "dates_changed",
            "priority_changed",
            "tags_changed",
            "privacy_changed",
            "deleted",
            "restored"
        ]
    );

    let renamed = &events[1];
    assert_eq!(renamed.actor_id, bob);
    assert_eq!(renamed.actor_name, "Bob");
    assert_eq!(renamed.via, Via::Mcp);
    assert_eq!(renamed.changes, json!({ "title": ["milk", "Buy milk"] }));

    assert_eq!(events[0].via, Via::Web);
    assert_eq!(events[2].via, Via::Api);
    assert_eq!(
        events[4].changes,
        json!({ "due_date": [null, "2026-12-01"], "start_date": [null, "2026-11-30"] })
    );
    assert_eq!(events[5].changes, json!({ "priority": [null, "A"] }));
    assert_eq!(events[6].changes, json!({ "contexts": [[], ["shop"]] }));
    assert_eq!(
        events[7].changes,
        json!({ "is_private": [false, true] }),
        "@private is reported as privacy, not as a tag change"
    );
    for e in &events {
        assert_eq!(
            e.recorded_at.len(),
            24,
            "canonical RFC 3339: {}",
            e.recorded_at
        );
        assert_eq!(
            e.occurred_at.len(),
            24,
            "canonical RFC 3339: {}",
            e.occurred_at
        );
    }
}

#[tokio::test]
async fn text_edit_touching_several_fields_yields_several_events() {
    let db = common::test_db().await;
    let (alice, _) = users(&db).await;
    let web = Actor {
        user_id: alice.clone(),
        via: Via::Web,
    };
    let t = tasks::create(
        &db.pool,
        &web,
        NewTask {
            text: Some("milk".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::update(
        &db.pool,
        &web,
        &t.id,
        TaskPatch {
            text: Some("(A) Buy milk +Groceries".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let events = tasks::history(&db.pool, &alice, &t.id).await.unwrap();
    assert_eq!(
        kinds(&events),
        ["created", "renamed", "priority_changed", "tags_changed"]
    );
}

#[tokio::test]
async fn no_op_update_records_nothing() {
    let db = common::test_db().await;
    let (alice, _) = users(&db).await;
    let web = Actor {
        user_id: alice.clone(),
        via: Via::Web,
    };
    let t = tasks::create(
        &db.pool,
        &web,
        NewTask {
            text: Some("milk".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    tasks::update(
        &db.pool,
        &web,
        &t.id,
        TaskPatch {
            text: Some("milk".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        tasks::history(&db.pool, &alice, &t.id).await.unwrap().len(),
        1
    );
}

#[tokio::test]
async fn history_of_a_private_task_is_hidden_from_others() {
    let db = common::test_db().await;
    let (alice, bob) = users(&db).await;
    let web = Actor {
        user_id: alice.clone(),
        via: Via::Web,
    };
    let t = tasks::create(
        &db.pool,
        &web,
        NewTask {
            text: Some("gift @private".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        tasks::history(&db.pool, &bob, &t.id).await,
        Err(AppError::NotFound)
    ));
    assert_eq!(
        tasks::history(&db.pool, &alice, &t.id).await.unwrap().len(),
        1
    );
}

#[tokio::test]
async fn description_edits_are_recorded() {
    let db = common::test_db().await;
    let (alice, _) = users(&db).await;
    let web = Actor {
        user_id: alice,
        via: Via::Web,
    };
    let t = tasks::create(
        &db.pool,
        &web,
        NewTask {
            text: Some("Plan trip".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for description in ["- book train", "- book train", "- book train\n- hotel"] {
        tasks::update(
            &db.pool,
            &web,
            &t.id,
            TaskPatch {
                description: Some(description.into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    let events = tasks::history(&db.pool, &web.user_id, &t.id).await.unwrap();
    assert_eq!(
        kinds(&events),
        ["created", "description_changed", "description_changed"],
        "a no-op edit records nothing"
    );
    assert_eq!(
        events[2].changes,
        json!({ "description": ["- book train", "- book train\n- hotel"] })
    );
}
