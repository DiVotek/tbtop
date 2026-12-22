//! The panel's MCP server: AI agents reach its pages through three tools, `search`,
//! `query` and `execute`, acting as the user [`McpConfig::new`]'s `authenticate` returns,
//! with exactly that user's permissions (every page `can_view`, action gate and validation
//! rule runs). PHP: `Tbtop\Admin\Mcp`, Go: `admin/mcp`.
//!
//! ```ignore
//! let admin = TabletopAdmin::new(config).mcp(
//!     McpConfig::new(|request: McpRequest| async move {
//!         let token = request.bearer_token().unwrap_or_default();
//!         Ok(tokens::user_of(token).await?.map(|u| AuthUser::new(u.id.to_string(), &u.name, &u.email)))
//!     })
//!     .allowed_origins(["https://admin.example.com"])
//!     .fetch_remote(PublicOnlyFetch::new()),
//! );
//! ```
//!
//! The endpoint is `POST /api/{prefix}/{path}` (default path `mcp`, so `/api/admin/mcp`) in the
//! application's `api` group: no session, no CSRF; the agent's token is its auth. It speaks
//! stateless streamable HTTP: one JSON-RPC 2.0 message or a batch per request, answered as
//! JSON.

mod codemode;
mod files;
mod richtext;
mod rpc;
mod surface;
mod table_args;
mod tools;

use std::future::Future;
use std::net::IpAddr;
use std::sync::Arc;

use async_trait::async_trait;
use futures::FutureExt;
use futures::future::BoxFuture;
use laravel::http::HeaderMap;
use serde_json::{Map, Value, json};
use url::Url;

use crate::dsl::AuthUser;
use crate::error::AdminError;

pub use codemode::Codemode;
pub(crate) use rpc::register;

type Authenticate = Arc<
    dyn Fn(McpRequest) -> BoxFuture<'static, Result<Option<AuthUser>, AdminError>> + Send + Sync,
>;
type ReadOnly = Arc<dyn Fn(&McpRequest, &AuthUser) -> bool + Send + Sync>;
type Report = Arc<dyn Fn(&AdminError) + Send + Sync>;
type ToolCall =
    Arc<dyn Fn(McpToolCall) -> BoxFuture<'static, Result<Value, AdminError>> + Send + Sync>;

/// What `authenticate` and `read_only` see of an MCP request: its headers and the client's
/// address.
#[derive(Debug, Clone)]
pub struct McpRequest {
    pub headers: HeaderMap,
    pub ip: IpAddr,
}

impl McpRequest {
    /// The token of an `Authorization: Bearer …` header.
    #[must_use]
    pub fn bearer_token(&self) -> Option<&str> {
        let header = self.headers.get("authorization")?.to_str().ok()?;
        let (scheme, token) = header.split_once(' ')?;
        let token = token.trim();
        (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
    }
}

/// The MCP server's auth and settings, given to [`TabletopAdmin::mcp`](crate::TabletopAdmin::mcp).
#[derive(Clone)]
pub struct McpConfig {
    pub(crate) authenticate: Authenticate,
    pub(crate) path: String,
    pub(crate) allowed_origins: Vec<String>,
    pub(crate) fetch_remote: Option<Arc<dyn FetchRemote>>,
    pub(crate) report: Option<Report>,
    pub(crate) tools: Vec<McpTool>,
    pub(crate) read_only: Option<ReadOnly>,
    pub(crate) no_panel_tools: bool,
    pub(crate) instructions: Option<String>,
    pub(crate) codemode: Option<Codemode>,
}

impl McpConfig {
    /// A server whose agents act as the user `authenticate` returns for their request (from
    /// its token); `None` answers `401`. Tokens are the host's. Repeat the panel's role
    /// checks there: the panel's [gate](crate::TabletopAdmin::gate) runs too, a page's own
    /// rule stays in its `can_view`.
    pub fn new<F, Fut>(authenticate: F) -> Self
    where
        F: Fn(McpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<AuthUser>, AdminError>> + Send + 'static,
    {
        Self {
            authenticate: Arc::new(move |request| authenticate(request).boxed()),
            path: "mcp".into(),
            allowed_origins: Vec::new(),
            fetch_remote: None,
            report: None,
            tools: Vec::new(),
            read_only: None,
            no_panel_tools: false,
            instructions: None,
            codemode: None,
        }
    }

    /// The endpoint under the panel prefix on the `api` routes (default `mcp`).
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into().trim_matches('/').to_string();
        self
    }

    /// Browser origins that may call the endpoint. A request with an `Origin` outside the
    /// list gets `403` (DNS rebinding); one without `Origin` (a desktop agent, a CLI) is no
    /// browser page and passes to authentication.
    #[must_use]
    pub fn allowed_origins(mut self, origins: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.allowed_origins = origins.into_iter().map(Into::into).collect();
        self
    }

    /// Lets upload fields take `{"url": "https://…"}`: `fetch` downloads it and owns the SSRF
    /// policy ([`PublicOnlyFetch`] reaches public addresses only). Without it upload fields
    /// stay in `excludedFields`.
    #[must_use]
    pub fn fetch_remote(mut self, fetch: impl FetchRemote + 'static) -> Self {
        self.fetch_remote = Some(Arc::new(fetch));
        self
    }

    /// Receives unexpected tool failures (default: `tracing::error!`). The agent gets a
    /// generic message.
    #[must_use]
    pub fn report(mut self, report: impl Fn(&AdminError) + Send + Sync + 'static) -> Self {
        self.report = Some(Arc::new(report));
        self
    }

    /// Adds a host tool beside `search`, `query` and `execute`, for work a panel page does
    /// not express (a whole document in one call, say).
    #[must_use]
    pub fn tool(mut self, tool: McpTool) -> Self {
        self.tools.push(tool);
        self
    }

    /// Marks a caller who may only read (a read-only token, say): `execute` and every host
    /// tool not marked [`McpTool::read_only`] are left out of `tools/list` and refused.
    #[must_use]
    pub fn read_only(
        mut self,
        f: impl Fn(&McpRequest, &AuthUser) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.read_only = Some(Arc::new(f));
        self
    }

    /// Serves only the host tools: no `search`, `query`, `execute`, for a package whose own
    /// tools speak its domain.
    #[must_use]
    pub fn no_panel_tools(mut self) -> Self {
        self.no_panel_tools = true;
        self
    }

    /// Replaces the instructions `initialize` gives the agent.
    #[must_use]
    pub fn instructions(mut self, text: impl Into<String>) -> Self {
        self.instructions = Some(text.into());
        self
    }

    /// Experimental: adds the `run` tool. The agent sends the body of a JavaScript function
    /// that calls the other tools as `admin.search(args)`, `admin.query(args)`,
    /// `admin.execute(args)` and each host tool by its camelCase name, in a fresh QuickJS
    /// sandbox (no network, files or timers), with the same auth and refusals as a direct
    /// call. A read-only caller's script reaches only the read tools.
    #[must_use]
    pub fn codemode(mut self, codemode: Codemode) -> Self {
        self.codemode = Some(codemode);
        self
    }

    pub(crate) fn report_failure(&self, err: &AdminError) {
        match &self.report {
            Some(report) => report(err),
            None => tracing::error!(error = %err, "tbtop-admin: MCP tool failed"),
        }
    }
}

/// A host tool's call: the user it runs as, the request's headers and the arguments.
#[derive(Debug, Clone)]
pub struct McpToolCall {
    pub user: AuthUser,
    pub headers: HeaderMap,
    pub arguments: Map<String, Value>,
}

/// A host tool ([`McpConfig::tool`]). Its `Err` answers as the built-in tools' do: a
/// validation failure as "Validation failed" with its errors, a `403` as "Forbidden: …", a
/// `400`/`404`/`422` with its message, anything else reported and answered generically.
#[derive(Clone)]
pub struct McpTool {
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) input_schema: Value,
    pub(crate) read_only: bool,
    pub(crate) call: ToolCall,
}

impl McpTool {
    /// A tool named `name`, run by `call`.
    pub fn new<F, Fut>(name: impl Into<String>, description: impl Into<String>, call: F) -> Self
    where
        F: Fn(McpToolCall) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, AdminError>> + Send + 'static,
    {
        Self {
            name: name.into(),
            description: description.into(),
            input_schema: json!({ "type": "object", "properties": {} }),
            read_only: false,
            call: Arc::new(move |args| call(args).boxed()),
        }
    }

    /// The JSON schema of the arguments (default: an empty object).
    #[must_use]
    pub fn input_schema(mut self, schema: Value) -> Self {
        self.input_schema = schema;
        self
    }

    /// Marks a tool that changes nothing: a [read-only](McpConfig::read_only) caller may run it.
    #[must_use]
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
}

/// A file an agent's `{url}` pointed at.
#[derive(Debug, Clone)]
pub struct RemoteFile {
    /// The `Content-Type` the server announced, if any.
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

/// Why a `{url}` was not fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RemoteError {
    /// The address is not one the policy reaches (private, loopback, a refused host).
    Blocked,
    /// The download failed or answered an error status.
    Failed,
    /// The file is bigger than the field takes.
    TooLarge,
}

/// Downloads a `{url}` an agent sent for an upload field ([`McpConfig::fetch_remote`]). It
/// owns the SSRF policy: refuse private and loopback addresses, pin the checked address,
/// follow no redirect, stop past `max_size` bytes.
#[async_trait]
pub trait FetchRemote: Send + Sync {
    async fn fetch(&self, url: &Url, max_size: u64) -> Result<RemoteFile, RemoteError>;
}

/// A [`FetchRemote`] that reaches public addresses only, the media library's URL import
/// guard: loopback, private, link-local, CGNAT and reserved ranges are refused, the request
/// is pinned to the checked address and made directly (no proxy), redirects are refused.
#[derive(Debug, Clone)]
pub struct PublicOnlyFetch {
    timeout_seconds: u64,
    allowed_hosts: Vec<String>,
}

impl Default for PublicOnlyFetch {
    fn default() -> Self {
        Self::new()
    }
}

impl PublicOnlyFetch {
    /// Any public host, 30 seconds per download.
    #[must_use]
    pub fn new() -> Self {
        Self {
            timeout_seconds: 30,
            allowed_hosts: Vec::new(),
        }
    }

    /// Seconds a download (its DNS lookup included) may take.
    #[must_use]
    pub fn timeout_seconds(mut self, seconds: u64) -> Self {
        self.timeout_seconds = seconds;
        self
    }

    /// Only hosts matching these patterns (`*.example.com`); empty: any public host.
    #[must_use]
    pub fn allowed_hosts(mut self, hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.allowed_hosts = hosts.into_iter().map(Into::into).collect();
        self
    }
}

#[async_trait]
impl FetchRemote for PublicOnlyFetch {
    async fn fetch(&self, url: &Url, max_size: u64) -> Result<RemoteFile, RemoteError> {
        use super::media::url_import::{ImportError, download, host_allowed};
        if !host_allowed(url, &self.allowed_hosts) {
            return Err(RemoteError::Blocked);
        }
        match download(url, max_size, self.timeout_seconds, |_| true).await {
            Ok((content_type, bytes)) => Ok(RemoteFile {
                content_type,
                bytes,
            }),
            Err(ImportError::BlockedUrl) => Err(RemoteError::Blocked),
            Err(ImportError::FileTooLarge) => Err(RemoteError::TooLarge),
            Err(_) => Err(RemoteError::Failed),
        }
    }
}

/// A tool call's failure: one the agent can fix (its message goes back verbatim), or the
/// panel's own error, answered by its status.
#[derive(Debug)]
pub(crate) enum ToolError {
    Agent(String),
    Admin(AdminError),
}

impl From<AdminError> for ToolError {
    fn from(err: AdminError) -> Self {
        Self::Admin(err)
    }
}

impl From<serde_json::Error> for ToolError {
    fn from(err: serde_json::Error) -> Self {
        Self::Admin(err.into())
    }
}

pub(crate) type ToolResult<T = Value> = Result<T, ToolError>;

/// An agent error with a formatted message.
macro_rules! agent_err {
    ($($arg:tt)*) => {
        $crate::server::mcp::ToolError::Agent(format!($($arg)*))
    };
}
pub(crate) use agent_err;
