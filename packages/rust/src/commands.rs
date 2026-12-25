//! Console commands the service provider registers.

use std::collections::HashSet;
use std::sync::Arc;

use std::path::{Path, PathBuf};

use laravel::console::{Console, clap};
use laravel::container::Inject;

use crate::provider::PanelRegistry;
use crate::server::MediaLibrary;

/// Generate missing media conversion variants from the stored originals.
#[derive(clap::Parser)]
#[command(name = "tbtop:media-regenerate")]
pub struct RegenerateMedia {
    /// Only these profiles (default: every configured profile).
    #[arg(long = "profile", value_name = "PROFILE")]
    profiles: Vec<String>,
    /// Rebuild variants that already exist, e.g. after changing a profile's size or format.
    #[arg(long)]
    force: bool,
}

/// Each panel's media library once (panels may share one).
fn libraries(registry: &PanelRegistry) -> Vec<Arc<dyn MediaLibrary>> {
    let mut seen = HashSet::new();
    registry
        .panels()
        .iter()
        .filter_map(|panel| panel.media.clone())
        .filter(|media| seen.insert(Arc::as_ptr(media).cast::<()>() as usize))
        .collect()
}

#[laravel::console::command]
impl RegenerateMedia {
    async fn handle(self, registry: Inject<PanelRegistry>, console: &mut Console) -> u8 {
        let libraries = libraries(&registry);
        if libraries.is_empty() {
            console.error("No panel has a media library.");
            return 1;
        }
        let (mut media, mut variants, mut failed) = (0, 0, 0);
        for library in libraries {
            match library.regenerate(&self.profiles, self.force).await {
                Ok(report) => {
                    media += report.media;
                    variants += report.variants;
                    failed += report.failed.len();
                    for line in &report.failed {
                        console.warn(line);
                    }
                }
                Err(e) => {
                    console.error(e.to_string());
                    return 1;
                }
            }
        }
        console.info(format!(
            "Wrote {variants} variant(s) for {media} media item(s)."
        ));
        if failed > 0 {
            console.error(format!(
                "{failed} media item(s) failed; see the warnings above."
            ));
            return 1;
        }
        0
    }
}

/// Write or update the agent skills of tbtop-admin in .agents/skills, listed in AGENTS.md.
///
/// The skills are compiled into the crate, so the copy matches the version the app builds
/// against. Rerun after an upgrade; `--check` fails when the copy is out of date (for CI).
#[derive(clap::Parser)]
#[command(name = "tbtop:skills")]
pub struct InstallSkills {
    /// Write nothing; fail when a skill or the AGENTS.md list is missing or out of date.
    #[arg(long)]
    check: bool,
    /// The skills folder, relative to the app root.
    #[arg(long, default_value = ".agents/skills")]
    dir: PathBuf,
    /// The agents file that lists the skills; empty leaves it alone.
    #[arg(long, default_value = "AGENTS.md")]
    agents: String,
}

#[laravel::console::command]
impl InstallSkills {
    async fn handle(self, console: &mut Console) -> u8 {
        let agents = (!self.agents.is_empty()).then(|| Path::new(&self.agents));
        let run = match crate::skills::install_skills(Path::new("."), &self.dir, agents, self.check)
        {
            Ok(run) => run,
            Err(e) => {
                console.error(e.to_string());
                return 1;
            }
        };
        for line in &run.warnings {
            console.warn(line);
        }
        for line in &run.log {
            console.info(line);
        }
        if !run.stale.is_empty() {
            console.error(format!(
                "Out of date: {}; run cargo run -- tbtop:skills.",
                run.stale.join(", ")
            ));
            return 1;
        }
        if self.check {
            console.info("Skills are up to date.");
        }
        0
    }
}
