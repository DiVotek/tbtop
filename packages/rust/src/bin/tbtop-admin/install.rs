//! `tbtop-admin install`: the files it writes and the lines it adds to the skeleton's own.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::templates;

#[derive(Debug, Default)]
pub struct Options {
    pub dir: PathBuf,
    pub prefix: String,
    pub media: bool,
    pub path: Option<String>,
    pub force: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self {
            dir: PathBuf::from("."),
            prefix: "/admin".into(),
            ..Self::default()
        };
        let mut dir = None;
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
                _ => (arg.as_str(), None),
            };
            let mut value = |name: &str| {
                inline
                    .clone()
                    .or_else(|| args.next().cloned())
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match flag {
                "--prefix" => options.prefix = value("--prefix")?,
                "--path" => options.path = Some(value("--path")?),
                "--media" => options.media = true,
                "--force" => options.force = true,
                flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
                _ if dir.is_none() => dir = Some(PathBuf::from(arg)),
                _ => return Err(format!("unexpected argument `{arg}`")),
            }
        }
        options.dir = dir.unwrap_or(options.dir);
        options.prefix = normalize_prefix(&options.prefix)?;
        Ok(options)
    }
}

fn normalize_prefix(prefix: &str) -> Result<String, String> {
    let trimmed = prefix.trim().trim_end_matches('/');
    let prefix = format!("/{}", trimmed.trim_start_matches('/'));
    let valid = prefix.len() > 1
        && prefix[1..].split('/').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
        });
    if valid {
        Ok(prefix)
    } else {
        Err(format!("--prefix `{prefix}` is not a URL path like /admin"))
    }
}

/// What happened to one file.
enum Outcome {
    Written,
    Kept,
    Changed,
    Unchanged,
    Skipped(String),
}

pub fn run(options: &Options) -> Result<String, String> {
    let dir = &options.dir;
    if !dir.join("Cargo.toml").is_file() || !dir.join("src/app.rs").is_file() {
        return Err(format!(
            "{} is not a Laravel for Rust app (no Cargo.toml and src/app.rs)",
            dir.display()
        ));
    }
    let mut report = Vec::new();
    let mut note = |path: &str, outcome: Outcome| report.push((path.to_string(), outcome));

    note(
        "Cargo.toml",
        patch(dir, "Cargo.toml", |src| add_dependency(src, options))?,
    );

    let panel = panel_source(options);
    note(
        "src/admin/mod.rs",
        write(dir, "src/admin/mod.rs", &panel, options.force)?,
    );
    note(
        "src/admin/dashboard.rs",
        write(
            dir,
            "src/admin/dashboard.rs",
            templates::DASHBOARD,
            options.force,
        )?,
    );
    note(
        "src/admin/profile.rs",
        write(
            dir,
            "src/admin/profile.rs",
            templates::PROFILE,
            options.force,
        )?,
    );
    let command = templates::ADMIN_USER.replace("{{prefix}}", &options.prefix);
    note(
        "src/console/admin_user.rs",
        write(dir, "src/console/admin_user.rs", &command, options.force)?,
    );

    note(
        "src/lib.rs",
        patch(dir, "src/lib.rs", |src| add_module(src, "pub mod admin;"))?,
    );
    note(
        "src/console/mod.rs",
        if dir.join("src/console/mod.rs").is_file() {
            patch(dir, "src/console/mod.rs", |src| {
                add_module(src, "mod admin_user;")
            })?
        } else {
            fs::write(dir.join("src/console/mod.rs"), "mod admin_user;\n").map_err(io)?;
            Outcome::Written
        },
    );
    note("src/app.rs", patch(dir, "src/app.rs", add_provider)?);

    Ok(summary(dir, &options.prefix, &report))
}

/// `src/admin/mod.rs`: the panel template with the media library when asked for.
fn panel_source(options: &Options) -> String {
    templates::PANEL
        .replace(
            "{{media_use}}",
            if options.media {
                templates::MEDIA_USE
            } else {
                ""
            },
        )
        .replace(
            "{{media}}",
            if options.media { templates::MEDIA } else { "" },
        )
        .replace("{{prefix}}", &options.prefix)
}

/// The report `run` prints: one line per file, a warning without a user model, next steps.
fn summary(dir: &Path, prefix: &str, report: &[(String, Outcome)]) -> String {
    let mut out = String::new();
    for (path, outcome) in report {
        let line = match outcome {
            Outcome::Written => format!("  wrote    {path}"),
            Outcome::Kept => format!("  kept     {path} (exists; --force overwrites it)"),
            Outcome::Changed => format!("  updated  {path}"),
            Outcome::Unchanged => format!("  ok       {path} (already set up)"),
            Outcome::Skipped(why) => format!("  skipped  {path}: {why}"),
        };
        let _ = writeln!(out, "{line}");
    }
    if !has_user_model(dir) {
        let _ = writeln!(
            out,
            "\nwarning: src/models has no `User` with id, name and email: the panel signs in \
             `crate::models::User`; adjust src/app.rs and src/admin/profile.rs to your user model."
        );
    }
    let _ = write!(
        out,
        "\nNext:\n  cargo run -- migrate\n  cargo run -- admin:user\n  cargo run -- serve   \
         # then open {prefix}\n\nResources: cargo run -- make:tbtop-resource Article\n"
    );
    out
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

fn write(dir: &Path, rel: &str, src: &str, force: bool) -> Result<Outcome, String> {
    let path = dir.join(rel);
    if path.exists() && !force {
        return Ok(Outcome::Kept);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    fs::write(&path, src).map_err(io)?;
    Ok(Outcome::Written)
}

fn patch(
    dir: &Path,
    rel: &str,
    f: impl FnOnce(&str) -> Result<Option<String>, String>,
) -> Result<Outcome, String> {
    let path = dir.join(rel);
    let src = fs::read_to_string(&path).map_err(|e| format!("{rel}: {e}"))?;
    match f(&src) {
        Ok(Some(next)) => {
            fs::write(&path, next).map_err(io)?;
            Ok(Outcome::Changed)
        }
        Ok(None) => Ok(Outcome::Unchanged),
        Err(why) => Ok(Outcome::Skipped(why)),
    }
}

/// The `tbtop-admin` line under `[dependencies]`, with the database backend `laravel-rust` uses.
pub fn add_dependency(src: &str, options: &Options) -> Result<Option<String>, String> {
    if src
        .lines()
        .any(|line| line.trim_start().starts_with("tbtop-admin"))
    {
        return Ok(None);
    }
    let backend = ["database-postgres", "database-mysql", "database-sqlite"]
        .into_iter()
        .find(|backend| {
            src.lines().any(|line| {
                line.contains("laravel-rust") && line.contains(&format!("\"{backend}\""))
            })
        })
        .unwrap_or("database");
    let source = match &options.path {
        Some(path) => format!("path = {path:?}"),
        None => format!("version = \"{}\"", env!("CARGO_PKG_VERSION")),
    };
    let line = format!("tbtop-admin = {{ {source}, features = [\"{backend}\"] }}");
    let mut lines: Vec<&str> = src.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim() == "[dependencies]")
        .ok_or("no [dependencies] table; add the tbtop-admin dependency by hand")?;
    // After the last entry of the table (before a blank line or the next table).
    let mut at = start + 1;
    while at < lines.len() && !lines[at].trim().starts_with('[') {
        at += 1;
    }
    while at > start + 1 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    lines.insert(at, &line);
    Ok(Some(lines.join("\n") + "\n"))
}

/// `item` (a `mod` line) before the file's first `mod` line, or at its end.
pub fn add_module(src: &str, item: &str) -> Result<Option<String>, String> {
    if src.lines().any(|line| line.trim() == item) {
        return Ok(None);
    }
    let mut lines: Vec<&str> = src.lines().collect();
    let at = lines
        .iter()
        .position(|line| line.starts_with("mod ") || line.starts_with("pub mod "))
        .unwrap_or(lines.len());
    lines.insert(at, item);
    Ok(Some(lines.join("\n") + "\n"))
}

/// The service provider, chained right after `Application::configure()`.
pub fn add_provider(src: &str) -> Result<Option<String>, String> {
    if src.contains("TabletopServiceProvider") {
        return Ok(None);
    }
    let anchor = "Application::configure()";
    let at = src
        .find(anchor)
        .ok_or("no `Application::configure()`; register TabletopServiceProvider by hand")?
        + anchor.len();
    // The skeleton runs its `HandleInertiaRequests` in the `web` group, imported in app.rs.
    let without = if src.contains("inertia::middleware(HandleInertiaRequests)") {
        templates::WITHOUT_INERTIA
    } else {
        ""
    };
    let mut next = src.to_string();
    next.insert_str(at, &templates::PROVIDER.replace("{{without}}", without));
    Ok(Some(next))
}

fn has_user_model(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir.join("src/models")) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        fs::read_to_string(entry.path())
            .is_ok_and(|src| src.contains("pub struct User") && src.contains("pub email"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options::parse(&[]).unwrap()
    }

    #[test]
    fn parses_flags() {
        let args: Vec<String> = ["--prefix=panel/", "--media", "--path", "../tbtop", "app"]
            .iter()
            .map(ToString::to_string)
            .collect();
        let o = Options::parse(&args).unwrap();
        assert_eq!(o.prefix, "/panel");
        assert!(o.media);
        assert_eq!(o.path.as_deref(), Some("../tbtop"));
        assert_eq!(o.dir, PathBuf::from("app"));
        assert!(Options::parse(&["--prefix=/".into()]).is_err());
        assert!(Options::parse(&["--nope".into()]).is_err());
    }

    #[test]
    fn dependency_follows_the_backend_and_is_idempotent() {
        let src = "[package]\nname = \"x\"\n\n[dependencies]\nlaravel-rust = { version = \"0.4\", features = [\"database-sqlite\", \"redis\"] }\nserde = \"1\"\n\n[profile.dev]\ndebug = 1\n";
        let next = add_dependency(src, &options()).unwrap().unwrap();
        let expected = format!(
            "serde = \"1\"\ntbtop-admin = {{ version = \"{}\", features = [\"database-sqlite\"] }}\n\n[profile.dev]",
            env!("CARGO_PKG_VERSION")
        );
        assert!(next.contains(&expected), "{next}");
        assert!(add_dependency(&next, &options()).unwrap().is_none());
    }

    #[test]
    fn module_goes_before_the_first_mod() {
        let src = "//! doc\nmod app;\npub mod config;\n";
        let next = add_module(src, "pub mod admin;").unwrap().unwrap();
        assert_eq!(next, "//! doc\npub mod admin;\nmod app;\npub mod config;\n");
        assert!(add_module(&next, "pub mod admin;").unwrap().is_none());
    }

    #[test]
    fn provider_chains_after_configure() {
        let src = "pub fn configure() -> ApplicationBuilder {\n    Application::configure()\n        .with_migrations(migrations())\n}\n";
        let next = add_provider(src).unwrap().unwrap();
        assert!(next.contains("Application::configure()\n        .with_providers("));
        assert!(next.contains("})\n        .with_migrations("));
        assert!(add_provider(&next).unwrap().is_none());
        assert!(!next.contains("without_middleware"));
        assert!(add_provider("fn main() {}").is_err());
        let skeleton = format!(
            "{src}        .with_middleware(|m, _| m.web(|w| {{ w.append(inertia::middleware(HandleInertiaRequests)); }}))\n"
        );
        let next = add_provider(&skeleton).unwrap().unwrap();
        assert!(next.contains(".without_middleware::<HandleInertiaRequests>()"));
    }
}
