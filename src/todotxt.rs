//! todo.txt line parser and serialiser.
//!
//! Format: `[x [completed]] [(P)] [created] title +project @context key:value`.
//! `due:` is the due date and `t:` the start ("threshold") date. A port of this
//! module lives in `web/src/lib/todotxt.ts`; both are tested against
//! `tests/fixtures/todotxt_cases.json`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The context that makes a task private to its owner.
pub const PRIVATE_CONTEXT: &str = "private";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedTask {
    pub done: bool,
    pub priority: Option<String>,
    pub completed_at: Option<String>,
    pub created_at: Option<String>,
    pub title: String,
    pub projects: Vec<String>,
    pub contexts: Vec<String>,
    pub due_date: Option<String>,
    pub start_date: Option<String>,
    pub extra: BTreeMap<String, String>,
}

impl ParsedTask {
    pub fn is_private(&self) -> bool {
        self.contexts
            .iter()
            .any(|c| c.eq_ignore_ascii_case(PRIVATE_CONTEXT))
    }
}

/// Returns true for a real calendar date written as `YYYY-MM-DD`.
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = &s[r];
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let Ok(month) = time::Month::try_from(m as u8) else {
        return false;
    };
    d >= 1 && d <= u32::from(month.length(y as i32))
}

fn priority_token(s: &str) -> Option<String> {
    let b = s.as_bytes();
    (b.len() == 3 && b[0] == b'(' && b[2] == b')' && b[1].is_ascii_uppercase())
        .then(|| (b[1] as char).to_string())
}

fn key_value(token: &str) -> Option<(&str, &str)> {
    let (key, value) = token.split_once(':')?;
    let mut chars = key.chars();
    let key_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    (key_ok && !value.is_empty() && !value.starts_with('/')).then_some((key, value))
}

fn push_unique(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|v| v.eq_ignore_ascii_case(value)) {
        list.push(value.to_string());
    }
}

pub fn parse(line: &str) -> ParsedTask {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let mut task = ParsedTask::default();
    let mut i = 0;

    if tokens.first() == Some(&"x") {
        task.done = true;
        i += 1;
        if tokens.get(i).is_some_and(|t| is_date(t)) {
            task.completed_at = Some(tokens[i].to_string());
            i += 1;
            if tokens.get(i).is_some_and(|t| is_date(t)) {
                task.created_at = Some(tokens[i].to_string());
                i += 1;
            }
        }
    } else {
        if let Some(p) = tokens.first().and_then(|t| priority_token(t)) {
            task.priority = Some(p);
            i += 1;
        }
        if tokens.get(i).is_some_and(|t| is_date(t)) {
            task.created_at = Some(tokens[i].to_string());
            i += 1;
        }
    }

    let mut words = Vec::new();
    for &token in &tokens[i..] {
        if let Some(p) = token.strip_prefix('+').filter(|p| !p.is_empty()) {
            push_unique(&mut task.projects, p);
        } else if let Some(c) = token.strip_prefix('@').filter(|c| !c.is_empty()) {
            push_unique(&mut task.contexts, c);
        } else if let Some((key, value)) = key_value(token) {
            match key {
                "due" if is_date(value) => task.due_date = Some(value.to_string()),
                "t" if is_date(value) => task.start_date = Some(value.to_string()),
                "pri"
                    if task.priority.is_none()
                        && priority_token(&format!("({value})")).is_some() =>
                {
                    task.priority = Some(value.to_string())
                }
                "due" | "t" | "pri" => words.push(token),
                _ => {
                    task.extra.insert(key.to_string(), value.to_string());
                }
            }
        } else {
            words.push(token);
        }
    }
    task.title = words.join(" ");
    task
}

pub fn format(task: &ParsedTask) -> String {
    let mut parts: Vec<String> = Vec::new();
    if task.done {
        parts.push("x".into());
        parts.extend(task.completed_at.clone());
    } else if let Some(p) = &task.priority {
        parts.push(format!("({p})"));
    }
    parts.extend(task.created_at.clone());
    if !task.title.is_empty() {
        parts.push(task.title.clone());
    }
    parts.extend(task.projects.iter().map(|p| format!("+{p}")));
    parts.extend(task.contexts.iter().map(|c| format!("@{c}")));
    if let Some(d) = &task.due_date {
        parts.push(format!("due:{d}"));
    }
    if let Some(d) = &task.start_date {
        parts.push(format!("t:{d}"));
    }
    parts.extend(task.extra.iter().map(|(k, v)| format!("{k}:{v}")));
    if task.done
        && let Some(p) = &task.priority
    {
        parts.push(format!("pri:{p}"));
    }
    parts.join(" ")
}
