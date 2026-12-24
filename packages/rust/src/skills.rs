//! The agent skills the crate ships, and their install into an app (`tbtop:skills`).
//!
//! The skills are compiled in, so the copy always matches the version the app builds
//! against. A folder the installer wrote carries [`MARKER`]; one without it is the app's own
//! skill and is never changed. The app's AGENTS.md gets a block listing the skills; text
//! outside the block stays byte for byte.

use std::fs;
use std::io;
use std::path::{Component, Path};

/// The file in each folder the installer wrote.
pub const MARKER: &str = ".installed-by-tbtop-skills";

const MARKER_TEXT: &str = "Written by `cargo run -- tbtop:skills` from the tbtop-admin crate.\n\
Rerun it after an upgrade; edits here are replaced.\n";

const MARK: &str = "<!-- BEGIN tbtop:skills";
const START: &str = "<!-- BEGIN tbtop:skills: written from the tbtop-admin crate; rerun cargo run -- tbtop:skills after an upgrade -->";
const END: &str = "<!-- END tbtop:skills -->";

/// Each shipped skill: its folder name and its files (path, contents).
const SKILLS: &[(&str, &[(&str, &str)])] = &[(
    "tbtop-admin",
    &[("SKILL.md", include_str!("../skills/tbtop-admin/SKILL.md"))],
)];

/// What a run changed, or with `check` what is out of date.
#[derive(Debug, Default)]
pub struct SkillsRun {
    /// Skill names and the agents file that are out of date; with `check` this is the failure.
    pub stale: Vec<String>,
    /// One line per change, for the terminal.
    pub log: Vec<String>,
    /// One line per folder left alone.
    pub warnings: Vec<String>,
}

/// A shipped skill's files, with `__VERSION__` filled in, sorted by path.
fn files(skill: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = skill
        .iter()
        .map(|(path, body)| {
            (
                (*path).to_owned(),
                body.replace("__VERSION__", env!("CARGO_PKG_VERSION")),
            )
        })
        .collect();
    out.sort();
    out
}

/// Every file under `dir` but the marker: relative path (forward slashes) and contents, sorted.
fn read_tree(dir: &Path) -> io::Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let rel = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if rel != MARKER {
                out.push((rel, fs::read_to_string(&path)?));
            }
        }
    }
    out.sort();
    Ok(out)
}

fn write_skill(target: &Path, files: &[(String, String)]) -> io::Result<()> {
    if target.exists() {
        fs::remove_dir_all(target)?;
    }
    fs::create_dir_all(target)?;
    fs::write(target.join(MARKER), MARKER_TEXT)?;
    for (rel, body) in files {
        let path = target.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, body)?;
    }
    Ok(())
}

/// Installs the shipped skills into `dir` and lists them in `agents` (both relative to
/// `root`; `agents` of `None` leaves the agents file alone). With `check` nothing is written.
pub fn install_skills(
    root: &Path,
    dir: &Path,
    agents: Option<&Path>,
    check: bool,
) -> io::Result<SkillsRun> {
    let dir = if dir.as_os_str().is_empty() {
        root.join(".agents/skills")
    } else {
        root.join(dir)
    };
    let mut run = SkillsRun::default();
    let mut listed = Vec::new();
    for (name, skill) in SKILLS {
        let target = dir.join(name);
        let files = files(skill);
        let state = if !target.exists() {
            "Installed"
        } else if !target.is_dir() || !target.join(MARKER).is_file() {
            run.warnings.push(format!(
                "{} is the app's own skill (no {MARKER}): left as it is and not listed.",
                target.display()
            ));
            continue;
        } else if read_tree(&target)? == files {
            listed.push(*name);
            continue;
        } else {
            "Updated"
        };
        listed.push(*name);
        if check {
            run.stale.push((*name).to_owned());
        } else {
            write_skill(&target, &files)?;
            run.log.push(format!("{state} {}", target.display()));
        }
    }
    remove_stale(&dir, check, &mut run)?;
    if let Some(agents) = agents {
        sync_agents_file(
            &agents.to_string_lossy(),
            &root.join(agents),
            &dir,
            &listed,
            check,
            &mut run,
        )?;
    }
    run.stale.sort();
    Ok(run)
}

/// Removes marked folders in `dir` that the crate no longer ships.
fn remove_stale(dir: &Path, check: bool, run: &mut SkillsRun) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut names: Vec<String> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join(MARKER).is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !SKILLS.iter().any(|(shipped, _)| shipped == name))
        .collect();
    names.sort();
    for name in names {
        if check {
            run.stale.push(name);
        } else {
            fs::remove_dir_all(dir.join(&name))?;
            run.log.push(format!(
                "Removed {}: the crate no longer ships it.",
                dir.join(&name).display()
            ));
        }
    }
    Ok(())
}

fn sync_agents_file(
    label: &str,
    path: &Path,
    dir: &Path,
    listed: &[&str],
    check: bool,
    run: &mut SkillsRun,
) -> io::Result<()> {
    let from = path.parent().unwrap_or(Path::new(""));
    let lines: Vec<String> = SKILLS
        .iter()
        .filter(|(name, _)| listed.contains(name))
        .map(|(name, skill)| {
            let link = relative(from, &dir.join(name).join("SKILL.md"));
            let text = files(skill)
                .iter()
                .find(|(p, _)| p == "SKILL.md")
                .map(|(_, body)| skill_description(body))
                .unwrap_or_default();
            if text.is_empty() {
                format!("- [{name}]({link})")
            } else {
                format!("- [{name}]({link}): {text}")
            }
        })
        .collect();
    let current = fs::read_to_string(path).unwrap_or_default();
    let next = with_agents_block(&current, &agents_block(&lines))?;
    if next == current {
        return Ok(());
    }
    if check {
        run.stale.push(label.to_owned());
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, next)?;
    run.log
        .push(format!("Updated the skills list in {}", path.display()));
    Ok(())
}

fn agents_block(lines: &[String]) -> String {
    let mut out = vec![
        START.to_owned(),
        "## Skills from tbtop-admin".to_owned(),
        String::new(),
        "Read the matching skill before you change what it covers: each one matches the crate version this app uses.".to_owned(),
        String::new(),
    ];
    out.extend(lines.iter().cloned());
    out.push(END.to_owned());
    out.join("\n") + "\n"
}

/// `content` with the block replaced, or appended after a blank line when it has none.
fn with_agents_block(content: &str, block: &str) -> io::Result<String> {
    let Some(start) = content.find(MARK) else {
        if content.is_empty() {
            return Ok(block.to_owned());
        }
        let sep = if content.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        return Ok(format!("{content}{sep}{block}"));
    };
    let Some(found) = content[start..].find(END) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The tbtop:skills block has no end marker; restore it or remove the start marker.",
        ));
    };
    let mut end = start + found + END.len();
    if content[end..].starts_with('\n') {
        end += 1;
    }
    Ok(format!("{}{block}{}", &content[..start], &content[end..]))
}

/// The one-line description from a SKILL.md front matter, or "".
fn skill_description(skill_md: &str) -> String {
    let Some(rest) = skill_md.strip_prefix("---\n") else {
        return String::new();
    };
    let front = rest.split("\n---").next().unwrap_or("");
    front
        .lines()
        .find_map(|line| line.strip_prefix("description:"))
        .map(|d| d.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
        .unwrap_or_default()
}

/// `to` as a path from the folder `from`, with forward slashes.
fn relative(from: &Path, to: &Path) -> String {
    // Absolute and lexically normal ("." and ".." folded), so both sides compare.
    let parts = |p: &Path| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in p.components() {
            match c {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                c => out.push(c.as_os_str().to_string_lossy().into_owned()),
            }
        }
        out
    };
    let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (parts(&absolute(from)), parts(&absolute(to)));
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out: Vec<String> = vec!["..".to_owned(); a.len() - common];
    out.extend(b[common..].iter().cloned());
    out.join("/")
}

#[cfg(test)]
mod tests;
