# MCP

Set `mcp` and the panel answers agents at `POST {prefix}/mcp` (stateless
streamable HTTP, JSON-RPC 2.0, batches included). No SDK is involved, so it runs on Workers too.

```ts
createAdmin({
	mcp: {
		authenticate: async (request) => {
			const [scheme, token] = (request.headers.get("authorization") ?? "").split(" ");
			return scheme === "Bearer" && token ? users.byToken(token) : null;
		},
		allowedOrigins: ["https://admin.example.com"],
		report: (error) => logger.error(error),
		// path: "mcp",
	},
});
```

`authenticate` returns the user the agent acts as, or null for a 401. Tokens
are the host's. The session gate does not run for agents, but every page
`authorize`, action gate and validation rule does.

Three tools, the same as the PHP server:

- `search`: an index of pages (executable ids, table names), or one page described: its
  tables, forms, actions and their arguments, with each form's `values` on `values: true`.
- `query`: reads a table with search, filters, sort and paging, or a field's options.
- `execute`: runs an action or submits a form (`id` is `page:name`).

A page's id is its path. Hide a page with `mcp: false` on it, an action with
`.mcp(false)`. A request with an `Origin` header outside `allowedOrigins` gets
403; without `allowedOrigins` every browser origin is refused. A client that
sends no `Origin` (a desktop agent, a CLI) is not a browser page, so the check
lets it through to authentication.

## Files by URL

An agent has no browser to upload through. Give `mcp` a `fetchRemote` and
upload fields take `{"url": "https://…"}` (optionally `name`): the server
fetches the file, checks its size and type against the field, stores it
through the field's `saveUsing()` or its disk, and hands the handler the
stored path, as the upload endpoint would. A multiple upload takes a list
that mixes stored paths and `{url}` entries; a stored file can be kept or
replaced, never dropped.

```ts
mcp: {
	authenticate,
	fetchRemote: (url) => guardedFetch(url, { redirect: "error" }),
},
```

The SSRF policy is the host's: refuse private and link-local ranges, pin the
resolved address, do not follow redirects. A Worker's `fetch()` cannot pin
DNS, so the runtime ships no guard of its own; without `fetchRemote` upload
fields stay in `excludedFields`. So does a file field inside a richtext embed. Media fields take
`{url, alt?, name?}` when the panel has a media library (`media`) and the
user passes its gate; the library's own guarded download fetches them
([Media library](media.md#over-mcp)).

## Codemode: the `run` tool (experimental)

An agent that edits fifty records spends fifty round trips. With `codemode`
the server adds a `run` tool: the agent sends the body of a JavaScript
function, and the script calls the other tools as `admin.search(args)`,
`admin.query(args)` and `admin.execute(args)`. Each answers what the tool
answers, behind the same auth and the same checks; a refusal throws an
`Error` whose message is the tool's JSON answer (`{message, errors?}`). The
tool's description carries a `declare const admin` block typed from the
other tools' input schemas.

```ts
import { quickjsEngine } from "@tbtop/admin/quickjs"; // npm i quickjs-emscripten

mcp: {
	authenticate,
	codemode: { engine: quickjsEngine() }, // timeoutMs 20 000, maxCalls 500 by default
},
```

Every run gets a fresh QuickJS sandbox: no network, files, timers or host
globals, a 64 MiB heap. A run answers `{result, logs, calls}`; a script that
throws or hits a limit answers an error with the same `logs` and `calls`.
The limits stop a script even when it catches the refusal. There is no
transaction: each call takes effect as it returns, so a script stopped
halfway leaves its earlier calls done.

On Cloudflare Workers, which compile no wasm at runtime, pass `module` to
`quickjsEngine()`: a QuickJS async module built from an imported `.wasm`
variant of quickjs-emscripten. Any other sandbox works too: `engine` is a
`CodeEngine` with one `run(code, api, limits)` method.
