//! ThreeTerm: a personal terminal.

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("3term {VERSION}");
        return;
    }

    // Logs go to stderr so stdout only carries what the user asked for.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();

    tracing::info!(version = VERSION, "starting ThreeTerm");
}
