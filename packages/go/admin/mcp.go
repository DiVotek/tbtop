package admin

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"regexp"
	"slices"
	"strings"

	"go.laravel.com/routing"
	"go.laravel.com/web"
)

// MCP is the panel's MCP server: search, query and execute tools over the
// panel's pages, acting as the user Authenticate returns. Its auth replaces the
// panel's session: mount it with MCPRoutes outside the web group (no CSRF).
type MCP struct {
	// Authenticate is the user the agent acts as, from its token; nil answers 401.
	// Repeat the panel's role checks here; a page's own rule stays in Authorize.
	Authenticate func(r *web.Request) any
	// WithUser puts the authenticated user where the host's own code reads it, e.g.
	// auth.WithUser(ctx, user.(*models.User)): the MCP route has no session.
	WithUser func(ctx context.Context, user any) context.Context
	// Path is under the panel prefix; default "mcp".
	Path string
	// AllowedOrigins are browser origins that may call the endpoint; a request
	// without Origin passes.
	AllowedOrigins []string
	// FetchRemote downloads the {url} an agent sends for an upload field; nil keeps
	// upload fields off MCP. It owns the SSRF policy (see FetchRemote).
	FetchRemote FetchRemote
	// Report receives unexpected tool failures; default slog. The agent gets a generic message.
	Report func(err error)
}

func (m *MCP) path() string { return strings.Trim(fallbackTo(m.Path, "mcp"), "/") }

func (m *MCP) report(err error) {
	if m.Report != nil {
		m.Report(err)

		return
	}
	slog.Error("admin: MCP tool failed", "error", err)
}

// MCPRoutes registers the MCP endpoint, POST {prefix}/{path}. Mount it in a
// group without sessions or CSRF (the host's API group): the agent's token is its auth.
func (p *Panel) MCPRoutes(route *routing.Router) {
	if p.MCP == nil || p.MCP.Authenticate == nil {
		panic("admin: MCPRoutes needs Panel.MCP with Authenticate")
	}
	for _, page := range p.Pages {
		if strings.Trim(page.Path, "/") == p.MCP.path() {
			panic(fmt.Sprintf("admin: page %q collides with the panel's MCP server (path %q)", page.Path, p.MCP.path()))
		}
	}
	route.Any(p.prefix()+"/"+p.MCP.path(), p.serveMCP)
}

type mcpUserKey struct{}

func (p *Panel) serveMCP(r *web.Request) *web.Response {
	if r.Method != http.MethodPost {
		return web.NoContent().WithStatus(http.StatusMethodNotAllowed).WithHeader("Allow", "POST")
	}
	if origin := r.Header.Get("Origin"); origin != "" && !p.originAllowed(origin) {
		return rpcError(nil, -32600, fmt.Sprintf("Origin %q is not allowed for this MCP server.", origin), http.StatusForbidden)
	}
	user := p.MCP.Authenticate(r)
	if isNil(user) {
		return rpcError(nil, -32001, "Unauthenticated.", http.StatusUnauthorized)
	}
	ctx := context.WithValue(r.Context(), mcpUserKey{}, user)
	if p.MCP.WithUser != nil {
		ctx = p.MCP.WithUser(ctx, user)
	}
	r = r.WithContext(ctx)
	raw, err := io.ReadAll(io.LimitReader(r.Body, 16<<20))
	if err != nil {
		return rpcError(nil, -32700, "Invalid JSON-RPC request.", http.StatusOK)
	}

	return p.serveRPC(r, raw)
}

var defaultPort = regexp.MustCompile(`^(http://[^/]+):80$|^(https://[^/]+):443$`)

// normalizeOrigin drops a scheme's default port, as browsers do in Origin.
func normalizeOrigin(origin string) string {
	o := strings.TrimRight(strings.ToLower(origin), "/")

	return defaultPort.ReplaceAllString(o, "$1$2")
}

func (p *Panel) originAllowed(origin string) bool {
	return slices.ContainsFunc(p.MCP.AllowedOrigins, func(allowed string) bool {
		return normalizeOrigin(allowed) == normalizeOrigin(origin)
	})
}

var mcpVersions = []string{"2025-06-18", "2025-03-26", "2024-11-05"}

const mcpInstructions = `An admin panel, acting as the signed-in user with exactly their permissions.
Start with ` + "`search`" + ` to list pages and what each offers; ` + "`search`" + ` with a page (and its params)
for a record page. Read rows with ` + "`query`" + `, then run actions and forms with ` + "`execute`" + `.`

func rpcError(id any, code int, message string, status int) *web.Response {
	return web.JSON(rpcErrorBody(id, code, message)).WithStatus(status)
}

func rpcErrorBody(id any, code int, message string) map[string]any {
	return map[string]any{"jsonrpc": "2.0", "id": id, "error": map[string]any{"code": code, "message": message}}
}

// serveRPC is streamable HTTP, stateless: one JSON-RPC message or a batch,
// answered as JSON; notifications and client responses alone get 202.
func (p *Panel) serveRPC(r *web.Request, raw []byte) *web.Response {
	var parsed any
	if json.Unmarshal(raw, &parsed) != nil {
		return rpcError(nil, -32700, "Invalid JSON-RPC request.", http.StatusOK)
	}
	batch, isBatch := parsed.([]any)
	if !isBatch {
		answer := p.rpcMessage(r, parsed)
		if answer == nil {
			return web.NoContent().WithStatus(http.StatusAccepted)
		}

		return web.JSON(answer)
	}
	if len(batch) == 0 {
		return rpcError(nil, -32600, "Invalid JSON-RPC request.", http.StatusOK)
	}
	answers := []any{}
	for _, message := range batch {
		if answer := p.rpcMessage(r, message); answer != nil {
			answers = append(answers, answer)
		}
	}
	if len(answers) == 0 {
		return web.NoContent().WithStatus(http.StatusAccepted)
	}

	return web.JSON(answers)
}

func (p *Panel) rpcMessage(r *web.Request, raw any) map[string]any {
	message, ok := raw.(map[string]any)
	if !ok || message["jsonrpc"] != "2.0" {
		return rpcErrorBody(nil, -32600, "Invalid JSON-RPC request.")
	}
	method, ok := message["method"].(string)
	if !ok {
		_, hasID := message["id"]
		_, hasResult := message["result"]
		_, hasError := message["error"]
		if hasID && (hasResult || hasError) {
			return nil
		}

		return rpcErrorBody(nil, -32600, "Invalid JSON-RPC request.")
	}
	id, hasID := message["id"]
	if !hasID {
		return nil
	}
	params := bag(message["params"])
	result := func(v any) map[string]any { return map[string]any{"jsonrpc": "2.0", "id": id, "result": v} }
	switch method {
	case "initialize":
		version := mcpVersions[0]
		if asked, ok := params["protocolVersion"].(string); ok && slices.Contains(mcpVersions, asked) {
			version = asked
		}

		return result(map[string]any{
			"protocolVersion": version,
			"capabilities":    map[string]any{"tools": map[string]any{"listChanged": false}},
			"serverInfo":      map[string]any{"name": "Tabletop Admin", "version": "1.0.0"},
			"instructions":    mcpInstructions,
		})
	case "ping":
		return result(map[string]any{})
	case "tools/list":
		return result(map[string]any{"tools": mcpToolList()})
	case "tools/call":
		name, _ := params["name"].(string)
		run, ok := p.mcpTools()[name]
		if !ok {
			return rpcErrorBody(id, -32602, fmt.Sprintf("Unknown tool %q.", name))
		}

		return result(p.mcpAnswer(func() (any, error) { return run(r, bag(params["arguments"])) }))
	}

	return rpcErrorBody(id, -32601, fmt.Sprintf("Method %q not found.", method))
}

// agentError is a tool call the agent can fix; its message goes back verbatim.
type agentError struct{ message string }

func (e *agentError) Error() string { return e.message }

func agentErr(format string, args ...any) error { return &agentError{fmt.Sprintf(format, args...)} }

// mcpAnswer turns outcomes an agent can act on into tool errors with a readable
// message; anything else (and any 5xx) is reported and answered generically.
func (p *Panel) mcpAnswer(work func() (any, error)) map[string]any {
	text := func(v any) map[string]any {
		raw, _ := json.Marshal(v)

		return map[string]any{"content": []any{map[string]any{"type": "text", "text": string(raw)}}}
	}
	fail := func(message string, extra map[string]any) map[string]any {
		body := map[string]any{"message": message}
		for k, v := range extra {
			body[k] = v
		}
		out := text(body)
		out["isError"] = true

		return out
	}
	value, err := work()
	if err == nil {
		return text(value)
	}
	var agent *agentError
	if asAgent(err, &agent) {
		return fail(agent.message, nil)
	}
	var httpErr *HTTPError
	if !asHTTP(err, &httpErr) || httpErr.Status >= 500 {
		p.MCP.report(err)

		return fail("Server error; see the application log.", nil)
	}
	switch {
	case httpErr.Status == 422 && httpErr.Body["errors"] != nil:
		return fail("Validation failed; nothing was run.", map[string]any{"errors": httpErr.Body["errors"]})
	case httpErr.Status == 401:
		return fail("Unauthenticated.", nil)
	case httpErr.Status == 403:
		return fail("Forbidden: "+fallbackTo(httpErr.Message, "This action is unauthorized."), nil)
	}

	return fail(fallbackTo(httpErr.Message, fmt.Sprintf("HTTP %d", httpErr.Status)), nil)
}
