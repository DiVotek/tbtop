//! `/admin/settings` — the site settings form, bound to the one `settings` row
//! (as `SettingsPage.php`).

use laravel::model::Fill;
use laravel::time::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};
use tbtop_admin::prelude::*;

use crate::admin::input::{opt_date, opt_text};
use crate::models::Setting;

pub struct SettingsPage;

/// What the settings form saves.
#[derive(Debug, Deserialize, Fill)]
#[fills(Setting)]
pub struct SettingsInput {
    pub site_name: String,
    #[serde(default, deserialize_with = "opt_text")]
    pub tagline: Option<String>,
    #[serde(default)]
    pub maintenance_mode: bool,
    pub max_upload_mb: i64,
    #[serde(default, deserialize_with = "opt_date")]
    pub launch_date: Option<Date>,
}

#[async_trait]
impl Page for SettingsPage {
    fn path(&self) -> &str {
        "settings"
    }

    fn title(&self) -> &str {
        "Site settings"
    }

    fn nav_group(&self) -> Option<&str> {
        Some("System")
    }

    fn icon(&self) -> Option<&str> {
        Some("settings")
    }

    fn nav_sort(&self) -> i32 {
        1
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let settings = Setting::current().await?;
        Ok(s.stack((
            s.heading("Site Settings"),
            s.display_text("Manage your site configuration below.")
                .variant(TextVariant::Muted),
            s.display_alert("Changes are applied immediately after saving.")
                .title("Heads up")
                .variant("info"),
            s.display_divider(),
            s.display_html(
                r#"<p>For help, visit <a href="https://example.com/docs" target="_blank">the docs</a>.</p>"#,
            ),
            form(s, &settings),
        )))
    }
}

fn record(settings: &Setting) -> Value {
    json!({
        "site_name": settings.site_name,
        "tagline": settings.tagline,
        "maintenance_mode": settings.maintenance_mode,
        "max_upload_mb": settings.max_upload_mb,
        "launch_date": settings.launch_date.map(|day| day.to_string()),
    })
}

fn form(s: &S, settings: &Setting) -> FormBuilder {
    s.form(
        "settings",
        tbtop_admin::form_children![
            s.section().title("Site").schema((
                s.text("site_name").label("Site name").required().max(200),
                s.text("tagline").label("Tagline").nullable().max(255),
            )),
            s.section().title("Operations").schema((
                s.boolean("maintenance_mode")
                    .label("Maintenance mode")
                    .rule(Rule::Boolean),
                s.number("max_upload_mb")
                    .label("Max upload (MB)")
                    .step(1)
                    .required()
                    .integer()
                    .min(0)
                    .rules("min:0"),
                s.date("launch_date")
                    .label("Launch date")
                    .nullable()
                    .rule(Rule::Date),
            )),
            s.actions_row([s
                .action("save")
                .label("Save")
                .color(Color::Primary)
                .submit()]),
        ],
    )
    .record(record(settings))
    .on_submit(|ctx: FormSubmitCtx<SettingsInput>| async move {
        let mut settings = Setting::current().await?;
        settings.update().fill(ctx.data).await?;
        Ok(Effects::new().notify("Saved"))
    })
}
