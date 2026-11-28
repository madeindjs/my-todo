use my_todo::db;

#[tokio::test]
async fn connect_creates_schema_with_wal_and_foreign_keys() {
    let dir = tempfile::tempdir().unwrap();
    let pool = db::connect(&dir.path().join("todo.db")).await.unwrap();

    let tables: Vec<String> =
        sqlx::query_scalar("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .fetch_all(&pool)
            .await
            .unwrap();
    for t in [
        "api_tokens",
        "meta",
        "sessions",
        "task_events",
        "task_tags",
        "tasks",
        "users",
    ] {
        assert!(
            tables.contains(&t.to_string()),
            "missing table {t}: {tables:?}"
        );
    }

    let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(journal, "wal");
    let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(fk, 1);
    let rev: i64 = sqlx::query_scalar("SELECT value FROM meta WHERE key = 'rev'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rev, 0);
}

#[tokio::test]
async fn connect_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("todo.db");
    db::connect(&path).await.unwrap().close().await;
    db::connect(&path).await.unwrap();
}
