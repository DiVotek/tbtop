// Package admin is the Go port of tbtop/admin: admin pages written in a Go DSL
// serialize to the StructureNode JSON that the shared React client renders.
//
// The DSL mirrors the PHP and Node packages: fields and columns are named by
// strings, rules are Laravel rule strings, and every builder is fluent. A
// misuse of the DSL (an unknown option value, a duplicate name) panics while
// the page is built, the way regexp.MustCompile does: it is a bug in the page,
// and a page test catches it.
package admin
