//! `tbtop-admin`: sets a Laravel for Rust app up with an admin panel.
//!
//! ```text
//! cargo install tbtop-admin --features cli
//! tbtop-admin install [--prefix /admin] [--media] [--path DIR] [--force] [APP_DIR]
//! ```
//!
//! Before `install` the app has no panel, so this is a standalone binary rather than a console
//! command. It reads and patches text only (no Laravel for Rust at run time). Resource pages
//! come later from the app itself: `cargo run -- make:tbtop-resource Article`.

mod install;
mod templates;

use std::process::ExitCode;

const USAGE: &str = "Usage: tbtop-admin install [OPTIONS] [APP_DIR]

Adds tbtop-admin to a Laravel for Rust app: the dependency, src/admin (panel, dashboard, login,
profile), the admin:user command and the service provider in src/app.rs.

Options:
  --prefix <PATH>  Where the panel is served [default: /admin]
  --media          Add the media library (SqlMediaLibrary on the public disk)
  --path <DIR>     Depend on a local tbtop-admin checkout instead of the crates.io version
  --force          Overwrite files install writes that already exist
  -h, --help       Print help
  -V, --version    Print version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("install") => match install::Options::parse(&args[1..]) {
            Ok(options) => match install::run(&options) {
                Ok(report) => {
                    print!("{report}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            },
            Err(e) => {
                eprintln!("error: {e}\n\n{USAGE}");
                ExitCode::from(2)
            }
        },
        Some("-V" | "--version") => {
            println!("tbtop-admin {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("-h" | "--help" | "help") | None => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("error: unknown command `{other}`\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
