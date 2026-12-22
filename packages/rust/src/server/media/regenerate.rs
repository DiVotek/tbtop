//! `tbtop:media-regenerate` on [`SqlMediaLibrary`]: variants for media stored before a
//! conversion profile was added or changed (PHP's `MediaRegenerator`).

use indexmap::IndexMap;
use laravel::db::{Values, col};
use serde_json::{Map, Value, json};

use super::super::variants::{self, ConversionProfile, StoredVariant};
use super::super::{RegenerateReport, dimensions};
use super::{MEDIA, SqlMediaLibrary, failed, stored_sizes};
use crate::error::AdminError;
use crate::server::sql_driver::row::JsonRow;

/// PHP's `Media::LINK_DISK`: a linked row's source made its sizes, so it is never rebuilt.
const LINK_DISK: &str = "url";
const BATCH: u64 = 100;

impl SqlMediaLibrary {
    /// The configured profiles, or the named ones; an unknown name is an error that lists
    /// the configured ones.
    pub(super) fn select_profiles(
        &self,
        only: &[String],
    ) -> Result<IndexMap<String, ConversionProfile>, AdminError> {
        if only.is_empty() {
            return Ok(self.profiles.clone());
        }
        let unknown: Vec<&str> = only
            .iter()
            .filter(|name| !self.profiles.contains_key(name.as_str()))
            .map(String::as_str)
            .collect();
        if !unknown.is_empty() {
            let configured: Vec<&str> = self.profiles.keys().map(String::as_str).collect();
            return Err(AdminError::internal_message(format!(
                "Unknown profile(s): {}. Configured: {}.",
                unknown.join(", "),
                configured.join(", ")
            )));
        }
        Ok(self
            .profiles
            .iter()
            .filter(|(name, _)| only.contains(name))
            .map(|(name, profile)| (name.clone(), profile.clone()))
            .collect())
    }

    pub(super) async fn regenerate_all(
        &self,
        only: &[String],
        force: bool,
    ) -> Result<RegenerateReport, AdminError> {
        let profiles = self.select_profiles(only)?;
        let mut report = RegenerateReport::default();
        let mut after = 0_i64;
        loop {
            let rows: Vec<JsonRow> = self
                .db()?
                .table(MEDIA)
                .select(["id", "disk", "path", "sizes"])
                .filter(col("mime").like("image/%"))
                .filter(col("mime").ne("image/svg+xml"))
                .filter(col("disk").ne(LINK_DISK))
                .filter(col("id").gt(after))
                .order_by(col("id").asc())
                .limit(BATCH)
                .get()
                .await
                .map_err(failed)?;
            if rows.is_empty() {
                return Ok(report);
            }
            for JsonRow(row) in rows {
                let id = row.get("id").and_then(Value::as_i64).unwrap_or(after);
                after = id;
                match self.regenerate_row(id, &row, &profiles, force).await {
                    Ok(0) => {}
                    Ok(written) => {
                        report.media += 1;
                        report.variants += written;
                    }
                    Err(e) => {
                        let path = row.get("path").and_then(Value::as_str).unwrap_or_default();
                        report.failed.push(format!("Media #{id} ({path}): {e}"));
                    }
                }
            }
        }
    }

    /// Writes the row's missing variants (all of `profiles` with `force`) and saves the
    /// merged `sizes` and the original's upright size. A row whose original is missing or
    /// not a decodable raster image is left untouched. With `force`, a variant file the new
    /// set no longer points at (a profile that no longer applies, another extension) is
    /// deleted once the row is saved.
    async fn regenerate_row(
        &self,
        id: i64,
        row: &Map<String, Value>,
        profiles: &IndexMap<String, ConversionProfile>,
        force: bool,
    ) -> Result<usize, AdminError> {
        let existing = stored_sizes(row);
        let wanted: IndexMap<String, ConversionProfile> = profiles
            .iter()
            .filter(|(name, _)| force || !existing.contains_key(name.as_str()))
            .map(|(name, profile)| (name.clone(), profile.clone()))
            .collect();
        if wanted.is_empty() {
            return Ok(0);
        }
        let Some(disk) = self.disk_of(row) else {
            return Err(AdminError::internal_message(
                "the row's disk is not one the library knows",
            ));
        };
        let path = row.get("path").and_then(Value::as_str).unwrap_or_default();
        if path.is_empty() {
            return Ok(0);
        }
        let Some(bytes) = disk.get(path).await? else {
            return Ok(0);
        };
        let Some(written) = variants::generate_decodable(disk, path, &bytes, &wanted).await? else {
            return Ok(0);
        };

        let mut sizes: IndexMap<String, StoredVariant> = existing
            .iter()
            .filter(|(name, _)| !wanted.contains_key(name.as_str()))
            .map(|(name, variant)| (name.clone(), variant.clone()))
            .collect();
        sizes.extend(written.clone());
        let mut values = Values::new().set("sizes", json!(sizes).to_string());
        // The upright size: a phone photo stored before EXIF orientation was applied
        // reported its raw sides.
        if let Some((width, height)) = dimensions::of(&bytes) {
            values = values
                .set("width", i64::from(width))
                .set("height", i64::from(height));
        }
        let kept: Vec<String> = written.values().map(|v| v.path.clone()).collect();
        if let Err(e) = self.update(MEDIA, id, values).await {
            // A file the row still names was overwritten in place; only new paths go.
            let old: Vec<&str> = existing.values().map(|v| v.path.as_str()).collect();
            let new_only: Vec<StoredVariant> = written
                .into_values()
                .filter(|v| !old.contains(&v.path.as_str()))
                .collect();
            variants::delete_all(disk, new_only.iter()).await;
            return Err(e);
        }
        let stale: Vec<&StoredVariant> = existing
            .iter()
            .filter(|(name, variant)| {
                wanted.contains_key(name.as_str()) && !kept.contains(&variant.path)
            })
            .map(|(_, variant)| variant)
            .collect();
        variants::delete_all(disk, stale).await;
        Ok(kept.len())
    }
}
