use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{MARKER, install_skills};

/// A fresh, empty app folder for one test.
fn app() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tbtop-skills-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn skills() -> &'static Path {
    Path::new(".agents/skills")
}

#[test]
fn installs_the_skill_with_the_version_and_lists_it_keeping_the_apps_text() {
    let app = app();
    fs::write(app.join("AGENTS.md"), "# App\n\nOwn rules.").unwrap();
    let run = install_skills(&app, skills(), Some(Path::new("AGENTS.md")), false).unwrap();
    assert!(run.stale.is_empty());
    let skill = fs::read_to_string(app.join(".agents/skills/tbtop-admin/SKILL.md")).unwrap();
    assert!(skill.contains(&format!("tbtop-admin-{}", env!("CARGO_PKG_VERSION"))));
    assert!(!skill.contains("__VERSION__"));
    assert!(
        app.join(".agents/skills/tbtop-admin")
            .join(MARKER)
            .is_file()
    );
    let agents = fs::read_to_string(app.join("AGENTS.md")).unwrap();
    assert!(agents.starts_with("# App\n\nOwn rules.\n\n<!-- BEGIN tbtop:skills"));
    assert!(
        agents.contains("- [tbtop-admin](.agents/skills/tbtop-admin/SKILL.md): Where each part")
    );
    install_skills(&app, skills(), Some(Path::new("AGENTS.md")), false).unwrap();
    assert_eq!(fs::read_to_string(app.join("AGENTS.md")).unwrap(), agents);
}

#[test]
fn check_reports_an_outdated_copy_and_list_and_writes_nothing() {
    let app = app();
    install_skills(&app, skills(), Some(Path::new("AGENTS.md")), false).unwrap();
    let path = app.join(".agents/skills/tbtop-admin/SKILL.md");
    fs::write(&path, "old").unwrap();
    fs::write(app.join("AGENTS.md"), "# App\n").unwrap();
    let run = install_skills(&app, skills(), Some(Path::new("AGENTS.md")), true).unwrap();
    assert_eq!(run.stale, ["AGENTS.md", "tbtop-admin"]);
    assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    install_skills(&app, skills(), Some(Path::new("AGENTS.md")), false).unwrap();
    let run = install_skills(&app, skills(), Some(Path::new("AGENTS.md")), true).unwrap();
    assert!(run.stale.is_empty());
}

#[test]
fn leaves_the_apps_own_skill_alone_and_removes_copies_no_longer_shipped() {
    let app = app();
    fs::create_dir_all(app.join(".agents/skills/tbtop-admin")).unwrap();
    fs::write(app.join(".agents/skills/tbtop-admin/SKILL.md"), "mine").unwrap();
    fs::create_dir_all(app.join(".agents/skills/old")).unwrap();
    fs::write(app.join(".agents/skills/old").join(MARKER), "").unwrap();
    let run = install_skills(&app, skills(), None, false).unwrap();
    assert_eq!(
        fs::read_to_string(app.join(".agents/skills/tbtop-admin/SKILL.md")).unwrap(),
        "mine"
    );
    assert_eq!(run.warnings.len(), 1);
    assert!(!app.join(".agents/skills/old").exists());
    assert!(!app.join("AGENTS.md").exists());
}

#[test]
fn refuses_a_block_without_its_end_marker() {
    let app = app();
    fs::write(app.join("AGENTS.md"), "<!-- BEGIN tbtop:skills: broken\n").unwrap();
    let err = install_skills(&app, skills(), Some(Path::new("AGENTS.md")), false).unwrap_err();
    assert!(err.to_string().contains("no end marker"));
}

#[test]
fn does_not_list_a_same_named_skill_of_the_apps_own_and_an_empty_dir_is_the_default() {
    let app = app();
    fs::create_dir_all(app.join(".agents/skills/tbtop-admin")).unwrap();
    fs::write(app.join(".agents/skills/tbtop-admin/SKILL.md"), "mine").unwrap();
    install_skills(&app, Path::new(""), Some(Path::new("AGENTS.md")), false).unwrap();
    let agents = fs::read_to_string(app.join("AGENTS.md")).unwrap();
    assert!(!agents.contains("tbtop-admin/SKILL.md"));
    assert!(!app.join("tbtop-admin").exists());
}

#[test]
fn links_an_absolute_dir_from_a_relative_root() {
    let app = app();
    let dir = app.join("elsewhere");
    // The app as a path relative to the working directory, as `cargo run` passes ".".
    let up = std::env::current_dir().unwrap().components().count() - 1;
    let root = PathBuf::from("../".repeat(up)).join(app.strip_prefix("/").unwrap());
    install_skills(&root, &dir, Some(Path::new("AGENTS.md")), false).unwrap();
    let got = fs::read_to_string(app.join("AGENTS.md")).unwrap();
    assert!(got.contains("](elsewhere/tbtop-admin/SKILL.md)"), "{got}");
}

#[test]
fn check_names_the_agents_file_as_given() {
    let app = app();
    fs::create_dir_all(app.join("docs")).unwrap();
    let run = install_skills(&app, skills(), Some(Path::new("docs/AGENTS.md")), true).unwrap();
    assert_eq!(run.stale, ["docs/AGENTS.md", "tbtop-admin"]);
}

#[test]
fn leaves_a_file_in_the_way_of_a_skill_folder_alone() {
    let app = app();
    fs::create_dir_all(app.join(".agents/skills")).unwrap();
    fs::write(app.join(".agents/skills/tbtop-admin"), "a file").unwrap();
    let run = install_skills(&app, skills(), None, false).unwrap();
    assert_eq!(
        fs::read_to_string(app.join(".agents/skills/tbtop-admin")).unwrap(),
        "a file"
    );
    assert_eq!(run.warnings.len(), 1);
}
