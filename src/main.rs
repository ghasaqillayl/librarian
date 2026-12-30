//! Entry point: start the web server by default, or delegate to the CLI when
//! a subcommand is provided.

mod cli;

use librarian::server;

#[tokio::main]
async fn main() {
    if cli::try_run().await {
        return;
    }

    if let Err(err) = server::serve(server::DEFAULT_BIND).await {
        eprintln!("server error: {err}");
        std::process::exit(1);
    }
}
