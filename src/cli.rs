//! Command-line interface. Accounts and tokens are managed here, on the server.

use std::{io::BufRead, path::PathBuf};

use anyhow::Context;
use clap::{Parser, Subcommand};
use sqlx::SqlitePool;

use crate::service::{tokens, users};

#[derive(Parser)]
#[command(
    name = "my-todo",
    version,
    about = "Family todo app with an MCP server"
)]
pub struct Cli {
    /// Path to the SQLite database (created if missing).
    #[arg(long, global = true, env = "MY_TODO_DB", default_value = "my-todo.db")]
    pub db: PathBuf,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the HTTP server (web app, REST API and MCP endpoint).
    Serve(crate::config::ServeArgs),
    /// Manage user accounts.
    #[command(subcommand)]
    User(UserCommand),
    /// Manage personal API tokens (used by agents over MCP or the REST API).
    #[command(subcommand)]
    Token(TokenCommand),
    /// Write a consistent copy of the database to PATH (safe while serving).
    Backup { path: PathBuf },
}

#[derive(Subcommand)]
pub enum UserCommand {
    /// Create an account.
    Add {
        username: String,
        #[arg(long, default_value = "")]
        display_name: String,
        /// Read the password from the first line of stdin instead of prompting.
        #[arg(long)]
        password_stdin: bool,
    },
    /// List accounts.
    List,
    /// Reset a password (also ends the user's sessions).
    Passwd {
        username: String,
        #[arg(long)]
        password_stdin: bool,
    },
    /// Disable an account (history is kept).
    Disable { username: String },
    /// Re-enable an account.
    Enable { username: String },
}

#[derive(Subcommand)]
pub enum TokenCommand {
    /// Create a token for USERNAME and print it once.
    Create {
        username: String,
        #[arg(long)]
        name: String,
    },
    /// List a user's tokens.
    List { username: String },
    /// Revoke a token by id.
    Revoke { id: String },
}

fn read_password(from_stdin: bool) -> anyhow::Result<String> {
    if from_stdin {
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line)?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_string());
    }
    let first = rpassword::prompt_password("Password: ")?;
    let second = rpassword::prompt_password("Repeat password: ")?;
    anyhow::ensure!(first == second, "passwords do not match");
    Ok(first)
}

async fn user_id(pool: &SqlitePool, username: &str) -> anyhow::Result<String> {
    sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(username)
        .fetch_optional(pool)
        .await?
        .with_context(|| format!("no user named '{username}'"))
}

pub async fn run_user(pool: &SqlitePool, cmd: UserCommand) -> anyhow::Result<()> {
    match cmd {
        UserCommand::Add {
            username,
            display_name,
            password_stdin,
        } => {
            let password = read_password(password_stdin)?;
            let user = users::create(pool, &username, &display_name, &password).await?;
            println!("created user {} ({})", user.username, user.display_name);
        }
        UserCommand::List => {
            for u in users::list(pool).await? {
                let status = if u.disabled_at.is_some() {
                    "disabled"
                } else {
                    "active"
                };
                println!(
                    "{}\t{}\t{}\t{}",
                    u.username, u.display_name, status, u.created_at
                );
            }
        }
        UserCommand::Passwd {
            username,
            password_stdin,
        } => {
            let password = read_password(password_stdin)?;
            users::set_password(pool, &username, &password)
                .await
                .with_context(|| format!("resetting password of '{username}'"))?;
            println!("password updated for {username}");
        }
        UserCommand::Disable { username } => {
            users::set_disabled(pool, &username, true)
                .await
                .with_context(|| format!("disabling '{username}'"))?;
            println!("disabled {username}");
        }
        UserCommand::Enable { username } => {
            users::set_disabled(pool, &username, false)
                .await
                .with_context(|| format!("enabling '{username}'"))?;
            println!("enabled {username}");
        }
    }
    Ok(())
}

pub async fn run_token(pool: &SqlitePool, cmd: TokenCommand) -> anyhow::Result<()> {
    match cmd {
        TokenCommand::Create { username, name } => {
            let id = user_id(pool, &username).await?;
            let (token, secret) = tokens::create(pool, &id, &name).await?;
            println!(
                "token '{}' created for {username} (id {})",
                token.name, token.id
            );
            println!("{secret}");
            eprintln!("store it now: it will not be shown again");
        }
        TokenCommand::List { username } => {
            let id = user_id(pool, &username).await?;
            for t in tokens::list(pool, &id).await? {
                let used = t.last_used_at.as_deref().unwrap_or("never used");
                println!("{}\t{}\t{}\t{}", t.id, t.name, t.created_at, used);
            }
        }
        TokenCommand::Revoke { id } => {
            anyhow::ensure!(
                tokens::revoke(pool, None, &id).await?,
                "no token with id {id}"
            );
            println!("revoked {id}");
        }
    }
    Ok(())
}

pub async fn backup(pool: &SqlitePool, path: &std::path::Path) -> anyhow::Result<()> {
    anyhow::ensure!(!path.exists(), "{} already exists", path.display());
    sqlx::query("VACUUM INTO ?")
        .bind(path.to_string_lossy().into_owned())
        .execute(pool)
        .await?;
    println!("backup written to {}", path.display());
    Ok(())
}
