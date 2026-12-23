package mcp

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"log/slog"
	"net/http"
	"slices"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/internal/agent"
	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/routing"
	"go.laravel.com/web"
)

// APIConfig is an HTTP API of operations: the same registry an MCP server
// runs, served as POST routes, with its own sign-in, prefix and middleware.
// The API and the MCP servers are separate packages: a host serves one
// API for many MCP servers, an MCP server without an API, or a public MCP
// server beside a public API of fewer operations.
type APIConfig struct {
	// Prefix is the routes' segment under the app's /api: "shop" serves
	// /api/shop/blog/posts/list. "" serves /api/blog/posts/list, beside the
	// host's own /api routes: right for the one API of a host whose roots are
	// its packages' names (a cms's /api/cms/…, a shop's /api/ecom/…), where a
	// root never names a host route; give any other API a Prefix.
	Prefix string
	// Authenticate is the user a call acts as, from its token; nil answers 401.
	Authenticate func(r *web.Request) any
	// WithUser puts the user where the host's own code reads it.
	WithUser func(ctx context.Context, user any) context.Context
	// ReadOnly reports a caller who may only read: a write operation is not
	// there for it (404).
	ReadOnly func(r *web.Request, user any) bool
	// AllowedOrigins are browser origins that may call the API; a request
	// without Origin passes.
	AllowedOrigins []string
	// Middleware wraps every operation call of this API, outside the
	// operations' own group middleware: the place for a panel's checks,
	// which the API does not run (see ExampleNewAPI). POST
	// /api/{prefix}/describe runs no middleware: it lists the operations a
	// caller may see by ReadOnly, and a middleware refuses at the call.
	// Config.Middleware and NewRegistry's middleware are separate lists: a
	// rule for every caller goes in the declared Ops (Ops.Middleware).
	Middleware []Middleware
	// Report receives unexpected failures; default slog. The caller gets a
	// generic message.
	Report func(err error)
	// Ops declares the operations (see Ops), as Config.Ops does.
	Ops func(o *Ops)
}

// API is an HTTP API of operations, a laravel.Package. It belongs to no
// panel: Authenticate, ReadOnly and the middleware (the API's and the
// groups') are its whole gate, so repeat there what a panel's gates check.
type API struct {
	config APIConfig
	reg    *registry
}

// NewAPI returns the API config serves.
func NewAPI(config APIConfig) *API { return &API{config: config} }

// Register adds POST /api/{prefix}/{path} for each operation and
// POST /api/{prefix}/describe; two APIs serving one path do not start (the
// router refuses the second route).
func (s *API) Register(app *laravel.Registrar) error {
	if s.config.Authenticate == nil {
		return errors.New("mcp: APIConfig.Authenticate is required: without it the operations would be served to anyone")
	}
	reg, err := buildRegistry(s.config.Ops, s.config.Middleware)
	if err != nil {
		return err
	}
	if len(reg.ops) == 0 {
		return errors.New("mcp: APIConfig.Ops declares no operation")
	}
	s.reg = reg
	prefix := ""
	if p := strings.Trim(s.config.Prefix, "/"); p != "" {
		prefix = "/" + p
	}
	app.API(func(route *routing.Router, _ *config.Config) {
		route.Post(prefix+"/describe", s.serveDescribe)
		for _, op := range s.reg.visible(false) {
			route.Post(prefix+"/"+strings.ReplaceAll(op.Path, ".", "/"), s.serveOp(op.Path))
		}
	})

	return nil
}

// plainRefusal is a refusal as the operation routes answer it.
func plainRefusal(_ int, message string, status int) *web.Response {
	return web.JSON(map[string]any{"message": message}).WithStatus(status)
}

// serveOp is POST /api/{prefix}/{path}: the JSON body is the arguments, the answer
// the operation's value; a refusal is {message, errors?} with its status.
func (s *API) serveOp(path string) web.Handler {
	return func(r *web.Request) *web.Response {
		args, refused := s.opRequest(&r)
		if refused != nil {
			return refused
		}
		if s.reg.ops[path].writes && readOnly(r) { // as a path that is not there
			return plainRefusal(0, "Not Found", http.StatusNotFound)
		}
		value, err := s.reg.call(r, path, args)

		return s.httpAnswer(value, err)
	}
}

// serveDescribe is POST /api/{prefix}/describe: {path} in (a level, or a
// list of operation paths), its TypeScript text out, as the run tool's
// describe(path) prints it.
func (s *API) serveDescribe(r *web.Request) *web.Response {
	args, refused := s.opRequest(&r)
	if refused != nil {
		return refused
	}
	path, _ := args["path"].(string)
	if list, ok := args["path"].([]any); ok {
		paths := make([]string, 0, len(list))
		for _, p := range list {
			text, ok := p.(string)
			if !ok || text == "" || strings.Contains(text, ",") {
				return s.httpAnswer(nil, argsRefusal{"path is an operation's name or a list of them: [\"blog.posts.get\"]."})
			}
			paths = append(paths, text)
		}
		text, err := s.reg.describeOps(paths, readOnly(r))
		if err != nil {
			return s.httpAnswer(nil, err)
		}

		return web.Text(text)
	}
	text, err := s.reg.describe(path, readOnly(r))
	if err != nil {
		return s.httpAnswer(nil, err)
	}

	return web.Text(text)
}

// opRequest checks the origin and the user and reads the arguments.
func (s *API) opRequest(r **web.Request) (map[string]any, *web.Response) {
	if origin := (*r).Header.Get("Origin"); origin != "" && !slices.ContainsFunc(s.config.AllowedOrigins, func(allowed string) bool {
		return normalizeOrigin(allowed) == normalizeOrigin(origin)
	}) {
		return nil, plainRefusal(0, "Origin "+origin+" is not allowed.", http.StatusForbidden)
	}
	user := s.config.Authenticate(*r)
	if isNil(user) {
		return nil, plainRefusal(0, "Unauthenticated.", http.StatusUnauthorized)
	}
	ctx := (*r).Context()
	if s.config.WithUser != nil {
		ctx = s.config.WithUser(ctx, user)
	}
	if s.config.ReadOnly != nil && s.config.ReadOnly(*r, user) {
		ctx = context.WithValue(ctx, readOnlyKey{}, true)
	}
	authorized := (*r).WithContext(ctx)
	*r = authorized
	raw, err := io.ReadAll(io.LimitReader(authorized.Body, 16<<20))
	if err != nil {
		return nil, plainRefusal(0, "The body could not be read.", http.StatusBadRequest)
	}
	args := map[string]any{}
	if strings.TrimSpace(string(raw)) != "" {
		decoder := json.NewDecoder(bytes.NewReader(raw))
		decoder.UseNumber() // a 64-bit id stays exact
		if decoder.Decode(&args) != nil {
			return nil, plainRefusal(0, "The body must be a JSON object of arguments.", http.StatusBadRequest)
		}
	}

	return args, nil
}

// httpAnswer is answer's HTTP twin: the same refusals, as statuses.
func (s *API) httpAnswer(value any, err error) *web.Response {
	if err == nil {
		return web.JSON(value)
	}
	var refusedWrite readOnlyRefusal
	if errors.As(err, &refusedWrite) {
		return plainRefusal(0, refusedWrite.AgentMessage(), http.StatusForbidden)
	}
	var message agent.Message
	if errors.As(err, &message) {
		return plainRefusal(0, message.AgentMessage(), http.StatusUnprocessableEntity)
	}
	var httpErr *admin.HTTPError
	if !errors.As(err, &httpErr) || httpErr.Status >= 500 {
		if s.config.Report != nil {
			s.config.Report(err)
		} else {
			slog.Error("mcp: operation failed", "error", err)
		}

		return plainRefusal(0, "Server error; see the application log.", http.StatusInternalServerError)
	}
	status := httpErr.Status
	if status == 0 { // a refusal without a status, as a panel gate's: forbidden
		status = http.StatusForbidden
	}
	body := map[string]any{"message": or(httpErr.Message, http.StatusText(status))}
	if status == 422 && httpErr.Body["errors"] != nil {
		body = map[string]any{"message": "Validation failed; nothing was run.", "errors": httpErr.Body["errors"]}
	}

	return web.JSON(body).WithStatus(status)
}
