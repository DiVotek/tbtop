---
domain: mcp
---

# MCP server (agent access to a panel)

## Decisions

- **Trusted agent, user's rights.** The client is a human-controlled agent (Claude Desktop,
  OpenAI, …) acting under the user's token. The package applies no MCP-specific
  restrictions: the agent can do exactly what the user can do in the UI. Destructive-call
  confirmation is the MCP client's job, driven by tool annotations.
- **Lives in core, opt-in.** `laravel/mcp` is a `suggest` dependency of `tbtop/admin`;
  a panel enables it with `PanelConfig::mcp()`. A separate package was rejected: it would
  freeze `ResolvedPage`, the page registry and the action resolvers as public API for one
  consumer.
- **Auth is the host's; the MCP stack replaces the panel's.** The MCP route runs
  `[SetCurrentPanel, ValidateMcpOrigin, ...PanelConfig::mcp($middleware), SetAdminLocale]` — not the panel's
  `web` + session-guard stack, which rejects bearer tokens (401) and non-browser POSTs
  (419). The host picks stateless token auth (e.g. `auth:sanctum`) and issues tokens.
- **The MCP stack is explicit, never inherited.** `mcp($middleware)` has no default and
  rejects an empty list: the host writes the whole stack, role checks included
  (`['auth:sanctum', 'abilities:tbtop-mcp', 'role:admin']`). A page's own restriction
  belongs in `Page::can()`, which MCP enforces; `Page::middleware()` is transport only.
  Inheriting the panel's middleware minus "transport" (`web`, `auth:*`) was rejected: it
  fails closed, but the package cannot tell transport from access (a custom group, a
  session-bound 2FA check), so the heuristic breaks on the first non-standard host. A
  default of `['auth:sanctum']` was rejected: `->mcp()` read as "configured" while it
  checked no role.
- **Three tools: `search`, `query`, `execute`.** `query` is read-only by construction
  (package code), annotated `readOnlyHint`. `execute` is always `destructiveHint`: actions
  are author-written, so the package cannot tell a delete from an edit and does not try.
  One tool per action was rejected — it floods the agent's context on real panels.
- **Execution invokes the existing controllers in-process, without the panel's
  middleware.** `execute`/`query` build a `Request` matched and bound to the page's
  action/form/table route, with the MCP user on its user resolver, and call
  `ActionController`/`FormSubmitController`/`TableController` directly. Page gates,
  `reachable*` authorization and validation run inside those controllers, so they hold;
  `$ctx->request` is a real, route-bound request. Panel and page middleware do not run.
  A kernel sub-request was rejected (verified): through `web` it needs the package to
  bypass CSRF and inject the panel guard's user, and session-bound host middleware (e.g.
  2FA gates) still fails with a fresh session. Validation failures surface as
  `ValidationException` → error text; a form redirect is the handler's own outcome (no
  middleware can bounce) and is reported as a `redirect` URL; form effects come from the
  `tbtop.effects` flash.
  > Replaces previous decision (see git history)
- **Origin is validated by the package, not left to the host.** The streamable HTTP
  transport requires it and laravel/mcp does not do it. No `Origin` passes (non-browser
  clients); the origin of `app.url` (not the request Host, which DNS
  rebinding controls) and `mcpAllowedOrigins()` pass; anything else is 403.
- **Actions and `onSubmit` forms are one executable kind to the agent.** Ids are
  `{page-slug}:{name}`; route params travel separately as `params`.
- **Two-level discovery.** `search()` is an index: pages, and the executable ids and table
  names of parameterless pages. `search(page, params)` builds that record's tree and
  describes its actions/forms. A form's `values` come only with `values: true`. The
  tree is built per call with no cache — gates are per-user.
  > Replaces previous decision (see git history): the bare listing carried every form, and
  > every form its values; on a real CMS panel two searches were over half an agent's context.
- **Arguments are described, not schematised.** Per field: kind, label, options and the
  Laravel rules (strings; a rule object such as richtext's `EmbedsRule` is passed through
  as `collectRules()` yields it). The server validates
  and returns errors as text; a generated JSON Schema would add a lossy mapping layer the
  agent does not need.
- **`query` returns UI-shaped rows** via `ColumnProjection` (visible columns, formatting,
  record key) with the table's pagination, filters and search. A row action receives that
  row back as `$ctx->row`, exactly as from the browser.
- **Visibility: everything the user can do, minus `->mcp(false)`.** Opt-out on an action
  or a page, server-only — never serialized to the wire. Client-only `custom` handlers
  and the `media` fields of a user `mediaGate()` refuses are excluded from `search` with a
  stated reason.
- **Files arrive as `{url}`.** An `upload`/`media` value may be `{url}` (media: `alt`,
  `name`); `RemoteFiles` fetches it before validation through `UrlFetcher` (SSRF guard,
  size cap, mime from content) and stores it as the browser path would: an upload through
  the field's saver with its path issued to the call's session (`CallSession`: in memory,
  request-scoped, never the app's store), media through `MediaIngest::import()` behind
  `mediaGate()`; at most 20 `{url}` per call, counted before any fetch. Base64 content was rejected: it puts the
  file in the agent's context; a URL keeps it out.
  > Replaces previous decision (see git history): upload and media fields were excluded.
- **A form is unfillable when every field is excluded or a required one is.** Required is
  checked per rule key (`name` or `name.*`): the string `required` without `sometimes` on
  that same key — a multiple upload has `required` on `name` and `sometimes` on `name.*`,
  and still fails without a file. It applies only where the form is validated (`onSubmit`,
  an action without `->withoutValidation()`). `search()` never advertises an executable
  that cannot pass validation; a demo-only fix was rejected. A container's children are
  described and refused under their row name (`sections.*.image`); a required child blocks
  the form only when the container is required or has `minItems`.
- **An excluded field accepts its stored value unchanged.** `values` hands a repeater row
  back whole, upload included; refusing that echo would force the agent to strip keys per
  row. Only a value that differs from `recordData()` at the same path is refused.
- **Richtext is raw Lexical JSON, checked by a node allowlist.** The agent writes what the
  editor stores, copying shapes from `values`. `RichtextDocument` refuses an unknown node
  type or a missing key Lexical reads on import — the browser would drop or fail on them,
  so the save would succeed and the editor break. No defaults are filled in; HTML strings
  are refused (no stored HTML exists). Embed data stays with `EmbedsRule`.
- **`needs` is enforced in `ExecuteTool`, not `ActionController`.** A missing `row`,
  `selection` (empty, or holding anything but keys, counts as missing) or `form`, or a row
  without its `id` (the key the client reads), is refused before the handler runs —
  otherwise `whereKey(null)` reports success. A key is an int or a non-empty string: an
  array `id` would make `whereKey()` a `whereIn` on other rows. The browser always sends what the UI wired; enforcing it in the
  controller would change the HTTP contract for every client.
- **Dynamic options are read through `query`, scoped to an executable.** `query` takes
  `executable` + `field` (or `table` + `filter`) and calls the shared option responders
  with the field found inside that executable's form; `options: "dynamic"` marks exactly
  the fields and filters it serves. A fourth tool was rejected (tool-per-thing, see above);
  calling the HTTP option endpoints was rejected because they find a field by name across
  every form of the page, which ignores `mcp(false)`. A missing `dependsOn` parent is
  refused — the browser never fetches without one.
- **`query` refuses what `search()` does not list.** sort (plus the default-sort field,
  which `search()` lists in `sortable`), perPage, filter names, `columnSearch` columns and
  table-wide search are checked against the same description `search()` produces, after
  the page gate; `dir` must be `asc`/`desc` and search text a string or number, which
  `TableQuery` would otherwise cast or ignore. Checking inside `TableController` was rejected: it would change browser
  behavior for stale URL state. Only arguments that distort the result are refused.
- **Unexpected failures answer generically.** `AnswersAgent` maps validation, authorization,
  authentication, not-found, HTTP 4xx and `AgentError`; anything else and HTTP >= 500 are
  reported and answered `Server error; see the application log.` — laravel/mcp would echo
  the message (SQL, paths) when `app.debug` is on. HTTP exceptions are reported through a
  wrapper, as Laravel never reports them itself.
- **Row and selection stay client input; the threat model is documented, not enforced.**
  `execute` passes `row`/`selection` to the handler as the browser path does. Re-loading
  them would need the table's query scope inside the action, which the package does not
  know for author-written handlers. `docs/ai/wiring.md` → Threat model tells authors to
  re-load and authorize by key, and clients to confirm `execute`.
- **Read and write ship together.** A read-only first phase exists to limit an untrusted
  agent; this one is trusted.
- **No codemode `run` tool in PHP for 1.0.** Node and Go offer an experimental `run` (a JS
  script calling the tools in a sandbox); Rust has it on its port branch. PHP has no JS sandbox that works out of
  the box: FFI QuickJS needs `ffi.enable`, off outside preload and CLI, and V8Js is rare.
  An opt-in FFI engine or a host-plugged engine was set aside until after 1.0 (Max,
  2026-12-21); agents on PHP panels call the three tools directly.
- **Operations registry behind `run` (Go first, experimental).** A package declares an
  operation once, grouped as routes are (`o.Prefix("blog").Describe(…).Middleware(…).Group(…)`,
  `o.Read("list", …)` / `o.Write`, typed input and answer; middleware runs per call, since one
  script makes many calls in one request); the server
  serves it as a function at its path in the `run` sandbox, as a level of the script's
  `describe(path)` (TypeScript printed from the Go types by reflection), and as
  `POST /api/blog/posts/list` by `NewAPI`, a package apart from the MCP server: each has its
  own sign-in, prefix and middleware over the one registry, so a host serves one API for
  several panels' MCP servers, or a public MCP server beside a public API of fewer operations; an API
  belongs to no panel, so its Authenticate and middleware are its whole gate. No MCP tool per operation (tool-per-thing, see above) and one
  discovery way: the `run` description, `describe` and the wrong-name errors come from the
  same registry, so they cannot drift. Lists take one agent filter (`where`: all/any/not over
  `{field, op, value}` on fields the operation declares, related rows as EXISTS), `sort`,
  `fields` and `limit`, not the admin tables' filters: an agent filters by anything, a person
  by a few controls. No server regex: the dialects differ and SQLite has none; the script
  filters with JS. The `run` description changes only when operations are registered, so
  stacks without them keep the same text and answers. With operations, a script's result
  over `Codemode.MaxResultBytes` (64 KiB) answers `{truncated, bytes, head, hint}`, Go
  first: an agent that lists too much
  learns to project or sum in the script, and the answer stays within the model's context.
  An operation from a JSON schema names its answer's Go type with `Op.Returns`, so describe
  types every answer a script reads next instead of `any`; the answer is not checked against
  it at run time, a host test that compares real answers with describe holds the two together.
  A namespace's describe is its index, a line per operation with its type names; an
  operation's (or a list's: `describe(["blog.posts.get", "blog.posts.update"])`) declares it
  whole, the types once. A namespace of 11 operations printed whole was 13 KB the agent
  read to call one of them.
- **The host's Go code calls the same operations (`mcp.NewRegistry`, experimental).** A panel
  page that calls an operation gets its checks and middleware, so a rule is not written once
  for the page and once for the agent. The registry signs nobody in and runs no Gates: the
  page's request already passed them. It takes a number sent as text, since forms and table
  selections send keys so; the MCP and HTTP callers stay strict. A list counts all matches
  only when asked (`total`), because the count is a second query, and only an operation that
  embeds `Counted` offers the key: one that does not count refuses it instead of answering
  without it. `Optional[T]` refuses `null` unless T can hold nil, so an agent cannot zero a
  number by accident.

## Why

Every page is already a machine-readable contract with server-side gates and validation.
Invoking the same controllers keeps one truth for page gates and validation: MCP cannot
drift from the UI there. The deliberate gap is middleware — it belongs to the transport,
and the host owns the MCP transport's stack.
