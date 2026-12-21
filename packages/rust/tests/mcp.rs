//! The panel's MCP server: JSON-RPC over `POST /api/{prefix}/mcp`, its auth, Origin check
//! and read-only callers, and the `search`, `query` and `execute` tools over real pages —
//! the same refusals and answers as the PHP, Node and Go servers.

mod support;

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use tbtop_admin::prelude::*;
use tbtop_admin::server::{RemoteError, RemoteFile};
use url::Url;

const TOKEN: &str = "Bearer agent-token";
const READER: &str = "Bearer reader-token";

/// What the handlers saw, for the assertions.
type Seen = Arc<Mutex<Vec<Value>>>;

struct PostsPage {
    seen: Seen,
}

#[async_trait]
impl Page for PostsPage {
    fn path(&self) -> &str {
        "posts"
    }

    fn title(&self) -> &str {
        "Posts"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let seen = Arc::clone(&self.seen);
        let publish = s
            .action("publish")
            .label("Publish")
            .on_row(move |ctx: RowCtx| {
                let seen = Arc::clone(&seen);
                async move {
                    seen.lock().unwrap().push(json!({ "row": ctx.row }));
                    let key = ctx
                        .row
                        .and_then(|r| r.get("_key").cloned())
                        .unwrap_or_default();
                    Ok(Effects::new().redirect(format!("/admin/posts/{key}/edit")))
                }
            });
        let seen = Arc::clone(&self.seen);
        let archive = s.action("archive").on_selection(move |ctx: SelectionCtx| {
            let seen = Arc::clone(&seen);
            async move {
                seen.lock()
                    .unwrap()
                    .push(json!({ "selection": ctx.selection }));
                Ok(Effects::new().notify("Archived"))
            }
        });
        let hidden = s
            .action("secret")
            .mcp(false)
            .on_row(|_: RowCtx| async { Ok(Effects::new()) });
        let seen = Arc::clone(&self.seen);
        let save = s
            .action("create")
            .label("Create")
            .on_form(move |ctx: ActionCtx| {
                let seen = Arc::clone(&seen);
                async move {
                    seen.lock().unwrap().push(json!({ "created": ctx.form }));
                    Ok(Effects::new().close_modal())
                }
            });
        let body = s
            .form("draft", (s.text("title").required(), save))
            .into_node();
        let new_post = s
            .action("new")
            .label("New post")
            .modal("New post", Some(body), None);
        let table = s
            .table("posts")
            .columns([
                Column::new("title").label("Title").sortable().searchable(),
                Column::new("status"),
            ])
            .filters([s.in_filter("status")])
            .row_actions([publish, hidden])
            .bulk_actions([archive])
            .header_actions([export_action("posts"), new_post]);
        Ok(s.stack((table,)))
    }
}

struct EditPostPage {
    seen: Seen,
}

#[async_trait]
impl Page for EditPostPage {
    fn path(&self) -> &str {
        "posts/{post}/edit"
    }

    fn title(&self) -> &str {
        "Edit post"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        let post = s.ctx.param("post").unwrap_or_default().to_string();
        let seen = Arc::clone(&self.seen);
        let form = s
            .form(
                "post",
                (
                    s.text("title").label("Title").required().max(20),
                    s.upload("cover").accept("image/*"),
                    s.password("secret"),
                ),
            )
            .record(json!({ "title": format!("Post {post}"), "cover": "uploads/old.png", "secret": "x" }))
            .on_submit(move |ctx: FormSubmitCtx| {
                let seen = Arc::clone(&seen);
                async move {
                    seen.lock().unwrap().push(Value::Object(ctx.data));
                    Ok(Effects::new().notify("Saved"))
                }
            });
        Ok(s.stack((form,)))
    }
}

struct GatedPage;

#[async_trait]
impl Page for GatedPage {
    fn path(&self) -> &str {
        "billing"
    }

    fn title(&self) -> &str {
        "Billing"
    }

    fn can_view(&self, _ctx: &RenderContext) -> bool {
        false
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.display_text("Billing"),)))
    }
}

struct HiddenPage;

#[async_trait]
impl Page for HiddenPage {
    fn path(&self) -> &str {
        "internal"
    }

    fn title(&self) -> &str {
        "Internal"
    }

    fn mcp(&self) -> bool {
        false
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.display_text("Internal"),)))
    }
}

/// A fetcher serving fixed bytes per URL, recording each fetch.
#[derive(Clone, Default)]
struct FakeFetch {
    fetched: Arc<Mutex<Vec<String>>>,
}

const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d,
];

#[async_trait]
impl FetchRemote for FakeFetch {
    async fn fetch(&self, url: &Url, _max_size: u64) -> Result<RemoteFile, RemoteError> {
        self.fetched.lock().unwrap().push(url.to_string());
        match url.path() {
            "/cover.png" => Ok(RemoteFile {
                content_type: Some("image/png".into()),
                bytes: PNG.to_vec(),
            }),
            "/page.html" => Ok(RemoteFile {
                content_type: Some("text/html".into()),
                bytes: b"<html></html>".to_vec(),
            }),
            _ => Err(RemoteError::Failed),
        }
    }
}

fn rows() -> Vec<Map<String, Value>> {
    [
        (1, "Alpha", "published"),
        (2, "Beta", "draft"),
        (3, "Gamma", "published"),
    ]
    .into_iter()
    .map(|(id, title, status)| {
        json!({ "id": id, "title": title, "status": status })
            .as_object()
            .unwrap()
            .clone()
    })
    .collect()
}

struct Harness {
    app: laravel::Application,
    seen: Seen,
    fetched: Arc<Mutex<Vec<String>>>,
}

fn harness(configure: impl FnOnce(McpConfig) -> McpConfig) -> Harness {
    let seen: Seen = Arc::default();
    let fetch = FakeFetch::default();
    let fetched = Arc::clone(&fetch.fetched);
    let config = McpConfig::new(|request: McpRequest| async move {
        Ok(match request.bearer_token() {
            Some("agent-token") => Some(AuthUser::new("1", "Agent", "agent@example.com")),
            Some("reader-token") => Some(AuthUser::new("2", "Reader", "reader@example.com")),
            _ => None,
        })
    })
    .allowed_origins(["https://admin.example.com"])
    .read_only(|request, _| request.bearer_token() == Some("reader-token"))
    .fetch_remote(fetch);
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .driver(Arc::new(InMemoryDriver::new().with_table("posts", rows())))
        .page(PostsPage {
            seen: Arc::clone(&seen),
        })
        .page(EditPostPage {
            seen: Arc::clone(&seen),
        })
        .page(GatedPage)
        .page(HiddenPage)
        .page(LoginPage::new())
        .mcp(configure(config));
    Harness {
        app: support::app([admin]),
        seen,
        fetched,
    }
}

impl Harness {
    async fn rpc(&self, auth: &str, body: Value) -> laravel::testing::TestResponse {
        self.app
            .post("/api/admin/mcp")
            .header("authorization", auth)
            .json(body)
            .await
    }

    /// A tool's answer: its JSON payload and whether it is an error.
    async fn tool(&self, auth: &str, name: &str, arguments: Value) -> (Value, bool) {
        let res = self
            .rpc(auth, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } }))
            .await;
        res.assert_status(200);
        let result = &res.json()["result"];
        let text = result["content"][0]["text"].as_str().expect("text content");
        (
            serde_json::from_str(text).expect("JSON content"),
            result["isError"] == json!(true),
        )
    }

    async fn ok(&self, name: &str, arguments: Value) -> Value {
        let (value, failed) = self.tool(TOKEN, name, arguments).await;
        assert!(!failed, "{name} failed: {value}");
        value
    }

    async fn refused(&self, name: &str, arguments: Value) -> String {
        let (value, failed) = self.tool(TOKEN, name, arguments).await;
        assert!(failed, "{name} should fail: {value}");
        value["message"].as_str().unwrap_or_default().to_string()
    }
}

#[tokio::test]
async fn initialize_and_tools_list_describe_the_server() {
    let h = harness(|c| c);
    let init = h
        .rpc(TOKEN, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }))
        .await;
    init.assert_status(200);
    let result = &init.json()["result"];
    assert_eq!(result["protocolVersion"], "2025-03-26");
    assert_eq!(result["serverInfo"]["name"], "Tabletop Admin");
    assert!(
        result["instructions"]
            .as_str()
            .unwrap()
            .contains("`search`")
    );

    let list = h
        .rpc(
            TOKEN,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        )
        .await;
    let tools = list.json();
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["search", "query", "execute"]);
}

#[tokio::test]
async fn auth_and_origin_belong_to_the_mcp_route() {
    let h = harness(|c| c);
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    h.rpc("Bearer wrong", ping.clone()).await.assert_status(401);
    h.app
        .post("/api/admin/mcp")
        .json(ping.clone())
        .await
        .assert_status(401);
    let foreign = h
        .app
        .post("/api/admin/mcp")
        .header("authorization", TOKEN)
        .header("origin", "https://evil.example")
        .json(ping.clone())
        .await;
    foreign.assert_status(403);
    assert_eq!(foreign.json()["error"]["code"], -32600);
    h.app
        .post("/api/admin/mcp")
        .header("authorization", TOKEN)
        .header("origin", "https://admin.example.com:443")
        .json(ping)
        .await
        .assert_status(200);
}

#[tokio::test]
async fn notifications_get_202_and_unknown_methods_and_tools_are_errors() {
    let h = harness(|c| c);
    h.rpc(
        TOKEN,
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    )
    .await
    .assert_status(202);
    let unknown = h
        .rpc(
            TOKEN,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" }),
        )
        .await;
    assert_eq!(unknown.json()["error"]["code"], -32601);
    let tool = h
        .rpc(TOKEN, json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "nope" } }))
        .await;
    assert_eq!(tool.json()["error"]["code"], -32602);
    let batch = h
        .rpc(
            TOKEN,
            json!([
                { "jsonrpc": "2.0", "id": "a", "method": "ping" },
                { "jsonrpc": "2.0", "method": "notifications/initialized" },
                { "jsonrpc": "2.0", "id": "b", "method": "ping" },
            ]),
        )
        .await;
    let answers = batch.json();
    assert_eq!(answers.as_array().unwrap().len(), 2);
    assert_eq!(answers[0]["id"], "a");
    assert_eq!(answers[1]["id"], "b");
    h.rpc(TOKEN, json!([{ "jsonrpc": "2.0", "id": 9, "result": {} }]))
        .await
        .assert_status(202);
}

#[tokio::test]
async fn the_index_lists_what_the_user_may_open() {
    let h = harness(|c| c);
    let index = h.ok("search", json!({})).await;
    let pages = index["pages"].as_array().unwrap();
    let ids: Vec<&str> = pages.iter().map(|p| p["page"].as_str().unwrap()).collect();
    // Gated, public (login) and mcp() == false pages are absent.
    assert_eq!(ids, ["posts", "posts/{post}/edit"]);
    assert_eq!(pages[0]["tables"], json!(["posts"]));
    let executables: Vec<&str> = pages[0]["executables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        executables,
        ["posts:archive", "posts:create", "posts:publish"]
    );
    assert_eq!(pages[1]["params"], json!(["post"]));
}

#[tokio::test]
async fn a_table_page_lists_its_actions_and_what_the_table_accepts() {
    let h = harness(|c| c);
    let page = h.ok("search", json!({ "page": "posts" })).await;
    let publish = &page["executables"][2];
    assert_eq!(publish["id"], "posts:publish");
    assert_eq!(publish["needs"], json!(["row"]));
    assert_eq!(publish["table"], "posts");
    assert_eq!(publish["label"], "Publish");
    let table = &page["tables"][0];
    assert_eq!(table["sortable"], json!(["title"]));
    assert_eq!(table["search"], json!(["title"]));
    assert_eq!(table["filters"][0]["name"], "status");
    assert_eq!(table["pagination"]["options"], json!([10, 25, 50, 100]));
    // The export button is a client handler: excluded, with why; mcp(false) is absent.
    assert_eq!(page["excluded"][0]["id"], "posts:export");
    assert!(page.to_string().contains("client-only custom action"));
    assert!(!page.to_string().contains("posts:secret"));

    assert!(
        h.refused("search", json!({ "page": "billing" }))
            .await
            .starts_with("Forbidden")
    );
    assert!(
        h.refused("search", json!({ "page": "internal" }))
            .await
            .contains("Unknown page")
    );
    assert!(
        h.refused("search", json!({ "page": "posts/{post}/edit" }))
            .await
            .contains("needs params: post")
    );
}

#[tokio::test]
async fn a_record_page_describes_its_form_and_values_on_request() {
    let h = harness(|c| c);
    let page = h
        .ok(
            "search",
            json!({ "page": "posts/{post}/edit", "params": { "post": "7" }, "values": true }),
        )
        .await;
    let form = &page["executables"][0];
    assert_eq!(form["id"], "posts/{post}/edit:post");
    assert_eq!(form["kind"], "form");
    let title = &form["fields"][0];
    assert_eq!(title["name"], "title");
    assert!(
        title["rules"]
            .as_array()
            .unwrap()
            .contains(&json!("required"))
    );
    assert_eq!(form["fields"][1]["value"], "{url}");
    assert_eq!(form["fields"][1]["accept"], json!(["image/*"]));
    // A password's stored value never shows.
    assert_eq!(
        form["values"],
        json!({ "title": "Post 7", "cover": "uploads/old.png" })
    );
}

#[tokio::test]
async fn query_reads_rows_and_refuses_what_search_does_not_list() {
    let h = harness(|c| c);
    let rows = h
        .ok("query", json!({ "page": "posts", "table": "posts", "sort": "title", "dir": "desc", "filters": { "status": "published" } }))
        .await;
    assert_eq!(rows["total"], 2);
    assert_eq!(rows["data"][0]["title"], "Gamma");
    assert_eq!(rows["data"][0]["_key"], 3);

    let refuse = |args: Value| {
        let h = &h;
        async move { h.refused("query", args).await }
    };
    assert!(
        refuse(json!({ "page": "posts", "table": "posts", "sort": "status" }))
            .await
            .contains("Unknown sort")
    );
    assert!(
        refuse(json!({ "page": "posts", "table": "posts", "filters": { "secret": 1 } }))
            .await
            .contains("Unknown filter")
    );
    assert!(
        refuse(json!({ "page": "posts", "table": "posts", "perPage": 7 }))
            .await
            .contains("is not one of 10, 25, 50, 100")
    );
    assert!(
        refuse(json!({ "page": "posts", "table": "nope" }))
            .await
            .contains("no query")
    );
    assert!(
        refuse(json!({ "page": "posts", "table": "posts", "filter": "status" }))
            .await
            .contains("no dynamic options")
    );
}

#[tokio::test]
async fn a_row_action_runs_on_the_row_and_says_where_a_redirect_goes() {
    let h = harness(|c| c);
    let rows = h
        .ok("query", json!({ "page": "posts", "table": "posts" }))
        .await;
    let row = rows["data"][1].clone();
    let done = h
        .ok("execute", json!({ "id": "posts:publish", "row": row }))
        .await;
    assert_eq!(done["ok"], true);
    let effect = &done["effects"][0];
    assert_eq!(effect["kind"], "redirect");
    assert_eq!(effect["page"], "posts/{post}/edit");
    assert_eq!(effect["params"], json!({ "post": "2" }));
    assert_eq!(h.seen.lock().unwrap()[0]["row"]["_key"], 2);

    let bulk = h
        .ok(
            "execute",
            json!({ "id": "posts:archive", "selection": ["1", "3"] }),
        )
        .await;
    assert_eq!(bulk["effects"][0]["kind"], "notify");
    assert_eq!(h.seen.lock().unwrap()[1]["selection"], json!([1, 3]));
}

#[tokio::test]
async fn a_call_missing_what_the_action_needs_runs_nothing() {
    let h = harness(|c| c);
    assert!(
        h.refused("execute", json!({ "id": "posts:publish" }))
            .await
            .contains("needs row")
    );
    assert!(
        h.refused("execute", json!({ "id": "posts:archive" }))
            .await
            .contains("needs selection")
    );
    assert!(
        h.refused(
            "execute",
            json!({ "id": "posts:secret", "row": { "_key": 1 } })
        )
        .await
        .contains("not executable")
    );
    assert!(
        h.refused("execute", json!({ "id": "posts:export" }))
            .await
            .contains("not executable")
    );
    assert!(
        h.refused("execute", json!({ "id": "posts:nope" }))
            .await
            .contains("Unknown executable")
    );
    assert!(h.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_form_validates_first_then_answers_its_effects() {
    let h = harness(|c| c);
    let at = json!({ "post": "7" });
    let (invalid, failed) = h
        .tool(
            TOKEN,
            "execute",
            json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "" } }),
        )
        .await;
    assert!(failed);
    assert_eq!(invalid["message"], "Validation failed; nothing was run.");
    assert!(invalid["errors"]["title"].is_array());
    assert!(h.seen.lock().unwrap().is_empty());

    let saved = h
        .ok("execute", json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "New", "cover": "uploads/old.png" } }))
        .await;
    assert_eq!(saved["effects"][0]["kind"], "notify");
    assert_eq!(h.seen.lock().unwrap()[0]["title"], "New");
}

#[tokio::test]
async fn an_upload_takes_a_url_the_server_fetches_and_stores() {
    let h = harness(|c| c);
    let at = json!({ "post": "7" });
    let saved = h
        .ok("execute", json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "New", "cover": { "url": "https://files.example.com/cover.png" } } }))
        .await;
    assert_eq!(saved["ok"], true);
    let cover = h.seen.lock().unwrap()[0]["cover"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        cover.starts_with("uploads/") && cover.ends_with(".png"),
        "{cover}"
    );

    // A type the field refuses, a failed download, a swapped path: named, nothing runs.
    let html = h
        .refused("execute", json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "x", "cover": { "url": "https://files.example.com/page.html" } } }))
        .await;
    assert!(html.starts_with("cover: "), "{html}");
    let failed = h
        .refused("execute", json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "x", "cover": { "url": "https://files.example.com/missing.png" } } }))
        .await;
    assert!(failed.contains("Could not download"), "{failed}");
    let swapped = h
        .refused("execute", json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "x", "cover": "uploads/other.png" } }))
        .await;
    assert!(swapped.contains("cover"), "{swapped}");
    let local = h
        .refused("execute", json!({ "id": "posts/{post}/edit:post", "params": at, "form": { "title": "x", "cover": { "url": "file:///etc/passwd" } } }))
        .await;
    assert!(local.contains("not allowed"), "{local}");
    assert_eq!(h.seen.lock().unwrap().len(), 1);
    assert_eq!(h.fetched.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn without_fetch_remote_uploads_are_excluded() {
    let h = harness(|_| {
        McpConfig::new(|_| async { Ok(Some(AuthUser::new("1", "Agent", "a@example.com"))) })
    });
    let page = h
        .ok(
            "search",
            json!({ "page": "posts/{post}/edit", "params": { "post": "1" } }),
        )
        .await;
    let form = &page["executables"][0];
    assert_eq!(form["excludedFields"][0]["name"], "cover");
    let refused = h
        .refused("execute", json!({ "id": "posts/{post}/edit:post", "params": { "post": "1" }, "form": { "title": "x", "cover": { "url": "https://files.example.com/cover.png" } } }))
        .await;
    assert!(refused.contains("excludedFields"), "{refused}");
}

#[tokio::test]
async fn a_read_only_caller_sees_and_runs_only_what_changes_nothing() {
    let h = harness(|c| {
        c.tool(
            McpTool::new("stats", "Counts", |call| async move {
                Ok(json!({ "user": call.user.id }))
            })
            .read_only(),
        )
        .tool(McpTool::new("purge", "Deletes", |_| async {
            Ok(json!({ "purged": true }))
        }))
    });
    let list = h
        .rpc(
            READER,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .await;
    let names: Vec<String> = list.json()["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["search", "query", "stats"]);
    let (stats, failed) = h.tool(READER, "stats", json!({})).await;
    assert!(!failed);
    assert_eq!(stats["user"], "2");
    let (purge, failed) = h.tool(READER, "purge", json!({})).await;
    assert!(failed);
    assert!(purge["message"].as_str().unwrap().contains("may only read"));
    let (_, failed) = h
        .tool(
            READER,
            "execute",
            json!({ "id": "posts:archive", "selection": [1] }),
        )
        .await;
    assert!(failed);
    assert!(h.seen.lock().unwrap().is_empty());
    // A full caller still has everything.
    assert_eq!(h.ok("purge", json!({})).await["purged"], true);
}

struct DenyAll;

#[async_trait]
impl PanelGate for DenyAll {
    async fn allows(&self, _user: &AuthUser) -> Result<bool, AdminError> {
        Ok(false)
    }
}

#[tokio::test]
async fn the_panel_gate_refuses_an_agent_it_refuses_a_user() {
    let config =
        McpConfig::new(|_| async { Ok(Some(AuthUser::new("1", "Agent", "a@example.com"))) });
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .page(GatedPage)
        .gate(DenyAll)
        .mcp(config);
    let app = support::app([admin]);
    app.post("/api/admin/mcp")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .await
        .assert_status(403);
}

struct McpPathPage;

#[async_trait]
impl Page for McpPathPage {
    fn path(&self) -> &str {
        "mcp"
    }

    fn title(&self) -> &str {
        "Clash"
    }

    async fn structure(&self, s: &S) -> Result<Node, AdminError> {
        Ok(s.stack((s.display_text("x"),)))
    }
}

#[test]
#[should_panic(expected = "collides with the panel's MCP server")]
fn a_page_at_the_mcp_path_does_not_start() {
    let config = McpConfig::new(|_| async { Ok(None) });
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin"))
        .page(McpPathPage)
        .mcp(config);
    let _ = support::app([admin]);
}

#[test]
#[should_panic(
    expected = "MCP tools \"site_save\" and \"site-save\" are both admin.siteSave in the run tool"
)]
fn tool_names_that_camel_case_alike_do_not_start_with_codemode() {
    let tool = |name: &str| McpTool::new(name, "Saves", |_| async { Ok(json!({})) });
    let config = McpConfig::new(|_| async { Ok(None) })
        .tool(tool("site_save"))
        .tool(tool("site-save"))
        .codemode(Codemode::new());
    let admin = TabletopAdmin::in_memory(PanelConfig::new("admin", "/admin")).mcp(config);
    let _ = support::app([admin]);
}

#[tokio::test]
async fn a_modal_form_action_is_listed_with_its_form_and_validated_when_run() {
    let h = harness(|c| c);
    let page = h.ok("search", json!({ "page": "posts" })).await;
    let create = &page["executables"][1];
    assert_eq!(create["id"], "posts:create");
    assert_eq!(create["needs"], json!(["form"]));
    assert_eq!(create["form"]["form"], "draft");
    assert_eq!(create["form"]["fields"][0]["name"], "title");

    let (invalid, failed) = h
        .tool(
            TOKEN,
            "execute",
            json!({ "id": "posts:create", "form": { "title": "" } }),
        )
        .await;
    assert!(failed);
    assert!(invalid["errors"]["title"].is_array());
    let done = h
        .ok(
            "execute",
            json!({ "id": "posts:create", "form": { "title": "Hi", "extra": 1 } }),
        )
        .await;
    assert_eq!(done["effects"][0]["kind"], "closeModal");
    // Only the form's declared keys reach the handler.
    assert_eq!(
        h.seen.lock().unwrap()[0]["created"],
        json!({ "title": "Hi" })
    );
}

// ---- codemode: the experimental `run` tool ----

/// The raw text of a `run` answer, and whether it is an error.
async fn run(h: &Harness, auth: &str, code: &str) -> (String, bool) {
    let res = h
        .rpc(auth, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "run", "arguments": { "code": code } } }))
        .await;
    res.assert_status(200);
    let result = &res.json()["result"];
    (
        result["content"][0]["text"]
            .as_str()
            .expect("text")
            .to_string(),
        result["isError"] == json!(true),
    )
}

#[tokio::test]
async fn run_is_listed_only_with_codemode_and_typed_from_the_tool_schemas() {
    let names = |h: Harness| async move {
        let list = h
            .rpc(
                TOKEN,
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            )
            .await
            .json();
        list["result"]["tools"].as_array().unwrap().clone()
    };
    assert_eq!(names(harness(|c| c)).await.len(), 3);
    let tools = names(harness(|c| c.codemode(Codemode::new()))).await;
    assert_eq!(tools[3]["name"], "run");
    let description = tools[3]["description"].as_str().unwrap();
    for want in [
        "Experimental. Run JavaScript (ES2020 syntax, synchronous)",
        "20s and 500 calls at most.",
        "  /** Read rows of a table found by search(). */\n  query(args: { columnSearch?: Record<string, any>; deps?: Record<string, any>; dir?: \"asc\" | \"desc\";",
        "tab?: string; table?: string }): any;",
        "selection?: string[] }): any;",
        "declare const console: { log(...v: any[]): void };",
    ] {
        assert!(description.contains(want), "lacks {want:?}:\n{description}");
    }
}

#[tokio::test]
async fn run_calls_the_tools_and_answers_like_node_and_go() {
    let h = harness(|c| c.codemode(Codemode::new()));
    let (text, failed) = run(
        &h,
        TOKEN,
        r#"const rows = admin.query({ page: "posts", table: "posts" }).data;
        admin.execute({ id: "posts:archive", selection: rows.map((r) => String(r._key)) });
        console.log("rows", rows.length, { first: rows[0].title }, "<b>&");
        return { zeta: rows.length, alpha: true };"#,
    )
    .await;
    assert!(!failed, "{text}");
    assert_eq!(
        text,
        r#"{"result":{"zeta":3,"alpha":true},"logs":["rows 3 {\"first\":\"Alpha\"} <b>&"],"calls":2}"#
    );
    assert_eq!(h.seen.lock().unwrap()[0]["selection"], json!([1, 2, 3]));
}

#[tokio::test]
async fn a_refusal_throws_the_tools_json_answer() {
    let h = harness(|c| c.codemode(Codemode::new()));
    let (text, _) = run(
        &h,
        TOKEN,
        r#"try { admin.execute({ id: "posts:publish" }); } catch (error) { return JSON.parse(error.message).message; }"#,
    )
    .await;
    assert!(text.contains("needs row"), "{text}");
}

#[tokio::test]
async fn a_read_only_callers_script_reaches_only_the_read_tools() {
    let h = harness(|c| c.codemode(Codemode::new()));
    let (text, _) = run(
        &h,
        READER,
        "return [typeof admin.execute, typeof admin.query];",
    )
    .await;
    assert_eq!(
        text,
        r#"{"result":["undefined","function"],"logs":[],"calls":0}"#
    );
}

#[tokio::test]
async fn a_failed_script_names_the_calls_that_ran() {
    let h = harness(|c| c.codemode(Codemode::new()));
    let (text, failed) = run(
        &h,
        TOKEN,
        r#"admin.search(); console.log("before"); throw new TypeError("nope");"#,
    )
    .await;
    assert!(failed);
    assert_eq!(
        text,
        r#"{"message":"The script stopped after 1 call: TypeError: nope","logs":["before"],"calls":1}"#
    );
    let (text, _) = run(&h, TOKEN, "admin.query([1]);").await;
    assert!(
        text.contains("TypeError: admin.query() takes an object of arguments."),
        "{text}"
    );
    let (text, failed) = run(&h, TOKEN, "  ").await;
    assert!(failed);
    assert_eq!(text, r#"{"message":"Pass the script as `code`."}"#);
}

#[tokio::test]
async fn the_sandbox_has_no_host_globals() {
    let h = harness(|c| c.codemode(Codemode::new()));
    let (text, _) = run(
        &h,
        TOKEN,
        "return [typeof fetch, typeof require, typeof process, typeof __admin, typeof setTimeout];",
    )
    .await;
    assert_eq!(
        text,
        r#"{"result":["undefined","undefined","undefined","undefined","undefined"],"logs":[],"calls":0}"#
    );
}

#[tokio::test]
async fn the_limits_stop_a_script_even_one_that_catches() {
    let h = harness(|c| {
        c.codemode(
            Codemode::new()
                .max_calls(3)
                .timeout(std::time::Duration::from_millis(300))
                .memory_bytes(2 << 20),
        )
    });
    let (text, failed) = run(
        &h,
        TOKEN,
        "while (true) { try { admin.search(); } catch (e) {} }",
    )
    .await;
    assert!(failed);
    assert!(
        text.contains(
            "\"message\":\"The script stopped after 3 calls: The script made more than 3 calls.\""
        ),
        "{text}"
    );
    let (text, _) = run(&h, TOKEN, "while (true) {}").await;
    assert!(
        text.contains("The script stopped after 0 calls: The script ran out of time."),
        "{text}"
    );
    let (text, _) = run(
        &h,
        TOKEN,
        r#"const a = []; while (true) a.push({ n: a.length, s: "v" + a.length });"#,
    )
    .await;
    assert!(
        text.contains("The script stopped after 0 calls: The script used more than 2 MiB."),
        "{text}"
    );
    let (text, _) = run(&h, TOKEN, r#"console.log("😀".repeat(2001)); return 1;"#).await;
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["logs"][0].as_str().unwrap().chars().count(), 2000);
}

#[tokio::test]
async fn a_tool_call_that_never_answers_stops_at_the_deadline() {
    let h = harness(|c| {
        c.tool(McpTool::new("hang", "Never answers", |_| async {
            std::future::pending::<()>().await;
            Ok(json!({}))
        }))
        .codemode(Codemode::new().timeout(std::time::Duration::from_millis(100)))
    });
    let (text, failed) = run(&h, TOKEN, "admin.hang({}); return 1;").await;
    assert!(failed, "{text}");
    assert_eq!(
        text,
        r#"{"message":"The script stopped after 1 call: The script ran past 0.1s while its last call was still running; that call may still complete.","logs":[],"calls":1}"#
    );
}

#[tokio::test]
async fn run_is_read_only_for_a_read_only_caller() {
    let h = harness(|c| c.codemode(Codemode::new()));
    let hints = |auth: &'static str| {
        let h = &h;
        async move {
            let list = h
                .rpc(
                    auth,
                    json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
                )
                .await
                .json();
            list["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == "run")
                .unwrap()["annotations"]
                .clone()
        }
    };
    assert_eq!(hints(READER).await, json!({ "readOnlyHint": true }));
    assert_eq!(
        hints(TOKEN).await,
        json!({ "readOnlyHint": false, "destructiveHint": true })
    );
}
