//! Console commands the service provider registers.

use std::collections::HashSet;
use std::sync::Arc;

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
