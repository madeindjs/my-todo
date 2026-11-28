use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    auth::extract::CurrentUser,
    error::AppResult,
    models::Task,
    service::tasks::{self, NewTask, TagKind, TaskEvent, TaskFilter, TaskPatch},
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/tasks", get(list).post(create))
        .route("/api/tasks/{id}", get(show).patch(update).delete(remove))
        .route("/api/tasks/{id}/complete", post(complete))
        .route("/api/tasks/{id}/restore", post(restore))
        .route("/api/tasks/{id}/history", get(history))
        .route("/api/projects", get(projects))
        .route("/api/contexts", get(contexts))
        .route("/api/export.txt", get(export))
}

async fn list(
    State(state): State<AppState>,
    current: CurrentUser,
    Query(filter): Query<TaskFilter>,
) -> AppResult<Json<Vec<Task>>> {
    Ok(Json(
        tasks::list(&state.pool, &current.user.id, &filter).await?,
    ))
}

async fn create(
    State(state): State<AppState>,
    current: CurrentUser,
    Json(input): Json<NewTask>,
) -> AppResult<(StatusCode, Json<Task>)> {
    let task = tasks::create(&state.pool, &current.actor, input).await?;
    Ok((StatusCode::CREATED, Json(task)))
}

async fn show(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<Json<Task>> {
    Ok(Json(tasks::get(&state.pool, &current.user.id, &id).await?))
}

async fn update(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
    Json(patch): Json<TaskPatch>,
) -> AppResult<Json<Task>> {
    Ok(Json(
        tasks::update(&state.pool, &current.actor, &id, patch).await?,
    ))
}

async fn remove(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<Json<Task>> {
    Ok(Json(tasks::delete(&state.pool, &current.actor, &id).await?))
}

#[derive(Deserialize)]
struct CompleteBody {
    #[serde(default = "yes")]
    done: bool,
}

fn yes() -> bool {
    true
}

async fn complete(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
    body: Option<Json<CompleteBody>>,
) -> AppResult<Json<Task>> {
    let done = body.map(|Json(b)| b.done).unwrap_or(true);
    Ok(Json(
        tasks::set_done(&state.pool, &current.actor, &id, done).await?,
    ))
}

async fn restore(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<Json<Task>> {
    Ok(Json(
        tasks::restore(&state.pool, &current.actor, &id).await?,
    ))
}

async fn history(
    State(state): State<AppState>,
    current: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<Json<Vec<TaskEvent>>> {
    Ok(Json(
        tasks::history(&state.pool, &current.user.id, &id).await?,
    ))
}

#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TagCount {
    pub name: String,
    pub count: i64,
}

async fn tags(
    state: &AppState,
    current: &CurrentUser,
    kind: TagKind,
) -> AppResult<Json<Vec<TagCount>>> {
    let rows = tasks::list_tags(&state.pool, &current.user.id, kind).await?;
    Ok(Json(
        rows.into_iter()
            .map(|(name, count)| TagCount { name, count })
            .collect(),
    ))
}

async fn projects(
    State(state): State<AppState>,
    current: CurrentUser,
) -> AppResult<Json<Vec<TagCount>>> {
    tags(&state, &current, TagKind::Project).await
}

async fn contexts(
    State(state): State<AppState>,
    current: CurrentUser,
) -> AppResult<Json<Vec<TagCount>>> {
    tags(&state, &current, TagKind::Context).await
}

/// All visible, non-deleted tasks as a todo.txt file.
async fn export(
    State(state): State<AppState>,
    current: CurrentUser,
) -> AppResult<impl IntoResponse> {
    let all = tasks::list(&state.pool, &current.user.id, &TaskFilter::default()).await?;
    let mut body = String::new();
    for t in all {
        body.push_str(&t.text);
        body.push('\n');
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"todo.txt\"",
            ),
        ],
        body,
    ))
}
