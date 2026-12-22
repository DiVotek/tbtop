use std::process::ExitCode;

/// Serves the application, or runs a console command (`migrate`, `db:seed`, `key:generate`).
fn main() -> ExitCode {
    app::configure().run()
}
