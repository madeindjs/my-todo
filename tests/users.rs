mod common;

use my_todo::{
    error::AppError,
    service::{tokens, users},
};

#[tokio::test]
async fn create_and_list_users() {
    let db = common::test_db().await;
    let alice = users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();
    assert_eq!(alice.username, "alice");
    assert_eq!(alice.display_name, "Alice");
    assert_eq!(alice.id.len(), 26, "ULID id");
    users::create(&db.pool, "bob", "Bob", "battery staple")
        .await
        .unwrap();

    let all = users::list(&db.pool).await.unwrap();
    let names: Vec<_> = all.iter().map(|u| u.username.as_str()).collect();
    assert_eq!(names, ["alice", "bob"]);
}

#[tokio::test]
async fn rejects_duplicate_usernames_case_insensitively() {
    let db = common::test_db().await;
    users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();
    let err = users::create(&db.pool, "Alice", "Alice 2", "correct horse")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::Conflict(_)), "{err:?}");
}

#[tokio::test]
async fn validates_username_and_password() {
    let db = common::test_db().await;
    for bad in ["", "has space", "x".repeat(33).as_str(), "émile"] {
        let err = users::create(&db.pool, bad, "X", "long enough")
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::BadRequest(_)), "{bad:?}: {err:?}");
    }
    let err = users::create(&db.pool, "carol", "Carol", "short")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)));
}

#[tokio::test]
async fn login_checks_password_and_disabled_flag() {
    let db = common::test_db().await;
    users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();

    assert!(
        users::verify_login(&db.pool, "alice", "correct horse")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        users::verify_login(&db.pool, "ALICE", "correct horse")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        users::verify_login(&db.pool, "alice", "wrong")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        users::verify_login(&db.pool, "nobody", "wrong")
            .await
            .unwrap()
            .is_none()
    );

    users::set_disabled(&db.pool, "alice", true).await.unwrap();
    assert!(
        users::verify_login(&db.pool, "alice", "correct horse")
            .await
            .unwrap()
            .is_none()
    );
    users::set_disabled(&db.pool, "alice", false).await.unwrap();
    assert!(
        users::verify_login(&db.pool, "alice", "correct horse")
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn reset_and_change_password() {
    let db = common::test_db().await;
    let alice = users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();

    users::set_password(&db.pool, "alice", "new password 1")
        .await
        .unwrap();
    assert!(
        users::verify_login(&db.pool, "alice", "new password 1")
            .await
            .unwrap()
            .is_some()
    );

    let err = users::change_own_password(&db.pool, &alice.id, "bad old", "new password 2")
        .await
        .unwrap_err();
    assert!(matches!(err, AppError::BadRequest(_)));
    users::change_own_password(&db.pool, &alice.id, "new password 1", "new password 2")
        .await
        .unwrap();
    assert!(
        users::verify_login(&db.pool, "alice", "new password 2")
            .await
            .unwrap()
            .is_some()
    );

    assert!(matches!(
        users::set_password(&db.pool, "nobody", "whatever123")
            .await
            .unwrap_err(),
        AppError::NotFound
    ));
}

#[tokio::test]
async fn tokens_authenticate_their_owner_until_revoked() {
    let db = common::test_db().await;
    let alice = users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();

    let (token, secret) = tokens::create(&db.pool, &alice.id, "claude laptop")
        .await
        .unwrap();
    assert!(secret.starts_with("mtd_"));
    assert_eq!(token.name, "claude laptop");
    assert!(token.last_used_at.is_none());

    let user = tokens::authenticate(&db.pool, &secret)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(user.id, alice.id);
    assert!(
        tokens::authenticate(&db.pool, "mtd_wrong")
            .await
            .unwrap()
            .is_none()
    );

    let listed = tokens::list(&db.pool, &alice.id).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        listed[0].last_used_at.is_some(),
        "last_used_at updated on use"
    );

    // A user cannot revoke someone else's token.
    let bob = users::create(&db.pool, "bob", "Bob", "battery staple")
        .await
        .unwrap();
    assert!(
        !tokens::revoke(&db.pool, Some(&bob.id), &token.id)
            .await
            .unwrap()
    );
    assert!(
        tokens::revoke(&db.pool, Some(&alice.id), &token.id)
            .await
            .unwrap()
    );
    assert!(
        tokens::authenticate(&db.pool, &secret)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn tokens_of_disabled_users_are_rejected() {
    let db = common::test_db().await;
    let alice = users::create(&db.pool, "alice", "Alice", "correct horse")
        .await
        .unwrap();
    let (_, secret) = tokens::create(&db.pool, &alice.id, "agent").await.unwrap();
    users::set_disabled(&db.pool, "alice", true).await.unwrap();
    assert!(
        tokens::authenticate(&db.pool, &secret)
            .await
            .unwrap()
            .is_none()
    );
}
