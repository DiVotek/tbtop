package mcp

import (
	"errors"
	"fmt"
	"slices"

	"go.laravel.com/web"
)

// Ops declares the registry's operations, the way routing.Router declares
// routes: Prefix, Describe and Middleware set what a Group's operations
// share, Read and Write add one each. Config.Ops receives one.
//
//	func MCP(o *mcp.Ops) {
//		o.Prefix("blog").Describe("The blog.").Middleware(canManageBlog).Group(func(o *mcp.Ops) {
//			o.Prefix("posts").Describe("Posts.").Group(func(o *mcp.Ops) {
//				o.Read("list", "List posts.", listPosts).WithFields(postFields)
//				o.Write("publish", "Publish a post.", publishPost)
//			})
//		})
//	}
type Ops struct {
	prefix     string
	middleware []Middleware
	set        *opSet
}

type opSet struct {
	ops        []*Op
	namespaces []Namespace
	errs       []error
}

// Call is one operation call as a Middleware sees it.
type Call struct {
	// Request is the HTTP request the call came in: the run tool's for a
	// script, its own for an API route. Its context carries the user.
	Request *web.Request
	// Path is the operation's ("blog.posts.publish").
	Path string
	// Writes marks an operation that changes data.
	Writes bool
	// Args are the arguments as the caller sent them.
	Args map[string]any
}

// Next runs the rest of the chain and the operation.
type Next func(c *Call) (any, error)

// Middleware wraps every operation of a group, in the run tool and on the
// API route alike: one script makes many calls in one HTTP request, so it
// runs per call, not per request. An error refuses the call as the
// operation's own would (an admin.HTTPError keeps its status).
type Middleware interface {
	Handle(c *Call, next Next) (any, error)
}

// MiddlewareFunc is a function as a Middleware.
type MiddlewareFunc func(c *Call, next Next) (any, error)

// Handle calls f.
func (f MiddlewareFunc) Handle(c *Call, next Next) (any, error) { return f(c, next) }

// Prefix is o with segment appended to its operations' path.
func (o *Ops) Prefix(segment string) *Ops {
	next := *o
	next.prefix = o.path(segment)

	return &next
}

// Describe gives o's prefix its line in describe; at the top level it is an
// error.
func (o *Ops) Describe(description string) *Ops {
	if o.prefix == "" {
		o.set.errs = append(o.set.errs, errors.New("mcp: Describe needs a Prefix"))

		return o
	}
	o.set.namespaces = append(o.set.namespaces, Namespace{Path: o.prefix, Description: description})

	return o
}

// Middleware is o with middleware added after the ones it has.
func (o *Ops) Middleware(middleware ...Middleware) *Ops {
	next := *o
	next.middleware = append(slices.Clone(o.middleware), middleware...)

	return &next
}

// Group calls register with o.
func (o *Ops) Group(register func(o *Ops)) { register(o) }

// Read adds the operation name (one or more dot-separated segments) under
// o's prefix, which changes no data: a read-only caller may call it. Its
// arguments decode into In and its answer is Out; describe prints both as
// TypeScript from their json tags: a field tagged `desc:"…"` carries that
// comment, one tagged `mcp:"required"` is required (the others are
// optional), and a key the type lacks is refused, naming the keys it takes.
func (o *Ops) Read[In, Out any](name, description string, fn func(r *web.Request, in In) (Out, error)) *Op {
	return o.add(newOp(o.path(name), description, false, fn))
}

// Write adds the operation name under o's prefix, which changes data: a
// read-only caller neither sees nor may call it. As Read otherwise.
func (o *Ops) Write[In, Out any](name, description string, fn func(r *web.Request, in In) (Out, error)) *Op {
	return o.add(newOp(o.path(name), description, true, fn))
}

// AddRead adds op, its Path taken under o's prefix, as one that changes
// no data: for an operation whose input is a JSON schema (Op.Input) rather
// than a type. A key the schema's properties lack, or a required one left
// out, is refused before op.Call runs (a schema with additionalProperties
// true takes any key).
func (o *Ops) AddRead(op Op) *Op { return o.addSchema(op, false) }

// AddWrite adds op as one that changes data: a read-only caller neither
// sees nor may call it. As AddRead otherwise.
func (o *Ops) AddWrite(op Op) *Op { return o.addSchema(op, true) }

func (o *Ops) addSchema(op Op, writes bool) *Op {
	op.Path, op.writes = o.path(op.Path), writes
	if call, path, schema := op.Call, op.Path, op.Input; call != nil && schema != nil {
		op.Call = func(r *web.Request, args map[string]any) (any, error) {
			if err := checkSchema(path, schema, args); err != nil {
				return nil, err
			}

			return call(r, args)
		}
	}

	return o.add(op)
}

// add adds op at its full path, behind o's middleware.
func (o *Ops) add(op Op) *Op {
	call, chain, path, writes := op.Call, slices.Clone(o.middleware), op.Path, op.writes
	if call == nil {
		o.set.errs = append(o.set.errs, fmt.Errorf("mcp: operation %q has no Call", path))
	}
	if len(chain) > 0 && call != nil {
		op.Call = func(r *web.Request, args map[string]any) (any, error) {
			return runChain(&Call{Request: r, Path: path, Writes: writes, Args: args}, chain, call)
		}
	}
	added := &op
	o.set.ops = append(o.set.ops, added)

	return added
}

func (o *Ops) path(name string) string {
	if o.prefix == "" {
		return name
	}

	return o.prefix + "." + name
}

func runChain(c *Call, chain []Middleware, call func(r *web.Request, args map[string]any) (any, error)) (any, error) {
	if len(chain) == 0 {
		return call(c.Request, c.Args)
	}

	return chain[0].Handle(c, func(c *Call) (any, error) { return runChain(c, chain[1:], call) })
}

// collectOps runs declare and answers what it declared.
func collectOps(declare func(o *Ops)) ([]Op, []Namespace, error) {
	if declare == nil {
		return nil, nil, nil
	}
	set := &opSet{}
	declare(&Ops{set: set})
	if len(set.errs) > 0 {
		return nil, nil, errors.Join(set.errs...)
	}
	ops := make([]Op, len(set.ops))
	for i, op := range set.ops {
		ops[i] = *op
	}

	return ops, set.namespaces, nil
}

// buildRegistry is declare's operations, each call wrapped in middleware
// (outside the groups' own), as one registry.
func buildRegistry(declare func(o *Ops), middleware []Middleware) (*registry, error) {
	ops, namespaces, err := collectOps(declare)
	if err != nil {
		return nil, err
	}
	for i := range ops {
		if call, path, writes, chain := ops[i].Call, ops[i].Path, ops[i].writes, slices.Clone(middleware); len(chain) > 0 && call != nil {
			ops[i].Call = func(r *web.Request, args map[string]any) (any, error) {
				return runChain(&Call{Request: r, Path: path, Writes: writes, Args: args}, chain, call)
			}
		}
	}

	return newRegistry(ops, namespaces)
}
