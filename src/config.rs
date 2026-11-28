use clap::Args;

#[derive(Args, Debug, Clone)]
pub struct ServeArgs {
    /// Address to listen on.
    #[arg(long, env = "MY_TODO_LISTEN", default_value = "127.0.0.1:8080")]
    pub listen: String,
}
