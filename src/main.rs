use clap::Parser;
use my_todo::cli::{self, Cli, Command};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let pool = my_todo::db::connect(&cli.db).await?;
    match cli.command {
        Command::Serve(args) => {
            let listener = tokio::net::TcpListener::bind(&args.listen).await?;
            tracing::info!("listening on http://{}", args.listen);
            let state = my_todo::AppState::new(pool, (&args).into());
            axum::serve(listener, my_todo::app(state)).await?;
        }
        Command::User(cmd) => cli::run_user(&pool, cmd).await?,
        Command::Token(cmd) => cli::run_token(&pool, cmd).await?,
        Command::Backup { path } => cli::backup(&pool, &path).await?,
    }
    Ok(())
}
