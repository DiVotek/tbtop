package feature_test

import (
	"encoding/json"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"app/models"
	"app/tests"
)

const mcpPath = "/api/admin/mcp"

// agent is a client carrying a fresh MCP token of the seeded admin.
func agent(t *testing.T) *laraveltest.Client {
	t.Helper()
	client := signedOut(t)
	admin := seededAdmin(t, client)
	token, err := models.IssueToken(client.Context(), admin.ID, "test")
	if err != nil {
		t.Fatal(err)
	}

	return client.WithToken(token)
}

// call runs one tool and decodes its text result; isError reports a tool error.
func call(t *testing.T, client *laraveltest.Client, tool string, args map[string]any) (map[string]any, bool) {
	t.Helper()
	res := client.PostJSON(mcpPath, map[string]any{
		"jsonrpc": "2.0", "id": 1, "method": "tools/call",
		"params": map[string]any{"name": tool, "arguments": args},
	}).AssertOK()
	var rpc struct {
		Result struct {
			Content []struct{ Text string } `json:"content"`
			IsError bool                    `json:"isError"`
		} `json:"result"`
	}
	if err := json.Unmarshal([]byte(res.Body), &rpc); err != nil || len(rpc.Result.Content) == 0 {
		t.Fatalf("unexpected MCP answer: %s", res.Body)
	}
	out := map[string]any{}
	if err := json.Unmarshal([]byte(rpc.Result.Content[0].Text), &out); err != nil {
		out["text"] = rpc.Result.Content[0].Text
	}

	return out, rpc.Result.IsError
}

func TestMCPAnswersUnauthorizedWithoutAToken(t *testing.T) {
	client := tests.New(t)

	client.PostJSON(mcpPath, map[string]any{"jsonrpc": "2.0", "id": 1, "method": "ping"}).AssertUnauthorized()
	client.WithToken("nope").PostJSON(mcpPath, map[string]any{"jsonrpc": "2.0", "id": 1, "method": "ping"}).AssertUnauthorized()
}

func TestMCPInitializesAndListsItsTools(t *testing.T) {
	client := agent(t)

	client.PostJSON(mcpPath, map[string]any{
		"jsonrpc": "2.0", "id": 1, "method": "initialize",
		"params": map[string]any{"protocolVersion": "2025-06-18", "capabilities": map[string]any{}, "clientInfo": map[string]any{"name": "test", "version": "1"}},
	}).AssertOK().AssertJSONPath("result.serverInfo.name", "Tabletop Admin")
	client.PostJSON(mcpPath, map[string]any{"jsonrpc": "2.0", "id": 2, "method": "tools/list"}).
		AssertOK().
		AssertJSONPath("result.tools.0.name", "search").
		AssertJSONPath("result.tools.1.name", "query").
		AssertJSONPath("result.tools.2.name", "execute").
		AssertJSONPath("result.tools.3.name", "run")
}

func TestMCPSearchListsThePanelPages(t *testing.T) {
	out, isError := call(t, agent(t), "search", map[string]any{})
	if isError {
		t.Fatalf("search failed: %v", out)
	}
	body, _ := json.Marshal(out)
	for _, page := range []string{`"page":"posts"`, `"page":"users"`, `"page":"posts/{post}/edit"`} {
		if !strings.Contains(string(body), page) {
			t.Errorf("search listing lacks %s: %s", page, body)
		}
	}
}

func TestMCPSearchDescribesAPage(t *testing.T) {
	out, isError := call(t, agent(t), "search", map[string]any{"page": "posts"})
	if isError {
		t.Fatalf("search failed: %v", out)
	}
	body, _ := json.Marshal(out)
	for _, want := range []string{`"posts:delete"`, `"posts:delete-selected"`, `"table":"posts"`} {
		if !strings.Contains(string(body), want) {
			t.Errorf("page surface lacks %s: %s", want, body)
		}
	}
}

func TestMCPQueriesATable(t *testing.T) {
	out, isError := call(t, agent(t), "query", map[string]any{"page": "posts", "table": "posts", "sort": "views", "dir": "desc"})
	if isError {
		t.Fatalf("query failed: %v", out)
	}
	if total, _ := out["total"].(float64); total < 1 {
		t.Fatalf("expected rows, got %v", out)
	}
}

func TestMCPExecutesARowAction(t *testing.T) {
	client := agent(t)
	rows, _ := call(t, client, "query", map[string]any{"page": "posts", "table": "posts"})
	row := rows["data"].([]any)[0].(map[string]any)
	id := int64(row["_key"].(float64))

	out, isError := call(t, client, "execute", map[string]any{"id": "posts:delete", "row": row})
	if isError {
		t.Fatalf("execute failed: %v", out)
	}
	count, err := db.Table("posts").WhereEq("id", id).WhereNull("deleted_at").Count(client.Context())
	if err != nil || count != 0 {
		t.Fatalf("post %d is still live (count %d, err %v)", id, count, err)
	}
}

func TestMCPSubmitsAFormWithValidation(t *testing.T) {
	client := agent(t)

	out, isError := call(t, client, "execute", map[string]any{"id": "posts/new:post", "form": map[string]any{"slug": ""}})
	if !isError {
		t.Fatalf("expected validation errors, got %v", out)
	}
	body, _ := json.Marshal(out)
	if !strings.Contains(string(body), "slug") {
		t.Errorf("errors lack the slug field: %s", body)
	}
}

func TestMCPCreatesAPostThroughItsForm(t *testing.T) {
	client := agent(t)

	out, isError := call(t, client, "execute", map[string]any{"id": "posts/new:post", "form": map[string]any{
		"slug": "from-an-agent", "title": map[string]any{"en": "From an agent"}, "views": 3,
	}})
	if isError {
		t.Fatalf("form failed: %v", out)
	}
	count, err := db.Table("posts").WhereEq("slug", "from-an-agent").Count(client.Context())
	if err != nil || count != 1 {
		t.Fatalf("post not created (count %d, err %v): %v", count, err, out)
	}
}

func TestMCPRunsAScriptOverQueryAndExecute(t *testing.T) {
	client := agent(t)

	out, isError := call(t, client, "run", map[string]any{"code": `
		for (const n of [1, 2]) {
			admin.execute({ id: "posts/new:post", form: { slug: "scripted-" + n, title: { en: "Scripted " + n }, views: n } });
		}
		const rows = admin.query({ page: "posts", table: "posts", sort: "views", dir: "desc" }).data;
		console.log("rows", rows.length);
		return rows.length;
	`})
	if isError {
		t.Fatalf("run failed: %v", out)
	}
	if out["calls"] != float64(3) || len(out["logs"].([]any)) != 1 {
		t.Fatalf("unexpected answer %v", out)
	}
	count, err := db.Table("posts").WhereIn("slug", []any{"scripted-1", "scripted-2"}).Count(client.Context())
	if err != nil || count != 2 {
		t.Fatalf("expected 2 scripted posts (count %d, err %v)", count, err)
	}
}
