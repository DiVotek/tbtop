use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

/// The site's settings: one row, created on first read.
#[model]
pub struct Setting {
    pub id: i64,
    #[default]
    pub site_name: String,
    pub tagline: Option<String>,
    #[default]
    pub maintenance_mode: bool,
    #[default]
    pub max_upload_mb: i64,
    pub launch_date: Option<Date>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl Setting {
    /// The settings row, created with its defaults on first read.
    pub async fn current() -> laravel::Result<Setting> {
        match Setting::query().order_by(Setting::id).first().await? {
            Some(setting) => Ok(setting),
            None => Setting::create().await,
        }
    }
}
