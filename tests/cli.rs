use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn run(db: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_my-todo"))
        .arg("--db")
        .arg(db)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn user_and_token_management() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("todo.db");

    let out = run(
        &db,
        &[
            "user",
            "add",
            "alice",
            "--display-name",
            "Alice",
            "--password-stdin",
        ],
        Some("correct horse\n"),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&out).contains("alice"));

    let out = run(
        &db,
        &["user", "add", "alice", "--password-stdin"],
        Some("correct horse\n"),
    );
    assert!(!out.status.success(), "duplicate user must fail");

    let out = run(&db, &["user", "list"], None);
    assert!(stdout(&out).contains("alice"));
    assert!(stdout(&out).contains("Alice"));

    let out = run(
        &db,
        &["user", "passwd", "alice", "--password-stdin"],
        Some("another password\n"),
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(
        &db,
        &["token", "create", "alice", "--name", "claude laptop"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let secret = stdout(&out)
        .split_whitespace()
        .find(|w| w.starts_with("mtd_"))
        .expect("token printed")
        .to_string();

    let out = run(&db, &["token", "list", "alice"], None);
    let listing = stdout(&out);
    assert!(listing.contains("claude laptop"));
    assert!(!listing.contains(&secret), "secret never shown again");
    let token_id = listing.split_whitespace().next().unwrap().to_string();

    let out = run(&db, &["token", "revoke", &token_id], None);
    assert!(out.status.success());
    assert!(!stdout(&run(&db, &["token", "list", "alice"], None)).contains("claude laptop"));

    let out = run(&db, &["user", "disable", "alice"], None);
    assert!(out.status.success());
    assert!(stdout(&run(&db, &["user", "list"], None)).contains("disabled"));
    assert!(
        run(&db, &["user", "enable", "alice"], None)
            .status
            .success()
    );

    assert!(
        !run(&db, &["user", "disable", "nobody"], None)
            .status
            .success()
    );
}

#[test]
fn backup_writes_a_copy_of_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("todo.db");
    let backup = dir.path().join("backup.db");
    run(
        &db,
        &["user", "add", "alice", "--password-stdin"],
        Some("correct horse\n"),
    );
    let out = run(&db, &["backup", backup.to_str().unwrap()], None);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout(&run(&backup, &["user", "list"], None)).contains("alice"));
}
