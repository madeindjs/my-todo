//! Task history: turns a before/after pair of task states into semantic events.

use serde_json::{Map, Value, json};

use crate::todotxt::PRIVATE_CONTEXT;

/// The user-editable state of a task, as compared for history and no-op detection.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskState {
    pub title: String,
    pub description: String,
    pub priority: Option<String>,
    pub done: bool,
    pub completed_at: Option<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub projects: Vec<String>,
    pub contexts: Vec<String>,
    pub extra: std::collections::BTreeMap<String, String>,
    pub deleted_at: Option<String>,
}

impl TaskState {
    pub fn is_private(&self) -> bool {
        self.contexts
            .iter()
            .any(|c| c.eq_ignore_ascii_case(PRIVATE_CONTEXT))
    }

    /// Contexts without the `@private` marker (privacy is tracked separately).
    fn plain_contexts(&self) -> Vec<String> {
        self.contexts
            .iter()
            .filter(|c| !c.eq_ignore_ascii_case(PRIVATE_CONTEXT))
            .cloned()
            .collect()
    }
}

/// An event to record: its kind and a JSON object `{field: [old, new]}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: &'static str,
    pub changes: Value,
}

fn same_tags(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// Derives one event per logical change. `created_text` is recorded on creation.
pub fn diff(old: Option<&TaskState>, new: &TaskState, created_text: &str) -> Vec<Change> {
    let Some(old) = old else {
        return vec![Change {
            kind: "created",
            changes: json!({ "text": created_text }),
        }];
    };
    let mut out = Vec::new();
    if old.title != new.title {
        out.push(Change {
            kind: "renamed",
            changes: json!({ "title": pair(&old.title, &new.title) }),
        });
    }
    if old.description != new.description {
        out.push(Change {
            kind: "description_changed",
            changes: json!({ "description": pair(&old.description, &new.description) }),
        });
    }
    if old.done != new.done {
        let kind = if new.done { "completed" } else { "reopened" };
        out.push(Change {
            kind,
            changes: json!({}),
        });
    }
    let mut dates = Map::new();
    if old.due_date != new.due_date {
        dates.insert("due_date".into(), pair(&old.due_date, &new.due_date));
    }
    if old.start_date != new.start_date {
        dates.insert("start_date".into(), pair(&old.start_date, &new.start_date));
    }
    if !dates.is_empty() {
        out.push(Change {
            kind: "dates_changed",
            changes: Value::Object(dates),
        });
    }
    if old.priority != new.priority {
        out.push(Change {
            kind: "priority_changed",
            changes: json!({ "priority": pair(&old.priority, &new.priority) }),
        });
    }
    let mut tags = Map::new();
    if !same_tags(&old.projects, &new.projects) {
        tags.insert("projects".into(), pair(&old.projects, &new.projects));
    }
    let (oc, nc) = (old.plain_contexts(), new.plain_contexts());
    if !same_tags(&oc, &nc) {
        tags.insert("contexts".into(), pair(&oc, &nc));
    }
    if !tags.is_empty() {
        out.push(Change {
            kind: "tags_changed",
            changes: Value::Object(tags),
        });
    }
    if old.is_private() != new.is_private() {
        out.push(Change {
            kind: "privacy_changed",
            changes: json!({ "is_private": [old.is_private(), new.is_private()] }),
        });
    }
    if old.extra != new.extra {
        out.push(Change {
            kind: "details_changed",
            changes: json!({ "extra": pair(&old.extra, &new.extra) }),
        });
    }
    match (&old.deleted_at, &new.deleted_at) {
        (None, Some(_)) => out.push(Change {
            kind: "deleted",
            changes: json!({}),
        }),
        (Some(_), None) => out.push(Change {
            kind: "restored",
            changes: json!({}),
        }),
        _ => {}
    }
    out
}

fn pair<T: serde::Serialize>(old: &T, new: &T) -> Value {
    json!([old, new])
}
