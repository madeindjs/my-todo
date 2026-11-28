use clap::Args;

#[derive(Args, Debug, Clone)]
pub struct ServeArgs {
    /// Address to listen on.
    #[arg(long, env = "MY_TODO_LISTEN", default_value = "127.0.0.1:8080")]
    pub listen: String,

    /// Mark the session cookie `Secure` (set when served over HTTPS).
    #[arg(long, env = "MY_TODO_SECURE_COOKIES", default_value_t = false)]
    pub secure_cookies: bool,

    /// Public host name(s) the server is reached at (e.g. `todo.example.com`),
    /// comma separated. Required for the MCP endpoint behind a reverse proxy.
    #[arg(long, env = "MY_TODO_PUBLIC_HOST", value_delimiter = ',')]
    pub public_host: Vec<String>,
}

/// Runtime configuration shared by the HTTP handlers.
#[derive(Debug, Clone, Default)]
pub struct Config {
    pub secure_cookies: bool,
    pub public_hosts: Vec<String>,
}

impl From<&ServeArgs> for Config {
    fn from(a: &ServeArgs) -> Self {
        Config {
            secure_cookies: a.secure_cookies,
            public_hosts: a.public_host.clone(),
        }
    }
}
