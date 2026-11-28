use clap::Parser;
use my_todo::{
    AppState,
    auth::session,
    cli::{self, Cli, Command},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=warn,rmcp=warn".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let pool = my_todo::db::connect(&cli.db).await?;
    match cli.command {
        Command::Serve(args) => {
            let listener = tokio::net::TcpListener::bind(&args.listen).await?;
            let state = AppState::new(pool.clone(), (&args).into());
            tokio::spawn(purge_sessions(pool));
            tracing::info!(
                "listening on http://{} (web app at /, REST API at /api, MCP at /mcp)",
                args.listen
            );
            axum::serve(listener, my_todo::app(state))
                .with_graceful_shutdown(shutdown_signal())
                .await?;
        }
        Command::User(cmd) => cli::run_user(&pool, cmd).await?,
        Command::Token(cmd) => cli::run_token(&pool, cmd).await?,
        Command::Backup { path } => cli::backup(&pool, &path).await?,
    }
    Ok(())
}

/// Deletes expired sessions at startup and then daily.
async fn purge_sessions(pool: sqlx::SqlitePool) {
    let mut interval = tokio::time::interval(std::time::Duration::from_secs(24 * 3600));
    loop {
        interval.tick().await;
        match session::purge_expired(&pool).await {
            Ok(n) if n > 0 => tracing::info!("purged {n} expired sessions"),
            Ok(_) => {}
            Err(e) => tracing::warn!("purging sessions: {e}"),
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutting down");
}
