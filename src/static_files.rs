//! Serves the embedded Vue PWA (`web/dist`) with an SPA fallback to `index.html`.

use axum::{
    Router,
    body::Body,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

/// The production frontend bundle. In debug builds rust-embed reads the folder
/// from disk at runtime; release builds require `web/dist` to exist at compile time.
#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/web/dist"]
#[allow_missing = true]
pub struct WebDist;

/// Router serving every non-API path from the embedded files of `E`.
pub fn router<E: RustEmbed + Send + Sync + 'static>() -> Router {
    Router::new().fallback(serve::<E>)
}

async fn serve<E: RustEmbed>(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    if let Some(resp) = file_response::<E>(path) {
        return resp;
    }
    // API, MCP and asset misses must be real 404s, not the SPA shell.
    let is_reserved = path == "api"
        || path.starts_with("api/")
        || path == "mcp"
        || path.starts_with("mcp/")
        || path.starts_with("assets/");
    if is_reserved {
        return StatusCode::NOT_FOUND.into_response();
    }
    file_response::<E>("index.html").unwrap_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            "frontend not built: run `npm run build` in web/",
        )
            .into_response()
    })
}

fn file_response<E: RustEmbed>(path: &str) -> Option<Response> {
    let path = if path.is_empty() { "index.html" } else { path };
    let file = E::get(path)?;
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        // index.html, sw.js, manifest, icons: always revalidate so updates ship.
        "no-cache"
    };
    Some(
        Response::builder()
            .header(header::CONTENT_TYPE, mime.as_ref())
            .header(header::CACHE_CONTROL, cache)
            .body(Body::from(file.data.into_owned()))
            .expect("valid response"),
    )
}
