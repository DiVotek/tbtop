//! Tabletop Admin for Laravel for Rust (`tbtop-admin`).
//!
//! Contract-first admin panel DSL ([`dsl`]), runtime validation ([`validation`]),
//! the panel HTTP surface ([`server`]), and the Laravel for Rust `ServiceProvider` /
//! Inertia integration ([`provider`]). Page authors usually start with
//! `use tbtop_admin::prelude::*;`.

pub mod auth;
mod commands;
pub mod dsl;
pub mod error;
pub mod provider;
#[cfg(feature = "database")]
pub mod scaffold;
pub mod server;
pub mod skills;
pub mod validation;
pub mod wire;

pub use async_trait::async_trait;
pub use commands::{InstallSkills, RegenerateMedia};
pub use error::AdminError;
pub use error::{DriverError, StorageError};
pub use laravel;
pub use provider::{PanelRegistry, TabletopServiceProvider, serve_vite_asset};
pub use server::{
    Codemode, FetchRemote, McpConfig, McpRequest, McpTool, McpToolCall, Page, PanelConfig,
    PanelGate, PublicOnlyFetch, TabletopAdmin,
};
pub use validation::{
    HostRule, HostRuleInput, HostRules, RuleOutcome, ValidationEngineError, ValidationErrors,
    ValidationFailure, Validator, host_rule_fn, validate, validate_with_driver,
};

/// Everything a page author needs: the DSL builders, the panel types, and the auth pages.
pub mod prelude {
    pub use crate::auth::{
        EmailVerificationPage, ForgotPasswordPage, LoginPage, ProfilePage, ResetPasswordPage,
        TwoFactorChallengePage,
    };
    pub use crate::dsl::field_kind;
    pub use crate::dsl::{
        ActionBuilder, ActionCtx, AlertBlock, Align, AuthUser, BadgeSpec, BooleanDisplay,
        Breakpoint, Breakpoints, ButtonSize, CallbackData, ChartBuilder, ChartType, CmpOp, Color,
        Column, ColumnAlign, ColumnsSpec, Cond, ContentLocales, DeltaDirection, Density,
        DisabledRange, DisplayImageBlock, DisplayKeyValueBlock, DisplayRichtextBlock,
        DisplayValueBlock, Dynamic, Effect, Effects, Embed, FieldBuilder, FieldOption,
        FiltersFormWidth, FiltersLayout, FlexDirection, FormBuilder, FormChild, FormSubmitCtx,
        HtmlBlock, Icon, IconMapSpec, IconPosition, ImageFormat, InlineSaveCtx, InputMode,
        IntoFormChildren, IntoNode, IntoNodes, IntoRuleStrings, IntoRules, Justify, ListBuilder,
        ListItem, ListItemColor, LiveRegion, MarkdownBlock, MaxWidth, MenuStyle, ModalSize, Need,
        Node, NotifyLevel, OptionDisplay, PageRegistry, RenderContext, RowCtx, Rule, S,
        SectionVariant, SelectionCtx, SortDir, Stat, StylePreset, Summary, SummaryKind, Tab,
        TableBuilder, TextBlock, TextVariant, ThemeMode, Visibility, WhenParentEmpty,
        export_action,
    };
    pub use crate::dsl::{
        CollapsibleBuilder, FlexBuilder, GridBuilder, RowBuilder, SectionBuilder, StackBuilder,
        TabPanel, TabsBuilder,
    };
    pub use crate::error::{AdminError, DriverError, StorageError};
    pub use crate::provider::{PanelRegistry, TabletopServiceProvider, serve_vite_asset};
    pub use crate::server::{
        Appearance, Brand, Chrome, Clause, Codemode, DefaultChrome, Disk, EnvironmentIndicator,
        FetchRemote, InMemoryDisk, InMemoryDriver, InMemoryMediaLibrary, InMemoryNotificationStore,
        McpConfig, McpRequest, McpTool, McpToolCall, MediaFolder, MediaItem, MediaLibrary,
        MediaListQuery, MediaListResult, NavBadge, NavItem, Notification, NotificationStore, Page,
        PageUrlError, PanelConfig, PanelGate, PublicOnlyFetch, QueryDriver, QueryResult,
        RelationLink, StorageDisk, StoredFile, TableQuery, TableSource, TabletopAdmin,
        UserMenuItem, json_map,
    };
    pub use crate::validation::{
        HostRule, HostRuleInput, HostRules, RuleOutcome, ValidationEngineError, ValidationErrors,
        ValidationFailure, Validator, host_rule_fn, validate, validate_with_driver,
    };
    pub use crate::{async_trait, fields, form_children, nodes};
}
