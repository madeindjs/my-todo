use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use my_todo::static_files;
use rust_embed::RustEmbed;
use tower::ServiceExt;

#[derive(RustEmbed)]
#[folder = "tests/fixtures/static"]
struct Fixture;

async fn get(path: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    let app = static_files::router::<Fixture>();
    let res = app
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn serves_index_at_root() {
    let (status, headers, body) = get("/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("fixture-index"));
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
}

#[tokio::test]
async fn falls_back_to_index_for_spa_routes() {
    let (status, _, body) = get("/settings/tokens").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("fixture-index"));
}

#[tokio::test]
async fn serves_hashed_assets_with_immutable_cache() {
    let (status, headers, body) = get("/assets/app-abc123.js").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("console.log"));
    assert!(
        headers[header::CACHE_CONTROL]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .contains("javascript")
    );
}

#[tokio::test]
async fn service_worker_is_never_cached() {
    let (status, headers, _) = get("/sw.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
}

#[tokio::test]
async fn missing_asset_files_are_404_not_index() {
    let (status, _, _) = get("/assets/missing.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn api_and_mcp_paths_never_fall_back_to_index() {
    assert_eq!(get("/api/unknown").await.0, StatusCode::NOT_FOUND);
    assert_eq!(get("/mcp").await.0, StatusCode::NOT_FOUND);
}
