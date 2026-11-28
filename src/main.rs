use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "my-todo", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run the HTTP server (web app, REST API and MCP endpoint).
    Serve {
        #[arg(long, env = "MY_TODO_LISTEN", default_value = "127.0.0.1:8080")]
        listen: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    match Cli::parse().command {
        Command::Serve { listen } => {
            let listener = tokio::net::TcpListener::bind(&listen).await?;
            tracing::info!("listening on http://{listen}");
            axum::serve(listener, my_todo::app()).await?;
        }
    }
    Ok(())
}
