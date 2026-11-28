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
