//! The panel's pages (as `apps/demo/app/Admin/Pages`).

mod brands;
mod dashboard;
mod dependent_fields;
mod live_region;
mod posts;
mod profile;
mod relation;
mod settings;
mod upload;

use std::sync::Arc;

use tbtop_admin::prelude::*;

pub use brands::BrandsIndexPage;
pub use dashboard::DashboardPage;
pub use dependent_fields::DependentFieldsDemoPage;
pub use live_region::LiveRegionDemoPage;
pub use posts::{PostCreatePage, PostDetailPage, PostEditPage, PostsIndexPage};
pub use relation::RelationDemoPage;
pub use settings::SettingsPage;
pub use upload::UploadDemoPage;

/// Every page of the panel, sign-in and profile included.
pub fn all(notifications: Arc<InMemoryNotificationStore>) -> Vec<Arc<dyn Page>> {
    vec![
        Arc::new(DashboardPage { notifications }),
        Arc::new(PostsIndexPage),
        Arc::new(PostCreatePage),
        Arc::new(PostEditPage),
        Arc::new(PostDetailPage),
        Arc::new(BrandsIndexPage),
        Arc::new(RelationDemoPage),
        Arc::new(DependentFieldsDemoPage),
        Arc::new(LiveRegionDemoPage),
        Arc::new(UploadDemoPage),
        Arc::new(SettingsPage),
        Arc::new(LoginPage::new()),
        Arc::new(profile::page()),
    ]
}
