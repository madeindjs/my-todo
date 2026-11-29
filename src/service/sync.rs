//! Offline sync: clients push queued operations (last-write-wins per task on
//! `updated_at`) and pull every change since their cursor (the global `rev`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    clock,
    error::{AppError, AppResult},
    models::{Actor, Task},
    service::{
        history::TaskState,
        tasks::{self, WriteMeta},
    },
};

/// Future client timestamps are clamped to now + this, so a device with a
/// clock in the future cannot win every conflict forever.
const MAX_CLOCK_SKEW: time::Duration = time::Duration::minutes(1);
const MAX_PULL: i64 = 500;

/// The full client-side state of a task, sent on every upsert.
#[derive(Debug, Clone, Deserialize)]
pub struct SyncTask {
    pub id: String,
    pub title: String,
    /// Absent (clients predating descriptions) keeps the stored description.
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub done: bool,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub contexts: Vec<String>,
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Op {
    Upsert {
        op_id: String,
        task: Box<SyncTask>,
        updated_at: String,
    },
    Delete {
        op_id: String,
        task_id: String,
        updated_at: String,
    },
}

impl Op {
    fn op_id(&self) -> &str {
        match self {
            Op::Upsert { op_id, .. } | Op::Delete { op_id, .. } => op_id,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OpStatus {
    Applied,
    Rejected,
}

#[derive(Debug, Clone, Serialize)]
pub struct OpResult {
    pub op_id: String,
    pub status: OpStatus,
    /// `stale`, `forbidden`, `invalid` or `not_found` when rejected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The task as stored on the server after the op (absent if not visible).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<Task>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PullPage {
    pub tasks: Vec<Task>,
    /// Ids to drop locally: deleted, or no longer visible to this user.
    pub removed: Vec<String>,
    pub cursor: i64,
    pub more: bool,
}

/// Normalises a client timestamp and clamps it to now + skew.
fn client_time(s: &str) -> Option<String> {
    let t = clock::parse(s)?;
    let max = time::OffsetDateTime::now_utc() + MAX_CLOCK_SKEW;
    Some(clock::format(t.min(max)))
}

fn rejected(
    op_id: &str,
    reason: &'static str,
    message: Option<String>,
    task: Option<Task>,
) -> OpResult {
    OpResult {
        op_id: op_id.to_string(),
        status: OpStatus::Rejected,
        reason: Some(reason),
        message,
        task,
    }
}

pub async fn push(pool: &SqlitePool, actor: &Actor, ops: Vec<Op>) -> AppResult<Vec<OpResult>> {
    let mut results = Vec::with_capacity(ops.len());
    for op in ops {
        results.push(apply(pool, actor, op).await?);
    }
    Ok(results)
}

async fn apply(pool: &SqlitePool, actor: &Actor, op: Op) -> AppResult<OpResult> {
    let op_id = op.op_id().to_string();
    let (task_id, updated_at) = match &op {
        Op::Upsert {
            task, updated_at, ..
        } => (task.id.to_uppercase(), updated_at),
        Op::Delete {
            task_id,
            updated_at,
            ..
        } => (task_id.to_uppercase(), updated_at),
    };
    let Some(updated_at) = client_time(updated_at) else {
        return Ok(rejected(
            &op_id,
            "invalid",
            Some("updated_at must be RFC 3339".into()),
            None,
        ));
    };
    if let Err(AppError::BadRequest(m)) = tasks::validate_id(&task_id) {
        return Ok(rejected(&op_id, "invalid", Some(m), None));
    }

    let mut tx = pool.begin().await?;
    let old = tasks::load(&mut tx, &task_id).await?;
    if let Some(old) = &old {
        if !tasks::is_visible(old, &actor.user_id) {
            return Ok(rejected(&op_id, "not_found", None, None));
        }
        if old.updated_at > updated_at {
            return Ok(rejected(&op_id, "stale", None, Some(old.clone())));
        }
    }

    let new_state = match (&op, &old) {
        (Op::Delete { .. }, None) => {
            // Never reached the server: nothing to delete.
            return Ok(OpResult {
                op_id,
                status: OpStatus::Applied,
                reason: None,
                message: None,
                task: None,
            });
        }
        (Op::Delete { .. }, Some(old)) => TaskState {
            deleted_at: Some(old.deleted_at.clone().unwrap_or_else(|| updated_at.clone())),
            ..tasks::state_of(old)
        },
        (Op::Upsert { task, .. }, _) => {
            let completed_at = if task.done {
                Some(
                    task.completed_at
                        .as_deref()
                        .and_then(client_time)
                        .unwrap_or_else(|| updated_at.clone()),
                )
            } else {
                None
            };
            TaskState {
                title: task.title.clone(),
                description: task
                    .description
                    .clone()
                    .or_else(|| old.as_ref().map(|o| o.description.clone()))
                    .unwrap_or_default(),
                priority: task.priority.clone(),
                done: task.done,
                completed_at,
                start_date: task.start_date.clone(),
                due_date: task.due_date.clone(),
                projects: task.projects.clone(),
                contexts: task.contexts.clone(),
                extra: task.extra.clone(),
                deleted_at: None,
            }
        }
    };

    let created_at = match (&old, &op) {
        (Some(old), _) => old.created_at.clone(),
        (None, Op::Upsert { task, .. }) => task
            .created_at
            .as_deref()
            .and_then(client_time)
            .unwrap_or_else(|| updated_at.clone()),
        (None, Op::Delete { .. }) => unreachable!("handled above"),
    };
    let owner_id = old
        .as_ref()
        .map_or(actor.user_id.clone(), |o| o.owner_id.clone());
    let meta = WriteMeta {
        actor,
        id: &task_id,
        owner_id: &owner_id,
        created_at: &created_at,
        updated_at: &updated_at,
        occurred_at: &updated_at,
    };
    match tasks::save(&mut tx, old.as_ref(), new_state, meta).await {
        Ok(task) => {
            tx.commit().await?;
            Ok(OpResult {
                op_id,
                status: OpStatus::Applied,
                reason: None,
                message: None,
                task: Some(task),
            })
        }
        Err(AppError::BadRequest(m)) => Ok(rejected(&op_id, "invalid", Some(m), old)),
        Err(AppError::Forbidden) => Ok(rejected(&op_id, "forbidden", None, old)),
        Err(e) => Err(e),
    }
}

pub async fn pull(
    pool: &SqlitePool,
    user_id: &str,
    since: i64,
    limit: Option<i64>,
) -> AppResult<PullPage> {
    let limit = limit.unwrap_or(MAX_PULL).clamp(1, MAX_PULL);
    let changed = tasks::changed_since(pool, since, limit).await?;
    let more = changed.len() as i64 == limit;
    let cursor = changed.last().map_or(since, |t| t.rev);
    let (mut tasks, mut removed) = (Vec::new(), Vec::new());
    for t in changed {
        if tasks::is_visible(&t, user_id) && t.deleted_at.is_none() {
            tasks.push(t);
        } else if since > 0 {
            // A first sync has nothing to remove.
            removed.push(t.id);
        }
    }
    Ok(PullPage {
        tasks,
        removed,
        cursor,
        more,
    })
}
