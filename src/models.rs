use serde::{Deserialize, Serialize};

/// The channel a change came through. Derived server-side from the entry point
/// and credential type, never from client input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    Web,
    Api,
    Mcp,
}

impl Via {
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Web => "web",
            Via::Api => "api",
            Via::Mcp => "mcp",
        }
    }
}

/// Who is acting, and through which channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub user_id: String,
    pub via: Via,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub disabled_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct ApiToken {
    pub id: String,
    pub user_id: String,
    pub name: String,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

/// A task as exposed by the REST API, sync and MCP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Task {
    pub id: String,
    pub owner_id: String,
    pub title: String,
    /// Free-form Markdown notes (not part of the todo.txt line).
    pub description: String,
    pub priority: Option<String>,
    pub done: bool,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub projects: Vec<String>,
    pub contexts: Vec<String>,
    pub extra: std::collections::BTreeMap<String, String>,
    pub is_private: bool,
    pub updated_at: String,
    pub rev: i64,
    pub deleted_at: Option<String>,
    /// Canonical todo.txt line (derived).
    pub text: String,
}
