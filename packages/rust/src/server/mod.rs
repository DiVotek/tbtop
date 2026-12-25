//! The panel's HTTP surface on Laravel for Rust: [`TabletopAdmin`], its routes and
//! endpoints, and the backends they read (drivers, disks, media, notifications).

pub(crate) mod actions;
pub mod admin;
mod chrome;
pub(crate) mod context;
pub mod driver;
pub mod export;
mod fields;
pub(crate) mod forms;
mod inertia;
pub mod mcp;
pub mod media;
mod notifications;
pub(crate) mod options;
pub mod page_url;
mod pages;
pub mod panel;
pub(crate) mod query;
pub mod relation;
mod respond;
pub(crate) mod routes;
mod session;
pub mod signing;
pub mod source;
pub(crate) mod translate;
// Unit tests build it too: the dev-dependency enables laravel-rust's SQLite backend.
#[cfg(any(feature = "database", test))]
pub mod sql_driver;
pub(crate) mod tables;
mod upload_urls;
pub(crate) mod uploads;

pub use admin::{LOCALE_SESSION_KEY, PanelGate, TabletopAdmin};
pub use driver::{
    Aggregate, Clause, InMemoryDriver, QueryDriver, QueryResult, TablePlan, TableQuery,
    aggregate_in_memory, compute_aggregate,
};
pub use forms::EFFECTS_FLASH_KEY;
pub use mcp::{
    Codemode, FetchRemote, McpConfig, McpRequest, McpTool, McpToolCall, PublicOnlyFetch,
    RemoteError, RemoteFile,
};
#[cfg(any(feature = "database", test))]
pub use media::SqlMediaLibrary;
#[cfg(any(feature = "database", test))]
pub use media::{ConversionFormat, ConversionProfile};
pub use media::{
    DefaultSvgSanitizer, FolderDeletion, FolderPatch, InMemoryMediaLibrary, MediaFile, MediaFolder,
    MediaItem, MediaLibrary, MediaListQuery, MediaListResult, MediaPatch, MediaSize, NewMedia,
    RegenerateReport, SvgSanitizer,
};
pub use page_url::{PageUrlError, PageUrls};
pub use panel::{
    Appearance, Brand, Chrome, DefaultChrome, Disk, EnvironmentIndicator, InMemoryDisk,
    InMemoryNotificationStore, NavBadge, NavItem, Notification, NotificationStore, Page,
    PanelClient, PanelConfig, StorageDisk, StoredFile, UserMenuItem, json_map, vite_dev_tags,
    vite_manifest_tags,
};
pub use relation::{RelatedField, RelationKind, RelationLink};
pub use signing::{SignatureError, UrlSigner};
pub use source::TableSource;
#[cfg(any(feature = "database", test))]
pub use sql_driver::SqlDriver;
