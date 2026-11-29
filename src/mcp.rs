//! MCP server (Streamable HTTP at `/mcp`). An agent authenticates with its
//! user's personal API token and acts as that user; changes are recorded in
//! history with `via = mcp`.

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use rmcp::{
    Json, ServerHandler,
    handler::server::{router::tool::ToolRouter, tool::Extension, wrapper::Parameters},
    model::{Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    api::tasks::TagCount,
    auth::extract::CurrentUser,
    error::AppError,
    models::{Actor, Task, User, Via},
    service::{
        tasks::{self, NewTask, TagKind, TaskEvent, TaskFilter, TaskPatch},
        tokens,
    },
};

const INSTRUCTIONS: &str = "\
A shared family todo list. You act on behalf of the user who owns your token.
Tasks use todo.txt syntax: `(A) 2026-11-28 Buy milk +Groceries @shop due:2026-12-01 t:2026-11-30`
- `(A)`..`(Z)` priority, `+Project`, `@context`
- `due:YYYY-MM-DD` due date, `t:YYYY-MM-DD` start date (hidden from 'available' lists until then)
- the `@private` context makes a task visible to its owner only; every other task is shared with the household.
A task can also have a `description`: free-form Markdown notes kept outside the todo.txt line.
Everything you change is recorded in the task history as done by the user via MCP.";

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ListTasksParams {
    /// Only tasks with this +project (case-insensitive, without the '+').
    pub project: Option<String>,
    /// Only tasks with this @context (case-insensitive, without the '@').
    pub context: Option<String>,
    /// true = completed only, false = open only. Omit for both.
    pub done: Option<bool>,
    /// Due on or before this date (YYYY-MM-DD).
    pub due_before: Option<String>,
    /// Due on or after this date (YYYY-MM-DD).
    pub due_after: Option<String>,
    /// Only tasks already started on this date (YYYY-MM-DD): start date unset or <= it.
    pub available_on: Option<String>,
    /// Case-insensitive text search in titles and descriptions.
    pub query: Option<String>,
    /// Maximum number of tasks (default 200).
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IdParams {
    /// The task id.
    pub id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AddTaskParams {
    /// The task as a todo.txt line, e.g. `Call plumber +Home @phone due:2026-12-01`.
    /// Add `@private` to hide it from the rest of the household.
    pub text: String,
    /// Optional longer notes, in Markdown (links, lists, checklists...).
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateTaskParams {
    /// The task id.
    pub id: String,
    /// Replace the whole task with this todo.txt line (other fields then apply on top).
    pub text: Option<String>,
    pub title: Option<String>,
    /// Markdown notes; replaces the whole description. "" clears it.
    pub description: Option<String>,
    /// A-Z, or "" to clear.
    pub priority: Option<String>,
    pub done: Option<bool>,
    /// YYYY-MM-DD, or "" to clear.
    pub due_date: Option<String>,
    /// YYYY-MM-DD, or "" to clear.
    pub start_date: Option<String>,
    /// Replaces all projects (names without '+').
    pub projects: Option<Vec<String>>,
    /// Replaces all contexts (names without '@'); include "private" to keep it private.
    pub contexts: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CompleteParams {
    /// The task id.
    pub id: String,
    /// false re-opens the task. Defaults to true.
    pub done: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskList {
    pub tasks: Vec<Task>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProjectList {
    pub projects: Vec<TagCount>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ContextList {
    pub contexts: Vec<TagCount>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct History {
    pub events: Vec<TaskEvent>,
}

type ToolResult<T> = Result<Json<T>, String>;

fn clearable(v: Option<String>) -> Option<Option<String>> {
    v.map(|s| if s.trim().is_empty() { None } else { Some(s) })
}

fn tool_error(e: AppError) -> String {
    match e {
        AppError::NotFound => "task not found".into(),
        AppError::Forbidden => {
            "not allowed: only the owner can make a task private or shared".into()
        }
        AppError::Internal(e) => {
            tracing::error!("mcp tool: {e:#}");
            "internal error".into()
        }
        other => other.to_string(),
    }
}

fn current(parts: &Parts) -> Result<&CurrentUser, String> {
    parts
        .extensions
        .get::<CurrentUser>()
        .ok_or_else(|| "unauthenticated".to_string())
}

#[derive(Clone)]
pub struct TodoMcp {
    state: AppState,
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl TodoMcp {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        description = "List tasks visible to the user (shared tasks and their own private ones), open first, by due date then priority."
    )]
    async fn list_tasks(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<ListTasksParams>,
    ) -> ToolResult<TaskList> {
        let user = current(&parts)?;
        let filter = TaskFilter {
            project: p.project,
            context: p.context,
            done: p.done,
            due_before: p.due_before,
            due_after: p.due_after,
            available_on: p.available_on,
            query: p.query,
            include_deleted: false,
            limit: Some(p.limit.unwrap_or(200)),
        };
        let tasks = tasks::list(&self.state.pool, &user.user.id, &filter)
            .await
            .map_err(tool_error)?;
        Ok(Json(TaskList { tasks }))
    }

    #[tool(description = "Get one task by id.")]
    async fn get_task(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<IdParams>,
    ) -> ToolResult<Task> {
        let user = current(&parts)?;
        Ok(Json(
            tasks::get(&self.state.pool, &user.user.id, &p.id)
                .await
                .map_err(tool_error)?,
        ))
    }

    #[tool(
        description = "Create a task from a todo.txt line. It is owned by the user and shared unless it has @private."
    )]
    async fn add_task(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<AddTaskParams>,
    ) -> ToolResult<Task> {
        let user = current(&parts)?;
        let input = NewTask {
            text: Some(p.text),
            description: p.description,
            ..Default::default()
        };
        Ok(Json(
            tasks::create(&self.state.pool, &user.actor, input)
                .await
                .map_err(tool_error)?,
        ))
    }

    #[tool(
        description = "Update a task: either replace it with a todo.txt line (`text`) or change individual fields."
    )]
    async fn update_task(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<UpdateTaskParams>,
    ) -> ToolResult<Task> {
        let user = current(&parts)?;
        let patch = TaskPatch {
            text: p.text,
            title: p.title,
            description: p.description,
            priority: clearable(p.priority),
            done: p.done,
            start_date: clearable(p.start_date),
            due_date: clearable(p.due_date),
            projects: p.projects,
            contexts: p.contexts,
            extra: None,
        };
        Ok(Json(
            tasks::update(&self.state.pool, &user.actor, &p.id, patch)
                .await
                .map_err(tool_error)?,
        ))
    }

    #[tool(description = "Mark a task as done (or re-open it with done=false).")]
    async fn complete_task(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<CompleteParams>,
    ) -> ToolResult<Task> {
        let user = current(&parts)?;
        let done = p.done.unwrap_or(true);
        Ok(Json(
            tasks::set_done(&self.state.pool, &user.actor, &p.id, done)
                .await
                .map_err(tool_error)?,
        ))
    }

    #[tool(description = "Delete a task (it can be restored from the web app; history is kept).")]
    async fn delete_task(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<IdParams>,
    ) -> ToolResult<Task> {
        let user = current(&parts)?;
        Ok(Json(
            tasks::delete(&self.state.pool, &user.actor, &p.id)
                .await
                .map_err(tool_error)?,
        ))
    }

    #[tool(description = "List the +projects in use, with the number of tasks in each.")]
    async fn list_projects(&self, Extension(parts): Extension<Parts>) -> ToolResult<ProjectList> {
        let user = current(&parts)?;
        let rows = tasks::list_tags(&self.state.pool, &user.user.id, TagKind::Project)
            .await
            .map_err(tool_error)?;
        Ok(Json(ProjectList {
            projects: rows
                .into_iter()
                .map(|(name, count)| TagCount { name, count })
                .collect(),
        }))
    }

    #[tool(description = "List the @contexts in use, with the number of tasks in each.")]
    async fn list_contexts(&self, Extension(parts): Extension<Parts>) -> ToolResult<ContextList> {
        let user = current(&parts)?;
        let rows = tasks::list_tags(&self.state.pool, &user.user.id, TagKind::Context)
            .await
            .map_err(tool_error)?;
        Ok(Json(ContextList {
            contexts: rows
                .into_iter()
                .map(|(name, count)| TagCount { name, count })
                .collect(),
        }))
    }

    #[tool(
        description = "Get the change history of a task: who changed what, when, and whether via the web app, the API or MCP."
    )]
    async fn get_task_history(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(p): Parameters<IdParams>,
    ) -> ToolResult<History> {
        let user = current(&parts)?;
        let events = tasks::history(&self.state.pool, &user.user.id, &p.id)
            .await
            .map_err(tool_error)?;
        Ok(Json(History { events }))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for TodoMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("my-todo", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// Bearer-token authentication for `/mcp` (no cookies: agents only).
async fn authenticate(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim)
        .map(str::to_owned);
    let user: Option<User> = match token {
        Some(t) => match tokens::authenticate(&state.pool, &t).await {
            Ok(u) => u,
            Err(e) => return e.into_response(),
        },
        None => None,
    };
    let Some(user) = user else {
        let mut res =
            (StatusCode::UNAUTHORIZED, "a personal API token is required").into_response();
        res.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return res;
    };
    let actor = Actor {
        user_id: user.id.clone(),
        via: Via::Mcp,
    };
    req.extensions_mut().insert(CurrentUser { user, actor });
    next.run(req).await
}

pub fn router(state: AppState) -> Router {
    let mut hosts: Vec<String> = vec!["localhost".into(), "127.0.0.1".into(), "::1".into()];
    hosts.extend(state.config.public_hosts.iter().cloned());
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_sse_keep_alive(None)
        .with_allowed_hosts(hosts);
    let service_state = state.clone();
    let service = StreamableHttpService::new(
        move || Ok(TodoMcp::new(service_state.clone())),
        std::sync::Arc::new(NeverSessionManager::default()),
        config,
    );
    Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn_with_state(state, authenticate))
}
