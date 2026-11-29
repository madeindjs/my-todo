mod common;

use my_todo::{
    error::AppError,
    models::{Actor, Via},
    service::tasks::{self, NewTask, TaskFilter, TaskPatch},
};

struct Ctx {
    db: common::TestDb,
    alice: Actor,
    bob: Actor,
}

async fn setup() -> Ctx {
    let db = common::test_db().await;
    let a = my_todo::service::users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();
    let b = my_todo::service::users::create(&db.pool, "bob", "Bob", "correct horse")
        .await
        .unwrap();
    Ctx {
        db,
        alice: Actor {
            user_id: a.id,
            via: Via::Web,
        },
        bob: Actor {
            user_id: b.id,
            via: Via::Web,
        },
    }
}

fn text(line: &str) -> NewTask {
    NewTask {
        text: Some(line.into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn create_from_todotxt_line() {
    let c = setup().await;
    let t = tasks::create(
        &c.db.pool,
        &c.alice,
        text("(A) Buy milk +Groceries @shop due:2026-12-01 t:2026-11-30"),
    )
    .await
    .unwrap();
    assert_eq!(t.id.len(), 26);
    assert_eq!(t.owner_id, c.alice.user_id);
    assert_eq!(t.title, "Buy milk");
    assert_eq!(t.priority.as_deref(), Some("A"));
    assert_eq!(t.projects, ["Groceries"]);
    assert_eq!(t.contexts, ["shop"]);
    assert_eq!(t.due_date.as_deref(), Some("2026-12-01"));
    assert_eq!(t.start_date.as_deref(), Some("2026-11-30"));
    assert!(!t.done && !t.is_private);
    assert!(t.rev > 0);
    let created_day = &t.created_at[..10];
    assert_eq!(
        t.text,
        format!("(A) {created_day} Buy milk +Groceries @shop due:2026-12-01 t:2026-11-30")
    );
}

#[tokio::test]
async fn create_structured_with_client_id() {
    let c = setup().await;
    let id = "01JDQ7Z3K8M9N0P1Q2R3S4T5V6".to_string();
    let t = tasks::create(
        &c.db.pool,
        &c.alice,
        NewTask {
            id: Some(id.clone()),
            title: Some("Call mom".into()),
            contexts: Some(vec!["phone".into()]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t.id, id);
    assert_eq!(t.contexts, ["phone"]);

    let dup = tasks::create(
        &c.db.pool,
        &c.alice,
        NewTask {
            id: Some(id),
            title: Some("x".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(dup, Err(AppError::Conflict(_))));
    let bad = tasks::create(
        &c.db.pool,
        &c.alice,
        NewTask {
            id: Some("nope".into()),
            title: Some("x".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(bad, Err(AppError::BadRequest(_))));
    let empty = tasks::create(&c.db.pool, &c.alice, text("   ")).await;
    assert!(matches!(empty, Err(AppError::BadRequest(_))));
}

#[tokio::test]
async fn private_tasks_are_only_visible_to_their_owner() {
    let c = setup().await;
    let shared = tasks::create(&c.db.pool, &c.alice, text("Shared chore"))
        .await
        .unwrap();
    let private = tasks::create(&c.db.pool, &c.alice, text("Gift for Bob @private"))
        .await
        .unwrap();
    assert!(private.is_private);

    let bob_sees: Vec<_> = tasks::list(&c.db.pool, &c.bob.user_id, &TaskFilter::default())
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(bob_sees, std::slice::from_ref(&shared.id));
    assert_eq!(
        tasks::list(&c.db.pool, &c.alice.user_id, &TaskFilter::default())
            .await
            .unwrap()
            .len(),
        2
    );

    assert!(matches!(
        tasks::get(&c.db.pool, &c.bob.user_id, &private.id).await,
        Err(AppError::NotFound)
    ));
    assert!(
        tasks::get(&c.db.pool, &c.bob.user_id, &shared.id)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn shared_tasks_can_be_edited_by_anyone_private_ones_only_by_the_owner() {
    let c = setup().await;
    let shared = tasks::create(&c.db.pool, &c.alice, text("Shared chore"))
        .await
        .unwrap();
    let private = tasks::create(&c.db.pool, &c.alice, text("Secret @private"))
        .await
        .unwrap();

    let edited = tasks::update(
        &c.db.pool,
        &c.bob,
        &shared.id,
        TaskPatch {
            title: Some("Shared chore!".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(edited.title, "Shared chore!");
    assert_eq!(edited.owner_id, c.alice.user_id, "owner unchanged");

    let res = tasks::update(
        &c.db.pool,
        &c.bob,
        &private.id,
        TaskPatch {
            title: Some("hacked".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(res, Err(AppError::NotFound)));
    assert!(matches!(
        tasks::delete(&c.db.pool, &c.bob, &private.id).await,
        Err(AppError::NotFound)
    ));

    // Only the owner may change privacy.
    let res = tasks::update(
        &c.db.pool,
        &c.bob,
        &shared.id,
        TaskPatch {
            text: Some("Shared chore @private".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(res, Err(AppError::Forbidden)), "{res:?}");
    let made_private = tasks::update(
        &c.db.pool,
        &c.alice,
        &shared.id,
        TaskPatch {
            contexts: Some(vec!["private".into()]),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(made_private.is_private);
}

#[tokio::test]
async fn update_by_text_or_fields() {
    let c = setup().await;
    let t = tasks::create(&c.db.pool, &c.alice, text("Buy milk +Groceries"))
        .await
        .unwrap();

    let t2 = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            text: Some("(B) Buy oat milk @shop due:2026-12-24".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t2.title, "Buy oat milk");
    assert_eq!(t2.priority.as_deref(), Some("B"));
    assert!(t2.projects.is_empty());
    assert_eq!(t2.contexts, ["shop"]);
    assert_eq!(t2.due_date.as_deref(), Some("2026-12-24"));
    assert_eq!(t2.created_at, t.created_at, "creation time kept");
    assert!(t2.rev > t.rev);

    let t3 = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            due_date: Some(None),
            priority: Some(None),
            start_date: Some(Some("2026-12-20".into())),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t3.due_date, None);
    assert_eq!(t3.priority, None);
    assert_eq!(t3.start_date.as_deref(), Some("2026-12-20"));

    let bad = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            due_date: Some(Some("tomorrow".into())),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(bad, Err(AppError::BadRequest(_))));
    let bad = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            priority: Some(Some("high".into())),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(bad, Err(AppError::BadRequest(_))));
}

#[tokio::test]
async fn unchanged_update_does_not_bump_rev() {
    let c = setup().await;
    let t = tasks::create(&c.db.pool, &c.alice, text("Buy milk"))
        .await
        .unwrap();
    let same = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            title: Some("Buy milk".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(same.rev, t.rev);
}

#[tokio::test]
async fn complete_and_reopen() {
    let c = setup().await;
    let t = tasks::create(&c.db.pool, &c.alice, text("Pay rent"))
        .await
        .unwrap();
    let done = tasks::set_done(&c.db.pool, &c.bob, &t.id, true)
        .await
        .unwrap();
    assert!(done.done);
    assert!(done.completed_at.is_some());
    assert!(done.text.starts_with("x "));
    let open = tasks::set_done(&c.db.pool, &c.alice, &t.id, false)
        .await
        .unwrap();
    assert!(!open.done);
    assert_eq!(open.completed_at, None);
}

#[tokio::test]
async fn soft_delete_and_restore() {
    let c = setup().await;
    let t = tasks::create(&c.db.pool, &c.alice, text("Old task"))
        .await
        .unwrap();
    let deleted = tasks::delete(&c.db.pool, &c.alice, &t.id).await.unwrap();
    assert!(deleted.deleted_at.is_some());
    assert!(
        tasks::list(&c.db.pool, &c.alice.user_id, &TaskFilter::default())
            .await
            .unwrap()
            .is_empty()
    );
    let with_deleted = TaskFilter {
        include_deleted: true,
        ..Default::default()
    };
    assert_eq!(
        tasks::list(&c.db.pool, &c.alice.user_id, &with_deleted)
            .await
            .unwrap()
            .len(),
        1
    );
    // Editing a deleted task is not allowed until it is restored.
    let res = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            title: Some("x".into()),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(res, Err(AppError::NotFound)));

    let restored = tasks::restore(&c.db.pool, &c.alice, &t.id).await.unwrap();
    assert!(restored.deleted_at.is_none());
    assert_eq!(
        tasks::list(&c.db.pool, &c.alice.user_id, &TaskFilter::default())
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn filters() {
    let c = setup().await;
    let p = &c.db.pool;
    tasks::create(p, &c.alice, text("Milk +Groceries @shop due:2026-12-01"))
        .await
        .unwrap();
    tasks::create(
        p,
        &c.alice,
        text("Tax return +Admin due:2027-04-01 t:2027-03-01"),
    )
    .await
    .unwrap();
    let done = tasks::create(p, &c.alice, text("Bread +groceries"))
        .await
        .unwrap();
    tasks::set_done(p, &c.alice, &done.id, true).await.unwrap();

    let user = c.alice.user_id.clone();
    let titles = |f: TaskFilter| titles_of(p, user.clone(), f);
    assert_eq!(
        titles(TaskFilter {
            project: Some("GROCERIES".into()),
            ..Default::default()
        })
        .await,
        ["Bread", "Milk"]
    );
    assert_eq!(
        titles(TaskFilter {
            context: Some("shop".into()),
            ..Default::default()
        })
        .await,
        ["Milk"]
    );
    assert_eq!(
        titles(TaskFilter {
            done: Some(false),
            ..Default::default()
        })
        .await,
        ["Milk", "Tax return"]
    );
    assert_eq!(
        titles(TaskFilter {
            due_before: Some("2026-12-31".into()),
            ..Default::default()
        })
        .await,
        ["Milk"]
    );
    assert_eq!(
        titles(TaskFilter {
            due_after: Some("2027-01-01".into()),
            ..Default::default()
        })
        .await,
        ["Tax return"]
    );
    assert_eq!(
        titles(TaskFilter {
            available_on: Some("2026-12-15".into()),
            done: Some(false),
            ..Default::default()
        })
        .await,
        ["Milk"]
    );
    assert_eq!(
        titles(TaskFilter {
            query: Some("tax".into()),
            ..Default::default()
        })
        .await,
        ["Tax return"]
    );
}

#[tokio::test]
async fn list_projects_and_contexts_with_counts() {
    let c = setup().await;
    let p = &c.db.pool;
    tasks::create(p, &c.alice, text("A +Home @phone"))
        .await
        .unwrap();
    tasks::create(p, &c.alice, text("B +home")).await.unwrap();
    tasks::create(p, &c.alice, text("C +Secret @private"))
        .await
        .unwrap();

    let bob_projects = tasks::list_tags(p, &c.bob.user_id, tasks::TagKind::Project)
        .await
        .unwrap();
    assert_eq!(bob_projects, [("Home".to_string(), 2)]);
    let alice_projects = tasks::list_tags(p, &c.alice.user_id, tasks::TagKind::Project)
        .await
        .unwrap();
    assert_eq!(alice_projects.len(), 2);
    let alice_contexts = tasks::list_tags(p, &c.alice.user_id, tasks::TagKind::Context)
        .await
        .unwrap();
    assert_eq!(
        alice_contexts,
        [("phone".to_string(), 1), ("private".to_string(), 1)]
    );
}

#[tokio::test]
async fn rev_is_a_global_monotonic_counter() {
    let c = setup().await;
    let a = tasks::create(&c.db.pool, &c.alice, text("one"))
        .await
        .unwrap();
    let b = tasks::create(&c.db.pool, &c.bob, text("two"))
        .await
        .unwrap();
    let a2 = tasks::set_done(&c.db.pool, &c.alice, &a.id, true)
        .await
        .unwrap();
    assert!(a.rev < b.rev && b.rev < a2.rev);
}

async fn titles_of(pool: &sqlx::SqlitePool, user: String, f: TaskFilter) -> Vec<String> {
    let mut v: Vec<String> = tasks::list(pool, &user, &f)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn description_is_markdown_kept_outside_the_todotxt_line() {
    let c = setup().await;
    let t = tasks::create(
        &c.db.pool,
        &c.alice,
        NewTask {
            text: Some("Fix the sink +Home".into()),
            description: Some("Parts:\r\n- washer\r\n- [link](https://example.com)\n\n  ".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        t.description, "Parts:\n- washer\n- [link](https://example.com)",
        "line endings normalised, trailing blank lines trimmed"
    );
    assert!(
        !t.text.contains("washer"),
        "not part of todo.txt: {}",
        t.text
    );

    // Replacing the todo.txt line leaves the description alone.
    let t = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            text: Some("(B) Fix the kitchen sink +Home".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t.title, "Fix the kitchen sink");
    assert!(t.description.starts_with("Parts:"));

    // The text search also looks in descriptions.
    let found = tasks::list(
        &c.db.pool,
        &c.bob.user_id,
        &TaskFilter {
            query: Some("WASHER".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(found.len(), 1);

    let t = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            description: Some(String::new()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(t.description, "");

    let res = tasks::update(
        &c.db.pool,
        &c.alice,
        &t.id,
        TaskPatch {
            description: Some("x".repeat(tasks::MAX_DESCRIPTION_CHARS + 1)),
            ..Default::default()
        },
    )
    .await;
    assert!(matches!(res, Err(AppError::BadRequest(_))));
}
