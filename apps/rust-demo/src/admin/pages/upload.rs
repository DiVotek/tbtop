//! `/admin/upload-demo` — upload fields configured inline (as `UploadDemoPage.php`). Files
//! go to the panel's `public` storage disk (`storage/app/public`).

use serde_json::json;
use tbtop_admin::prelude::*;

pub struct UploadDemoPage;

const MAX_SIZE: u64 = 5 * 1024 * 1024;

#[async_trait]
impl Page for UploadDemoPage {
    fn path(&self) -> &str {
        "upload-demo"
    }

    fn title(&self) -> &str {
        "Upload demo"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("System")
    }

    fn icon(&self) -> Option<&str> {
        Some("archive")
    }

    fn nav_sort(&self) -> i32 {
        97
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((
            s.heading("Inline-config upload"),
            uploads_form(s),
            s.heading("Upload inside a repeater"),
            slides_form(s),
        )))
    }
}

fn image(s: &S, name: &str, directory: &str) -> FieldBuilder<field_kind::Upload> {
    s.upload(name)
        .disk("public")
        .directory(directory)
        .visibility(Visibility::Public)
        .accept("image/*")
}

fn save(s: &S) -> Node {
    s.actions_row([s
        .action("save")
        .label("Save")
        .color(Color::Primary)
        .submit()])
}

fn uploads_form(s: &S) -> FormBuilder {
    s.form(
        "upload",
        tbtop_admin::form_children![
            image(s, "doc", "docs")
                .label("Public document")
                .required()
                .max_size(MAX_SIZE)
                .convert_to(ImageFormat::Webp)
                .quality(80),
            image(s, "gallery", "gallery")
                .label("Gallery (multi, reorderable)")
                .max_size(MAX_SIZE)
                .multiple()
                .max_files(8)
                .reorderable(),
            image(s, "cover", "covers")
                .label("Cover (crop)")
                .crop_aspects(["16:9", "4:3", "free"])
                .convert_to(ImageFormat::Webp)
                .quality(80),
            image(s, "avatar", "avatars")
                .label("Avatar (round crop)")
                .crop_aspects(["1:1"])
                .crop_circle(),
            save(s),
        ],
    )
    .record(json!({ "doc": null, "gallery": [], "cover": null, "avatar": null }))
    // Demo: no database write — the uploads round-tripped.
    .on_submit(|_: FormSubmitCtx| async move { Ok(Effects::new().notify("Uploads saved")) })
}

fn slides_form(s: &S) -> FormBuilder {
    s.form(
        "slides",
        tbtop_admin::form_children![
            s.repeater("slides").label("Slides").fields(fields![
                s.text("caption").label("Caption").required(),
                image(s, "image", "slides")
                    .label("Image")
                    .max_size(MAX_SIZE),
            ]),
            save(s),
        ],
    )
    .record(json!({ "slides": [] }))
    .on_submit(|_: FormSubmitCtx| async move { Ok(Effects::new().notify("Slides saved")) })
}
