//! The MCP endpoint: its route, the Origin check, authentication, and stateless JSON-RPC 2.0
//! over streamable HTTP (one message or a batch, answered as JSON).

use std::sync::Arc;

use laravel::axum::body::{Body, to_bytes};
use laravel::axum::extract::Request as RawRequest;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::routing::Router;
use serde_json::{Map, Value, json};

use crate::error::AdminError;
use crate::server::admin::TabletopAdmin;
use crate::server::signing::UrlSigner;

use super::codemode;
use super::tools::{self, Call};
use super::{McpConfig, McpRequest, McpToolCall, ToolError};

/// Protocol versions this server speaks, newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const BODY_LIMIT: usize = 16 << 20;

const INSTRUCTIONS: &str =
    "An admin panel, acting as the signed-in user with exactly their permissions.
Start with `search` to list pages and what each offers; `search` with a page (and its params)
for a record page. Read rows with `query`, then run actions and forms with `execute`.";

/// The default with `no_panel_tools`: the guide to the panel tools would mislead.
const HOST_INSTRUCTIONS: &str = "An admin panel, acting as the signed-in user with exactly their permissions. Use the tools listed; each says what it does.";

/// One panel's MCP server.
pub(crate) struct Server {
    admin: Arc<TabletopAdmin>,
    config: McpConfig,
}

/// Registers `POST {prefix}/{path}` of every panel with an MCP server on `route` (the `api`
/// group, under its `/api` prefix).
///
/// # Panics
/// When a page sits at the MCP path, or a host tool is unnamed or named twice: the panel
/// would answer the wrong request.
pub(crate) fn register(route: &mut Router, admin: &Arc<TabletopAdmin>) {
    let Some(config) = admin.mcp.clone() else {
        return;
    };
    check(admin, &config);
    let uri = admin.url(&config.path);
    let server = Arc::new(Server {
        admin: Arc::clone(admin),
        config: (*config).clone(),
    });
    route.any(&uri, move |request: RawRequest| {
        let server = Arc::clone(&server);
        async move { server.serve(request).await }
    });
}

fn check(admin: &TabletopAdmin, config: &McpConfig) {
    for page in admin.registered_pages() {
        assert!(
            page.path().trim_matches('/') != config.path,
            "tbtop-admin: page \"{}\" collides with the panel's MCP server (path \"{}\")",
            page.path(),
            config.path
        );
    }
    let mut seen: Vec<&str> = vec!["search", "query", "execute"];
    if config.codemode.is_some() {
        seen.push("run");
    }
    for tool in &config.tools {
        assert!(
            !tool.name.is_empty(),
            "tbtop-admin: an MCP tool needs a name"
        );
        assert!(
            !seen.contains(&tool.name.as_str()),
            "tbtop-admin: MCP tool \"{}\" is declared twice",
            tool.name
        );
        if config.codemode.is_some() {
            let name = codemode::camel(&tool.name);
            if let Some(other) = seen.iter().find(|s| codemode::camel(s) == name) {
                panic!(
                    "tbtop-admin: MCP tools \"{other}\" and \"{}\" are both admin.{name} in the run tool",
                    tool.name
                );
            }
        }
        seen.push(&tool.name);
    }
}

fn rpc_error_body(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn rpc_error(code: i64, message: &str, status: StatusCode) -> Response {
    Json(rpc_error_body(Value::Null, code, message))
        .into_response()
        .with_status(status)
}

fn accepted() -> Response {
    StatusCode::ACCEPTED.into_response()
}

/// Browsers omit a scheme's default port from `Origin`: compare without it.
fn normalize_origin(origin: &str) -> String {
    let origin = origin.trim_end_matches('/').to_ascii_lowercase();
    for (scheme, port) in [("http://", ":80"), ("https://", ":443")] {
        if origin.starts_with(scheme)
            && let Some(host) = origin.strip_suffix(port)
            && !host[scheme.len()..].contains('/')
        {
            return host.to_string();
        }
    }
    origin
}

impl Server {
    fn origin_allowed(&self, origin: &str) -> bool {
        let origin = normalize_origin(origin);
        self.config
            .allowed_origins
            .iter()
            .any(|allowed| normalize_origin(allowed) == origin)
    }

    async fn serve(&self, raw: RawRequest) -> Response {
        if raw.method() != laravel::axum::http::Method::POST {
            return StatusCode::METHOD_NOT_ALLOWED
                .into_response()
                .with_header("allow", "POST");
        }
        let (parts, body) = raw.into_parts();
        let headers = parts.headers.clone();
        if let Some(origin) = headers.get("origin").and_then(|v| v.to_str().ok())
            && !origin.is_empty()
            && !self.origin_allowed(origin)
        {
            return rpc_error(
                -32600,
                &format!("Origin \"{origin}\" is not allowed for this MCP server."),
                StatusCode::FORBIDDEN,
            );
        }
        let request = Request::from_http(laravel::axum::http::Request::from_parts(
            parts,
            Body::empty(),
        ));
        let mcp_request = McpRequest {
            headers,
            ip: request.ip(),
        };
        let user = match (self.config.authenticate)(mcp_request.clone()).await {
            Ok(Some(user)) => user,
            Ok(None) => return rpc_error(-32001, "Unauthenticated.", StatusCode::UNAUTHORIZED),
            Err(err) => {
                self.config.report_failure(&err);
                return rpc_error(-32603, "Internal error.", StatusCode::INTERNAL_SERVER_ERROR);
            }
        };
        if let Some(gate) = &self.admin.gate {
            match gate.allows(&user).await {
                Ok(true) => {}
                Ok(false) => return rpc_error(-32001, "Forbidden.", StatusCode::FORBIDDEN),
                Err(err) if matches!(err.status_code(), 401 | 403) => {
                    let status =
                        StatusCode::from_u16(err.status_code()).unwrap_or(StatusCode::FORBIDDEN);
                    return rpc_error(-32001, &err.to_string(), status);
                }
                Err(err) => {
                    self.config.report_failure(&err);
                    return rpc_error(-32603, "Internal error.", StatusCode::INTERNAL_SERVER_ERROR);
                }
            }
        }
        let signer = request
            .encrypter()
            .ok()
            .and_then(|e| UrlSigner::new(e.keys().map(<[u8]>::to_vec)));
        let read_only = self
            .config
            .read_only
            .as_ref()
            .is_some_and(|f| f(&mcp_request, &user));
        let Ok(bytes) = to_bytes(body, BODY_LIMIT).await else {
            return rpc_error(-32700, "Invalid JSON-RPC request.", StatusCode::OK);
        };
        let call = Call {
            admin: Arc::clone(&self.admin),
            config: &self.config,
            user,
            signer,
            read_only,
            request: mcp_request.clone(),
        };
        let gate = self.admin.gate.clone();
        crate::auth::with_auth(
            None,
            gate,
            mcp_request.ip,
            None,
            self.serve_rpc(&call, &bytes),
        )
        .await
    }

    async fn serve_rpc(&self, call: &Call<'_>, raw: &[u8]) -> Response {
        let Ok(parsed) = serde_json::from_slice::<Value>(raw) else {
            return rpc_error(-32700, "Invalid JSON-RPC request.", StatusCode::OK);
        };
        let Value::Array(batch) = parsed else {
            return match self.message(call, parsed).await {
                Some(answer) => Json(answer).into_response(),
                None => accepted(),
            };
        };
        if batch.is_empty() {
            return rpc_error(-32600, "Invalid JSON-RPC request.", StatusCode::OK);
        }
        let mut answers = Vec::new();
        for message in batch {
            if let Some(answer) = self.message(call, message).await {
                answers.push(answer);
            }
        }
        if answers.is_empty() {
            return accepted();
        }
        Json(Value::Array(answers)).into_response()
    }

    /// One JSON-RPC message's answer; `None` for a notification or a client's response.
    async fn message(&self, call: &Call<'_>, raw: Value) -> Option<Value> {
        let Value::Object(message) = raw else {
            return Some(rpc_error_body(
                Value::Null,
                -32600,
                "Invalid JSON-RPC request.",
            ));
        };
        if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return Some(rpc_error_body(
                Value::Null,
                -32600,
                "Invalid JSON-RPC request.",
            ));
        }
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            let response = message.contains_key("id")
                && (message.contains_key("result") || message.contains_key("error"));
            return (!response)
                .then(|| rpc_error_body(Value::Null, -32600, "Invalid JSON-RPC request."));
        };
        let id = message.get("id")?.clone();
        let params = object(message.get("params"));
        let result = |value: Value| json!({ "jsonrpc": "2.0", "id": id, "result": value });
        Some(match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                let version = asked
                    .filter(|v| VERSIONS.contains(v))
                    .unwrap_or(VERSIONS[0]);
                result(json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "Tabletop Admin", "version": "1.0.0" },
                    "instructions": self.instructions(),
                }))
            }
            "ping" => result(json!({})),
            "tools/list" => result(json!({ "tools": self.list(call) })),
            "tools/call" => {
                let name = params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let args = object(params.get("arguments"));
                if name == "run"
                    && let Some(codemode) = &self.config.codemode
                {
                    let code = args.get("code").and_then(Value::as_str).unwrap_or_default();
                    let answered = match codemode.start(code, &self.direct(call)) {
                        Err(refusal) => refusal,
                        Ok(mut script) => {
                            while let Some(host) = script.next().await {
                                let until = tokio::time::Instant::from_std(host.deadline());
                                let running = self.call(call, &host.name, host.args());
                                // Past the deadline the script has stopped waiting: drop the call.
                                let Ok(outcome) = tokio::time::timeout_at(until, running).await
                                else {
                                    continue;
                                };
                                let name = host.name.clone();
                                host.reply(&self.answer(outcome.unwrap_or_else(|| {
                                    Err(ToolError::Agent(format!("Unknown tool \"{name}\".")))
                                })));
                            }
                            script.finish().await
                        }
                    };
                    return Some(result(answered));
                }
                match self.call(call, name, args).await {
                    None => {
                        rpc_error_body(id.clone(), -32602, &format!("Unknown tool \"{name}\"."))
                    }
                    Some(outcome) => result(self.answer(outcome)),
                }
            }
            _ => rpc_error_body(
                id.clone(),
                -32601,
                &format!("Method \"{method}\" not found."),
            ),
        })
    }

    fn instructions(&self) -> &str {
        match (&self.config.instructions, self.config.no_panel_tools) {
            (Some(text), _) => text,
            (None, true) => HOST_INSTRUCTIONS,
            (None, false) => INSTRUCTIONS,
        }
    }

    /// The tools a caller sees: the panel's, then the host's, then `run` (whose script reaches
    /// the others); a read-only caller sees only those that change nothing.
    fn list(&self, call: &Call<'_>) -> Vec<Value> {
        let mut tools = self.direct(call);
        if let Some(codemode) = &self.config.codemode {
            let run = codemode.entry(&tools);
            tools.push(run);
        }
        tools
    }

    /// The tools a caller may call one by one: everything but `run`.
    fn direct(&self, call: &Call<'_>) -> Vec<Value> {
        let mut out = Vec::new();
        if !self.config.no_panel_tools {
            out.extend(
                tools::list()
                    .into_iter()
                    .filter(|tool| !(call.read_only && tool["name"] == "execute")),
            );
        }
        for tool in &self.config.tools {
            if call.read_only && !tool.read_only {
                continue;
            }
            out.push(json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": tool.input_schema,
                "annotations": { "readOnlyHint": tool.read_only },
            }));
        }
        out
    }

    /// Runs a host or panel tool; `None` when no tool has that name.
    async fn call(
        &self,
        call: &Call<'_>,
        name: &str,
        args: Map<String, Value>,
    ) -> Option<Result<Value, ToolError>> {
        let refused = || {
            Some(Err(ToolError::Agent(format!(
                "Tool \"{name}\" changes data, and this caller may only read."
            ))))
        };
        if let Some(tool) = self.config.tools.iter().find(|t| t.name == name) {
            if call.read_only && !tool.read_only {
                return refused();
            }
            let outcome = (tool.call)(McpToolCall {
                user: call.user.clone(),
                headers: call.request.headers.clone(),
                arguments: args,
            })
            .await;
            return Some(outcome.map_err(ToolError::Admin));
        }
        if self.config.no_panel_tools {
            return None;
        }
        match name {
            "search" => Some(tools::search(call, &args).await),
            "query" => Some(tools::query(call, &args).await),
            "execute" if call.read_only => refused(),
            "execute" => Some(tools::execute(call, &args).await),
            _ => None,
        }
    }

    /// A tool's outcome as MCP content: errors the agent can act on keep their message;
    /// anything else (any 5xx) is reported and answered generically.
    fn answer(&self, outcome: Result<Value, ToolError>) -> Value {
        let text =
            |value: &Value| json!({ "content": [{ "type": "text", "text": value.to_string() }] });
        let fail = |body: Value| {
            let mut out = text(&body);
            out["isError"] = Value::Bool(true);
            out
        };
        let message = |m: &str| fail(json!({ "message": m }));
        let err = match outcome {
            Ok(value) => return text(&value),
            Err(ToolError::Agent(m)) => return message(&m),
            Err(ToolError::Admin(err)) => err,
        };
        match &err {
            AdminError::Validation(errors) => fail(json!({
                "message": "Validation failed; nothing was run.",
                "errors": errors,
            })),
            AdminError::Unauthenticated(_) => message("Unauthenticated."),
            AdminError::Forbidden(m) => message(&format!(
                "Forbidden: {}",
                if m.is_empty() {
                    "This action is unauthorized."
                } else {
                    m
                }
            )),
            _ if err.status_code() < 500 => message(
                err.to_body()["message"]
                    .as_str()
                    .unwrap_or("Request refused."),
            ),
            _ => {
                self.config.report_failure(&err);
                message("Server error; see the application log.")
            }
        }
    }
}

/// `value` as an object; anything else is an empty one.
pub(crate) fn object(value: Option<&Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_origin;

    #[test]
    fn default_ports_are_dropped_from_origins() {
        assert_eq!(
            normalize_origin("https://A.example.com:443/"),
            "https://a.example.com"
        );
        assert_eq!(
            normalize_origin("http://a.example.com:80"),
            "http://a.example.com"
        );
        assert_eq!(
            normalize_origin("http://a.example.com:443"),
            "http://a.example.com:443"
        );
        assert_eq!(
            normalize_origin("https://a.example.com:8443"),
            "https://a.example.com:8443"
        );
    }
}
