//! Tasks: CRUD, visibility and history.
//!
//! Every write goes through [`save`], which bumps the global `rev`, rewrites
//! the row and its tags, and records history events in one transaction.
//! No other module writes to `tasks`, `task_tags` or `task_events`.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sqlx::{SqliteConnection, SqlitePool};

use crate::{
    clock,
    error::{AppError, AppResult},
    models::{Actor, Task, Via},
    service::history::{self, TaskState},
    todotxt::{self, ParsedTask},
};

/// Deserialises a present-but-null field as `Some(None)` (clear) and an
/// absent field as `None` (leave unchanged).
pub fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// Input for creating a task: a todo.txt `text` line and/or structured fields
/// (structured fields override what the line says).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewTask {
    /// Client-generated ULID (offline creation). Generated if absent.
    pub id: Option<String>,
    pub text: Option<String>,
    pub title: Option<String>,
    /// Markdown notes. Not affected by `text`.
    pub description: Option<String>,
    pub priority: Option<String>,
    pub done: Option<bool>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub projects: Option<Vec<String>>,
    pub contexts: Option<Vec<String>>,
    pub extra: Option<BTreeMap<String, String>>,
}

/// Partial update. `text` re-parses the whole line; other fields then apply on top.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskPatch {
    pub text: Option<String>,
    pub title: Option<String>,
    /// Markdown notes ("" clears). Not affected by `text`.
    pub description: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub priority: Option<Option<String>>,
    pub done: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub start_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub due_date: Option<Option<String>>,
    pub projects: Option<Vec<String>>,
    pub contexts: Option<Vec<String>>,
    pub extra: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskFilter {
    pub project: Option<String>,
    pub context: Option<String>,
    pub done: Option<bool>,
    /// Due on or before this date.
    pub due_before: Option<String>,
    /// Due on or after this date.
    pub due_after: Option<String>,
    /// Started on or before this date (no start date counts as started).
    pub available_on: Option<String>,
    /// Case-insensitive substring of the title or description.
    pub query: Option<String>,
    #[serde(default)]
    pub include_deleted: bool,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    Project,
    Context,
}

impl TagKind {
    fn as_str(self) -> &'static str {
        match self {
            TagKind::Project => "project",
            TagKind::Context => "context",
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, schemars::JsonSchema)]
pub struct TaskEvent {
    pub id: String,
    pub task_id: String,
    pub actor_id: String,
    pub actor_name: String,
    pub via: Via,
    pub kind: String,
    pub changes: Value,
    pub occurred_at: String,
    pub recorded_at: String,
}

// ---------------------------------------------------------------------------
// Reading

macro_rules! select_task {
    ($tail:literal) => {
        concat!(
            "SELECT t.id, t.owner_id, t.title, t.description, t.priority, t.done, t.completed_at, t.created_at,
                    t.start_date, t.due_date, t.extra, t.is_private, t.updated_at, t.rev, t.deleted_at,
                    (SELECT json_group_array(name) FROM (SELECT name FROM task_tags
                        WHERE task_id = t.id AND kind = 'project' ORDER BY position)) AS projects,
                    (SELECT json_group_array(name) FROM (SELECT name FROM task_tags
                        WHERE task_id = t.id AND kind = 'context' ORDER BY position)) AS contexts
             FROM tasks t ",
            $tail
        )
    };
}

#[derive(sqlx::FromRow)]
struct TaskRow {
    id: String,
    owner_id: String,
    title: String,
    description: String,
    priority: Option<String>,
    done: bool,
    completed_at: Option<String>,
    created_at: String,
    start_date: Option<String>,
    due_date: Option<String>,
    extra: String,
    is_private: bool,
    updated_at: String,
    rev: i64,
    deleted_at: Option<String>,
    projects: String,
    contexts: String,
}

impl From<TaskRow> for Task {
    fn from(r: TaskRow) -> Self {
        let mut task = Task {
            id: r.id,
            owner_id: r.owner_id,
            title: r.title,
            description: r.description,
            priority: r.priority,
            done: r.done,
            completed_at: r.completed_at,
            created_at: r.created_at,
            start_date: r.start_date,
            due_date: r.due_date,
            projects: serde_json::from_str(&r.projects).unwrap_or_default(),
            contexts: serde_json::from_str(&r.contexts).unwrap_or_default(),
            extra: serde_json::from_str(&r.extra).unwrap_or_default(),
            is_private: r.is_private,
            updated_at: r.updated_at,
            rev: r.rev,
            deleted_at: r.deleted_at,
            text: String::new(),
        };
        task.text = to_todotxt(&task);
        task
    }
}

/// The canonical todo.txt line for a task.
pub fn to_todotxt(t: &Task) -> String {
    todotxt::format(&ParsedTask {
        done: t.done,
        priority: t.priority.clone(),
        completed_at: t.completed_at.as_ref().map(|d| d[..10].to_string()),
        created_at: Some(t.created_at[..10].to_string()),
        title: t.title.clone(),
        projects: t.projects.clone(),
        contexts: t.contexts.clone(),
        due_date: t.due_date.clone(),
        start_date: t.start_date.clone(),
        extra: t.extra.clone(),
    })
}

pub(crate) fn state_of(t: &Task) -> TaskState {
    TaskState {
        title: t.title.clone(),
        description: t.description.clone(),
        priority: t.priority.clone(),
        done: t.done,
        completed_at: t.completed_at.clone(),
        start_date: t.start_date.clone(),
        due_date: t.due_date.clone(),
        projects: t.projects.clone(),
        contexts: t.contexts.clone(),
        extra: t.extra.clone(),
        deleted_at: t.deleted_at.clone(),
    }
}

pub(crate) fn is_visible(t: &Task, user_id: &str) -> bool {
    !t.is_private || t.owner_id == user_id
}

/// Loads a task regardless of visibility or deletion.
pub(crate) async fn load(conn: &mut SqliteConnection, id: &str) -> AppResult<Option<Task>> {
    let row: Option<TaskRow> = sqlx::query_as(select_task!("WHERE t.id = ?"))
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(row.map(Task::from))
}

/// A task visible to `user_id` (deleted tasks included, with `deleted_at` set).
pub async fn get(pool: &SqlitePool, user_id: &str, id: &str) -> AppResult<Task> {
    let mut conn = pool.acquire().await?;
    match load(&mut conn, id).await? {
        Some(t) if is_visible(&t, user_id) => Ok(t),
        _ => Err(AppError::NotFound),
    }
}

pub async fn list(pool: &SqlitePool, user_id: &str, f: &TaskFilter) -> AppResult<Vec<Task>> {
    let rows: Vec<TaskRow> = sqlx::query_as(select_task!(
        "WHERE (t.is_private = 0 OR t.owner_id = ?1)
           AND (?2 OR t.deleted_at IS NULL)
           AND (?3 IS NULL OR t.done = ?3)
           AND (?4 IS NULL OR EXISTS (SELECT 1 FROM task_tags g
                 WHERE g.task_id = t.id AND g.kind = 'project' AND g.name = ?4))
           AND (?5 IS NULL OR EXISTS (SELECT 1 FROM task_tags g
                 WHERE g.task_id = t.id AND g.kind = 'context' AND g.name = ?5))
           AND (?6 IS NULL OR (t.due_date IS NOT NULL AND t.due_date <= ?6))
           AND (?7 IS NULL OR (t.due_date IS NOT NULL AND t.due_date >= ?7))
           AND (?8 IS NULL OR t.start_date IS NULL OR t.start_date <= ?8)
           AND (?9 IS NULL OR t.title LIKE '%' || ?9 || '%' OR t.description LIKE '%' || ?9 || '%')
         ORDER BY t.done, t.due_date IS NULL, t.due_date, t.priority IS NULL, t.priority, t.created_at
         LIMIT ?10"
    ))
    .bind(user_id)
    .bind(f.include_deleted)
    .bind(f.done)
    .bind(f.project.as_deref().map(strip_sigil))
    .bind(f.context.as_deref().map(strip_sigil))
    .bind(&f.due_before)
    .bind(&f.due_after)
    .bind(&f.available_on)
    .bind(&f.query)
    .bind(f.limit.unwrap_or(1000).clamp(1, 5000))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Task::from).collect())
}

/// Distinct project or context names on visible, non-deleted tasks, with counts.
pub async fn list_tags(
    pool: &SqlitePool,
    user_id: &str,
    kind: TagKind,
) -> AppResult<Vec<(String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT MIN(g.name), COUNT(*) FROM task_tags g JOIN tasks t ON t.id = g.task_id
         WHERE g.kind = ? AND t.deleted_at IS NULL AND (t.is_private = 0 OR t.owner_id = ?)
         GROUP BY g.name ORDER BY g.name",
    )
    .bind(kind.as_str())
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: String,
    task_id: String,
    actor_id: String,
    actor_name: String,
    via: String,
    kind: String,
    changes: String,
    occurred_at: String,
    recorded_at: String,
}

impl From<EventRow> for TaskEvent {
    fn from(r: EventRow) -> Self {
        TaskEvent {
            id: r.id,
            task_id: r.task_id,
            actor_id: r.actor_id,
            actor_name: r.actor_name,
            via: serde_json::from_value(Value::String(r.via)).unwrap_or(Via::Web),
            kind: r.kind,
            changes: serde_json::from_str(&r.changes).unwrap_or(Value::Null),
            occurred_at: r.occurred_at,
            recorded_at: r.recorded_at,
        }
    }
}

/// The change history of a task visible to `user_id`, oldest first.
pub async fn history(pool: &SqlitePool, user_id: &str, task_id: &str) -> AppResult<Vec<TaskEvent>> {
    get(pool, user_id, task_id).await?;
    let rows: Vec<EventRow> = sqlx::query_as(
        "SELECT e.id, e.task_id, e.actor_id, u.display_name AS actor_name, e.via, e.kind,
                e.changes, e.occurred_at, e.recorded_at
         FROM task_events e JOIN users u ON u.id = e.actor_id
         WHERE e.task_id = ? ORDER BY e.rowid",
    )
    .bind(task_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(TaskEvent::from).collect())
}

// ---------------------------------------------------------------------------
// Validation

fn strip_sigil(s: &str) -> &str {
    s.trim().trim_start_matches(['+', '@'])
}

fn normalize_tags(tags: &[String], what: &str) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let tag = strip_sigil(tag);
        if tag.is_empty() || tag.chars().any(char::is_whitespace) {
            return Err(AppError::BadRequest(format!(
                "invalid {what} name: {tag:?}"
            )));
        }
        if !out.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            out.push(tag.to_string());
        }
    }
    Ok(out)
}

pub const MAX_DESCRIPTION_CHARS: usize = 20_000;

/// Unix line endings, no trailing whitespace (so "" means "no description").
fn normalize_description(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_end()
        .to_string()
}

fn validate(state: &mut TaskState) -> AppResult<()> {
    state.title = state.title.split_whitespace().collect::<Vec<_>>().join(" ");
    if state.title.is_empty() {
        return Err(AppError::BadRequest("a task needs a title".into()));
    }
    state.description = normalize_description(&state.description);
    if state.description.chars().count() > MAX_DESCRIPTION_CHARS {
        return Err(AppError::BadRequest(format!(
            "description is limited to {MAX_DESCRIPTION_CHARS} characters"
        )));
    }
    if let Some(p) = &state.priority {
        let ok = p.len() == 1 && p.as_bytes()[0].is_ascii_uppercase();
        if !ok {
            return Err(AppError::BadRequest(
                "priority must be a single letter A-Z".into(),
            ));
        }
    }
    for (name, date) in [
        ("due_date", &state.due_date),
        ("start_date", &state.start_date),
    ] {
        if let Some(d) = date
            && !todotxt::is_date(d)
        {
            return Err(AppError::BadRequest(format!(
                "{name} must be a YYYY-MM-DD date"
            )));
        }
    }
    state.projects = normalize_tags(&state.projects, "project")?;
    state.contexts = normalize_tags(&state.contexts, "context")?;
    for (k, v) in &state.extra {
        let line = format!("{k}:{v}");
        let parsed = todotxt::parse(&format!("x {line}"));
        if parsed.extra.get(k) != Some(v) || matches!(k.as_str(), "due" | "t" | "pri") {
            return Err(AppError::BadRequest(format!(
                "invalid extra field {line:?}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_id(id: &str) -> AppResult<()> {
    ulid::Ulid::from_string(id)
        .map(|_| ())
        .map_err(|_| AppError::BadRequest("id must be a ULID".into()))
}

/// Applies the `done` flag, setting or clearing `completed_at`.
fn set_done_state(state: &mut TaskState, done: bool, at: &str) {
    if done && !state.done {
        state.completed_at = Some(at.to_string());
    } else if !done {
        state.completed_at = None;
    }
    state.done = done;
}

fn apply_parsed(state: &mut TaskState, p: ParsedTask, at: &str) {
    state.title = p.title;
    state.priority = p.priority;
    state.start_date = p.start_date;
    state.due_date = p.due_date;
    state.projects = p.projects;
    state.contexts = p.contexts;
    state.extra = p.extra;
    set_done_state(state, p.done, at);
}

fn apply_patch(state: &mut TaskState, patch: TaskPatch, at: &str) {
    if let Some(text) = patch.text {
        apply_parsed(state, todotxt::parse(&text), at);
    }
    if let Some(v) = patch.title {
        state.title = v;
    }
    if let Some(v) = patch.description {
        state.description = v;
    }
    if let Some(v) = patch.priority {
        state.priority = v;
    }
    if let Some(v) = patch.start_date {
        state.start_date = v;
    }
    if let Some(v) = patch.due_date {
        state.due_date = v;
    }
    if let Some(v) = patch.projects {
        state.projects = v;
    }
    if let Some(v) = patch.contexts {
        state.contexts = v;
    }
    if let Some(v) = patch.extra {
        state.extra = v;
    }
    if let Some(done) = patch.done {
        set_done_state(state, done, at);
    }
}

// ---------------------------------------------------------------------------
// Writing

/// Identity and timestamps of a write.
pub(crate) struct WriteMeta<'a> {
    pub actor: &'a Actor,
    pub id: &'a str,
    pub owner_id: &'a str,
    pub created_at: &'a str,
    /// Last-write-wins timestamp stored on the row.
    pub updated_at: &'a str,
    /// When the change happened (client time for offline edits).
    pub occurred_at: &'a str,
}

async fn bump_rev(conn: &mut SqliteConnection) -> AppResult<i64> {
    Ok(
        sqlx::query_scalar("UPDATE meta SET value = value + 1 WHERE key = 'rev' RETURNING value")
            .fetch_one(conn)
            .await?,
    )
}

/// Writes `new` for a task whose previous version is `old` (None = creation),
/// recording history. Returns the stored task; a no-op returns `old` untouched.
/// Callers have already checked visibility; privacy changes are owner-only.
pub(crate) async fn save(
    conn: &mut SqliteConnection,
    old: Option<&Task>,
    mut new: TaskState,
    meta: WriteMeta<'_>,
) -> AppResult<Task> {
    validate(&mut new)?;
    let old_state = old.map(state_of);
    if let (Some(old), Some(old_state)) = (old, &old_state)
        && *old_state == new
    {
        return Ok(old.clone());
    }
    if let Some(old_state) = &old_state
        && old_state.is_private() != new.is_private()
        && meta.actor.user_id != meta.owner_id
    {
        return Err(AppError::Forbidden);
    }

    let rev = bump_rev(conn).await?;
    let extra = serde_json::to_string(&new.extra).map_err(anyhow::Error::from)?;
    sqlx::query(
        "INSERT INTO tasks (id, owner_id, title, description, priority, done, completed_at, created_at, start_date,
                            due_date, extra, is_private, updated_at, rev, deleted_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET
            title = excluded.title, description = excluded.description, priority = excluded.priority, done = excluded.done,
            completed_at = excluded.completed_at, start_date = excluded.start_date,
            due_date = excluded.due_date, extra = excluded.extra, is_private = excluded.is_private,
            updated_at = excluded.updated_at, rev = excluded.rev, deleted_at = excluded.deleted_at",
    )
    .bind(meta.id)
    .bind(meta.owner_id)
    .bind(&new.title)
    .bind(&new.description)
    .bind(&new.priority)
    .bind(new.done)
    .bind(&new.completed_at)
    .bind(meta.created_at)
    .bind(&new.start_date)
    .bind(&new.due_date)
    .bind(&extra)
    .bind(new.is_private())
    .bind(meta.updated_at)
    .bind(rev)
    .bind(&new.deleted_at)
    .execute(&mut *conn)
    .await?;

    sqlx::query("DELETE FROM task_tags WHERE task_id = ?")
        .bind(meta.id)
        .execute(&mut *conn)
        .await?;
    for (kind, names) in [("project", &new.projects), ("context", &new.contexts)] {
        for (position, name) in names.iter().enumerate() {
            sqlx::query(
                "INSERT INTO task_tags (task_id, kind, name, position) VALUES (?, ?, ?, ?)",
            )
            .bind(meta.id)
            .bind(kind)
            .bind(name)
            .bind(position as i64)
            .execute(&mut *conn)
            .await?;
        }
    }

    let stored = load(conn, meta.id).await?.ok_or(AppError::NotFound)?;
    let recorded_at = clock::now();
    for change in history::diff(old_state.as_ref(), &new, &stored.text) {
        sqlx::query(
            "INSERT INTO task_events (id, task_id, actor_id, via, kind, changes, occurred_at, recorded_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(ulid::Ulid::generate().to_string())
        .bind(meta.id)
        .bind(&meta.actor.user_id)
        .bind(meta.actor.via.as_str())
        .bind(change.kind)
        .bind(change.changes.to_string())
        .bind(meta.occurred_at)
        .bind(&recorded_at)
        .execute(&mut *conn)
        .await?;
    }
    Ok(stored)
}

pub async fn create(pool: &SqlitePool, actor: &Actor, input: NewTask) -> AppResult<Task> {
    let now = clock::now();
    let id = match input.id {
        Some(id) => {
            validate_id(&id)?;
            id.to_uppercase()
        }
        None => ulid::Ulid::generate().to_string(),
    };
    let mut state = TaskState::default();
    if let Some(text) = input.text {
        apply_parsed(&mut state, todotxt::parse(&text), &now);
    }
    apply_patch(
        &mut state,
        TaskPatch {
            text: None,
            title: input.title,
            description: input.description,
            priority: input.priority.map(Some),
            done: input.done,
            start_date: input.start_date.map(Some),
            due_date: input.due_date.map(Some),
            projects: input.projects,
            contexts: input.contexts,
            extra: input.extra,
        },
        &now,
    );

    let mut tx = pool.begin().await?;
    if load(&mut tx, &id).await?.is_some() {
        return Err(AppError::Conflict(format!("task {id} already exists")));
    }
    let meta = WriteMeta {
        actor,
        id: &id,
        owner_id: &actor.user_id,
        created_at: &now,
        updated_at: &now,
        occurred_at: &now,
    };
    let task = save(&mut tx, None, state, meta).await?;
    tx.commit().await?;
    Ok(task)
}

/// Loads a visible, non-deleted task for modification.
async fn load_editable(conn: &mut SqliteConnection, actor: &Actor, id: &str) -> AppResult<Task> {
    match load(conn, id).await? {
        Some(t) if is_visible(&t, &actor.user_id) && t.deleted_at.is_none() => Ok(t),
        _ => Err(AppError::NotFound),
    }
}

async fn modify(
    pool: &SqlitePool,
    actor: &Actor,
    id: &str,
    allow_deleted: bool,
    change: impl FnOnce(&mut TaskState, &str),
) -> AppResult<Task> {
    let now = clock::now();
    let mut tx = pool.begin().await?;
    let old = if allow_deleted {
        match load(&mut tx, id).await? {
            Some(t) if is_visible(&t, &actor.user_id) => t,
            _ => return Err(AppError::NotFound),
        }
    } else {
        load_editable(&mut tx, actor, id).await?
    };
    let mut state = state_of(&old);
    change(&mut state, &now);
    let meta = WriteMeta {
        actor,
        id: &old.id,
        owner_id: &old.owner_id,
        created_at: &old.created_at,
        updated_at: &now,
        occurred_at: &now,
    };
    let task = save(&mut tx, Some(&old), state, meta).await?;
    tx.commit().await?;
    Ok(task)
}

pub async fn update(
    pool: &SqlitePool,
    actor: &Actor,
    id: &str,
    patch: TaskPatch,
) -> AppResult<Task> {
    modify(pool, actor, id, false, |state, now| {
        apply_patch(state, patch, now)
    })
    .await
}

pub async fn set_done(pool: &SqlitePool, actor: &Actor, id: &str, done: bool) -> AppResult<Task> {
    modify(pool, actor, id, false, |state, now| {
        set_done_state(state, done, now)
    })
    .await
}

pub async fn delete(pool: &SqlitePool, actor: &Actor, id: &str) -> AppResult<Task> {
    modify(pool, actor, id, false, |state, now| {
        state.deleted_at = Some(now.to_string())
    })
    .await
}

pub async fn restore(pool: &SqlitePool, actor: &Actor, id: &str) -> AppResult<Task> {
    modify(pool, actor, id, true, |state, _| state.deleted_at = None).await
}

/// Every task (any owner, deleted included) changed after `since`, by rev.
/// Callers must filter by visibility.
pub(crate) async fn changed_since(
    pool: &SqlitePool,
    since: i64,
    limit: i64,
) -> AppResult<Vec<Task>> {
    let rows: Vec<TaskRow> = sqlx::query_as(select_task!("WHERE t.rev > ? ORDER BY t.rev LIMIT ?"))
        .bind(since)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(Task::from).collect())
}
