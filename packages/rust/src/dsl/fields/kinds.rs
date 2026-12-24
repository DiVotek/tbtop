//! Methods of a single field kind (`impl FieldBuilder<kind::Upload>`).

use std::sync::Arc;

use serde_json::{Map, Value};

use crate::dsl::enums::{ImageFormat, Visibility};
use crate::dsl::node::serialize_detached;
use crate::dsl::rules::Rule;

use super::kind;
use super::{DisabledRange, Embed, FieldBuilder, put_depends_on};

impl FieldBuilder<kind::Text> {
    /// Adds the `email` rule.
    pub fn email(self) -> Self {
        self.rule(Rule::Email)
    }

    /// Adds the `url` rule.
    pub fn url(self) -> Self {
        self.rule(Rule::Url)
    }
}

impl FieldBuilder<kind::Number> {
    /// Adds the `integer` rule.
    pub fn integer(self) -> Self {
        self.rule(Rule::Integer)
    }

    /// Adds the `numeric` rule.
    pub fn numeric(self) -> Self {
        self.rule(Rule::Numeric)
    }

    /// The field takes negative values: touch devices get a "±" button beside the
    /// input, since the iOS decimal keypad the field opens has no minus key.
    pub fn signed(self) -> Self {
        self.put("signed", true)
    }
}

impl FieldBuilder<kind::Otp> {
    /// Number of cells.
    pub fn length(self, length: u8) -> Self {
        self.put("length", length)
    }
}

impl FieldBuilder<kind::Time> {
    /// Minute increment.
    pub fn minute_step(self, step: u32) -> Self {
        self.put("minuteStep", step)
    }

    /// Shows seconds.
    pub fn seconds(self) -> Self {
        self.put("seconds", true)
    }

    /// Second increment.
    pub fn second_step(self, step: u32) -> Self {
        self.put("secondStep", step)
    }
}

impl FieldBuilder<kind::DateRange> {
    /// Re-fetches disabled ranges when these fields change.
    pub fn depends_on(self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        put_depends_on(self, fields)
    }

    /// Disabled ranges computed from the record (render) or the dependencies (endpoint).
    pub fn disabled_ranges(
        mut self,
        f: impl Fn(&Map<String, Value>) -> Vec<DisabledRange> + Send + Sync + 'static,
    ) -> Self {
        self.disabled_ranges_fn = Some(Arc::new(f));
        self
    }
}

impl FieldBuilder<kind::Slug> {
    /// Field the slug is generated from.
    pub fn from_field(self, field: impl Into<String>) -> Self {
        self.put("fromField", field.into())
    }
}

impl FieldBuilder<kind::Upload> {
    /// Accepted MIME types / extensions as one DOM `accept` string (`image/*,.pdf`).
    pub fn accept(self, accept: impl Into<String>) -> Self {
        self.put("accept", accept.into())
    }

    /// Storage disk.
    pub fn disk(self, disk: impl Into<String>) -> Self {
        self.put("disk", disk.into())
    }

    /// Directory on the disk.
    pub fn directory(self, dir: impl Into<String>) -> Self {
        self.put("directory", dir.into())
    }

    /// Stored file visibility.
    pub fn visibility(self, visibility: Visibility) -> Self {
        self.put("visibility", visibility.as_str())
    }

    /// Maximum size per file, in bytes.
    pub fn max_size(self, bytes: u64) -> Self {
        self.put("maxSize", bytes)
    }

    /// Lets the user reorder files.
    pub fn reorderable(self) -> Self {
        self.put("reorderable", true)
    }

    /// Converts uploaded images to `format`.
    pub fn convert_to(mut self, format: ImageFormat) -> Self {
        self.image_opts
            .insert("convertTo".into(), format.as_str().into());
        self
    }

    /// Image encoding quality.
    ///
    /// # Panics
    /// When `quality` exceeds 100.
    pub fn quality(mut self, quality: u8) -> Self {
        assert!(quality <= 100, "image quality must be within 0..=100");
        self.image_opts.insert("quality".into(), quality.into());
        self
    }

    /// Crop aspect ratios offered to the user (`16:9`, `1:1`, ...).
    pub fn crop_aspects(mut self, aspects: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let list: Vec<Value> = aspects
            .into_iter()
            .map(|s| Value::String(s.into()))
            .collect();
        self.crop_opts.insert("aspects".into(), Value::Array(list));
        self
    }

    /// Round crop.
    pub fn crop_circle(mut self) -> Self {
        self.crop_opts.insert("shape".into(), "round".into());
        self
    }
}

impl FieldBuilder<kind::Media> {
    /// The MIME patterns the picker shows and uploads (`["image/*", "application/pdf"]`);
    /// the wire carries a list (PHP `MediaPicker::accept(array)`).
    pub fn accept(self, mimes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let list: Vec<Value> = mimes.into_iter().map(|m| Value::String(m.into())).collect();
        self.put("accept", list)
    }

    /// Multiple only: a header with the file count and first thumbnails folds the list.
    pub fn collapsible(self) -> Self {
        self.put("collapsible", true)
    }

    /// Multiple only: start with the list folded; implies `collapsible()`.
    pub fn collapsed(self) -> Self {
        self.put("collapsed", true)
    }
}

impl FieldBuilder<kind::Relation> {
    /// Record attribute shown as the option label (also the column `query()` searches).
    pub fn label_key(mut self, key: impl Into<String>) -> Self {
        let key = key.into();
        self.option_keys.label_key = Some(key.clone());
        self.put("labelKey", key)
    }
}

impl FieldBuilder<kind::Repeater> {
    /// Minimum item count.
    pub fn min_items(self, n: u64) -> Self {
        self.put("minItems", n)
    }

    /// Maximum item count.
    pub fn max_items(self, n: u64) -> Self {
        self.put("maxItems", n)
    }

    /// Items shown for a new record.
    pub fn default_items(self, n: u64) -> Self {
        self.put("defaultItems", n)
    }

    /// Lets items collapse.
    pub fn collapsible(self) -> Self {
        self.put("collapsible", true)
    }

    /// Item field whose value labels a collapsed item.
    pub fn summary(self, field: impl Into<String>) -> Self {
        self.put("summary", field.into())
    }

    /// Fields of each item (validated as `name.*.field`).
    pub fn fields(mut self, fields: impl IntoIterator<Item = impl Into<FieldBuilder>>) -> Self {
        let list: Vec<FieldBuilder> = fields.into_iter().map(Into::into).collect();
        self.nested_fields.clone_from(&list);
        self.put("fields", Value::Array(serialize_detached(list)))
    }
}

impl FieldBuilder<kind::Richtext> {
    /// Lets the editor insert pictures from the panel's media library
    /// ([`TabletopAdmin::media`](crate::server::TabletopAdmin::media)): a toolbar button and
    /// `/image` open the picker, a dropped or pasted file is uploaded to the library. The
    /// document stores `{"type":"image","version":1,"mediaId":12,"src":"…","alt":"…"}`:
    /// `mediaId` is what a site renders (the item's current URL), `src` only the editor
    /// preview.
    pub fn images(self) -> Self {
        self.put("images", true)
    }

    /// Blocks the editor can embed.
    pub fn embeds(self, embeds: impl IntoIterator<Item = Embed>) -> Self {
        let list: Vec<Embed> = embeds.into_iter().collect();
        self.put(
            "embeds",
            serde_json::to_value(list).expect("Embed serialization is infallible"),
        )
    }
}
