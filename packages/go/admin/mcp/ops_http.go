package mcp

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/internal/agent"
	"go.laravel.com/web"
)

// plainRefusal is a refusal as the operation routes answer it.
func plainRefusal(_ int, message string, status int) *web.Response {
	return web.JSON(map[string]any{"message": message}).WithStatus(status)
}

// serveOp is POST /api/{path}: the JSON body is the arguments, the answer
// the operation's value; a refusal is {message, errors?} with its status.
func (s *Server) serveOp(path string) web.Handler {
	return func(r *web.Request) *web.Response {
		args, refused := s.opRequest(&r)
		if refused != nil {
			return refused
		}
		if s.reg.ops[path].Writes && readOnly(r) { // as a path that is not there
			return plainRefusal(0, "Not Found", http.StatusNotFound)
		}
		value, err := s.reg.call(r, path, args)

		return s.httpAnswer(value, err)
	}
}

// serveDescribe is POST /api/{prefix}/{mcp path}/describe: {path} in, the
// level's TypeScript text out, as the run tool's describe(path) prints it.
func (s *Server) serveDescribe(r *web.Request) *web.Response {
	args, refused := s.opRequest(&r)
	if refused != nil {
		return refused
	}
	path, _ := args["path"].(string)
	text, err := s.reg.describe(path, readOnly(r))
	if err != nil {
		return s.httpAnswer(nil, err)
	}

	return web.Text(text)
}

// opRequest checks the origin and the user and reads the arguments.
func (s *Server) opRequest(r **web.Request) (map[string]any, *web.Response) {
	if origin := (*r).Header.Get("Origin"); origin != "" && !s.originAllowed(origin) {
		return nil, plainRefusal(0, "Origin "+origin+" is not allowed.", http.StatusForbidden)
	}
	authorized, refused := s.authorize(*r, plainRefusal)
	if refused != nil {
		return nil, refused
	}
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
func (s *Server) httpAnswer(value any, err error) *web.Response {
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
		s.report(err)

		return plainRefusal(0, "Server error; see the application log.", http.StatusInternalServerError)
	}
	body := map[string]any{"message": or(httpErr.Message, http.StatusText(httpErr.Status))}
	if httpErr.Status == 422 && httpErr.Body["errors"] != nil {
		body = map[string]any{"message": "Validation failed; nothing was run.", "errors": httpErr.Body["errors"]}
	}

	return web.JSON(body).WithStatus(httpErr.Status)
}
