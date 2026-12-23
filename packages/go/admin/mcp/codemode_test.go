package mcp_test

import (
	"encoding/json"
	"strings"
	"testing"
	"time"
	"unicode/utf8"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/mcp"
	laravel "go.laravel.com"
	"go.laravel.com/laraveltest"
	"go.laravel.com/web"
)

type runAnswer struct {
	body    map[string]any
	isError bool
	text    string
}

// codemodeClient serves a panel with two host tools and codemode on; "reader" may only read.
func codemodeClient(t *testing.T, codemode *mcp.Codemode, saved *[]any) *laraveltest.Client {
	t.Helper()
	p := panel("posts")
	tools := []mcp.Tool{
		{Name: "site_describe", Description: "What the site holds. Long text.", ReadOnly: true,
			InputSchema: map[string]any{"type": "object", "properties": map[string]any{
				"kind":  map[string]any{"type": "string", "enum": []string{"page", "block"}},
				"limit": map[string]any{"type": "integer"},
			}},
			Call: func(_ *web.Request, args map[string]any) (any, error) {
				return map[string]any{"pages": []any{"home", "about"}, "kind": args["kind"]}, nil
			}},
		{Name: "site_save", Description: "Save a value.",
			InputSchema: map[string]any{"type": "object", "required": []any{"id"}, "properties": map[string]any{
				"id": map[string]any{"type": "integer"},
			}},
			Call: func(_ *web.Request, args map[string]any) (any, error) {
				if args["id"] == nil {
					return nil, &admin.HTTPError{Status: 422, Body: map[string]any{"errors": map[string]any{"id": []any{"The id field is required."}}}}
				}
				*saved = append(*saved, args["id"])

				return map[string]any{"saved": args["id"]}, nil
			}},
	}

	return laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{
			Authenticate: func(r *web.Request) any { return r.Header.Get("X-User") },
			ReadOnly:     func(_ *web.Request, user any) bool { return user == "reader" },
			Tools:        tools,
			Codemode:     codemode,
		}),
	}})
}

func run(t *testing.T, client *laraveltest.Client, user, code string) runAnswer {
	t.Helper()
	res := client.WithHeader("X-User", user).PostJSON("/api/admin/mcp",
		rpc("tools/call", map[string]any{"name": "run", "arguments": map[string]any{"code": code}})).AssertOK()
	var out struct {
		Result struct {
			Content []struct{ Text string } `json:"content"`
			IsError bool                    `json:"isError"`
		} `json:"result"`
	}
	if err := json.Unmarshal([]byte(res.Body), &out); err != nil || len(out.Result.Content) == 0 {
		t.Fatalf("unexpected answer %s", res.Body)
	}
	body := map[string]any{}
	if err := json.Unmarshal([]byte(out.Result.Content[0].Text), &body); err != nil {
		t.Fatalf("not JSON: %s", out.Result.Content[0].Text)
	}

	return runAnswer{body, out.Result.IsError, out.Result.Content[0].Text}
}

func toJSON(v any) string { raw, _ := json.Marshal(v); return string(raw) }

func TestRunIsListedOnlyWithCodemodeAndTypedFromTheSchemas(t *testing.T) {
	var saved []any
	off := codemodeClient(t, nil, &saved).WithHeader("X-User", "ada").PostJSON("/api/admin/mcp", rpc("tools/list", nil)).AssertOK().Body
	if strings.Contains(off, `"name":"run"`) {
		t.Fatal("run listed without Codemode")
	}
	body := codemodeClient(t, &mcp.Codemode{}, &saved).WithHeader("X-User", "ada").PostJSON("/api/admin/mcp", rpc("tools/list", nil)).AssertOK().Body
	var list struct {
		Result struct {
			Tools []struct{ Name, Description string } `json:"tools"`
		} `json:"result"`
	}
	_ = json.Unmarshal([]byte(body), &list)
	last := list.Result.Tools[len(list.Result.Tools)-1]
	if last.Name != "run" {
		t.Fatalf("last tool is %q", last.Name)
	}
	for _, want := range []string{
		"Experimental.",
		"20s and 500 calls at most.",
		"  /** Read rows of a table found by search(). */\n  query(args: { columnSearch?: Record<string, any>; deps?: Record<string, any>; dir?: \"asc\" | \"desc\";",
		"selection?: string[] }): any;",
		"  /** What the site holds. */\n  siteDescribe(args?: { kind?: \"page\" | \"block\"; limit?: number }): any;",
		"  /** Save a value. */\n  siteSave(args: { id: number }): any;",
		"declare const console: { log(...v: any[]): void };",
	} {
		if !strings.Contains(last.Description, want) {
			t.Errorf("description lacks %q:\n%s", want, last.Description)
		}
	}
}

func TestRunCallsTheToolsAndReturnsValueLogsAndCalls(t *testing.T) {
	var saved []any
	client := codemodeClient(t, &mcp.Codemode{}, &saved)
	got := run(t, client, "ada", `
		const site = admin.siteDescribe({ kind: "page" });
		for (const [i, page] of site.pages.entries()) admin.siteSave({ id: i + 1 });
		console.log("saved", site.pages.length, { kind: site.kind });
		return { pages: site.pages, index: admin.search().pages.length > 0 };
	`)
	if got.isError || got.text != `{"result":{"pages":["home","about"],"index":true},"logs":["saved 2 {\"kind\":\"page\"}"],"calls":4}` {
		t.Fatalf("got %v %s", got.isError, toJSON(got.body))
	}
	if toJSON(saved) != "[1,2]" {
		t.Errorf("saved %v", saved)
	}
}

// U+2028 and U+2029 stay themselves, as JSON.stringify writes them; a backslash before "u2028" in text stays text.
func TestLineSeparatorsAreNotEscaped(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada", `return ["a\u2028b\u2029c", "\\u2028"];`)
	if got.text != "{\"result\":[\"a\u2028b\u2029c\",\"\\\\u2028\"],\"logs\":[],\"calls\":0}" {
		t.Fatalf("got %q", got.text)
	}
}

// The answer's text is what JSON.stringify writes in Node: no HTML escaping.
func TestTheAnswerIsNotHTMLEscaped(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada", `console.log("<b>&"); return "<i>";`)
	if got.text != `{"result":"<i>","logs":["<b>&"],"calls":0}` {
		t.Fatalf("got %s", got.text)
	}
}

func TestARefusalIsAnErrorEvenWhenTheScriptReplacedError(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada",
		`const Real = Error; Error = function () { return { fake: true }; };
		try { admin.siteSave({}); } catch (error) { return [error instanceof Real, JSON.parse(error.message).message]; }`)
	if toJSON(got.body["result"]) != `[true,"Validation failed; nothing was run."]` {
		t.Fatalf("got %s", got.text)
	}
}

func TestARefusalThrowsTheToolsJSONAnswer(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada",
		`try { admin.siteSave({}); } catch (error) { return JSON.parse(error.message); }`)
	if toJSON(got.body["result"]) != `{"errors":{"id":["The id field is required."]},"message":"Validation failed; nothing was run."}` {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

func TestAReadOnlyCallersScriptReachesOnlyReadTools(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "reader",
		`return [typeof admin.siteSave, typeof admin.execute, typeof admin.siteDescribe, typeof admin.query];`)
	if toJSON(got.body["result"]) != `["undefined","undefined","function","function"]` {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

// For a read-only caller run reaches only read tools, so it is listed as read-only too.
func TestRunIsReadOnlyForAReadOnlyCaller(t *testing.T) {
	var saved []any
	client := codemodeClient(t, &mcp.Codemode{}, &saved)
	hints := func(user string) string {
		body := client.WithHeader("X-User", user).PostJSON("/api/admin/mcp", rpc("tools/list", nil)).AssertOK().Body
		var out struct {
			Result struct {
				Tools []struct {
					Name        string         `json:"name"`
					Annotations map[string]any `json:"annotations"`
				} `json:"tools"`
			} `json:"result"`
		}
		_ = json.Unmarshal([]byte(body), &out)
		for _, tool := range out.Result.Tools {
			if tool.Name == "run" {
				return toJSON(tool.Annotations)
			}
		}

		return ""
	}
	if got := hints("reader"); got != `{"readOnlyHint":true}` {
		t.Fatalf("reader: %s", got)
	}
	if got := hints("ada"); got != `{"destructiveHint":true,"readOnlyHint":false}` {
		t.Fatalf("ada: %s", got)
	}
}

func TestAnUncaughtErrorNamesTheCallsThatRan(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada",
		`admin.siteDescribe(); console.log("before"); throw new TypeError("nope");`)
	if !got.isError || got.text != `{"message":"The script stopped after 1 call: TypeError: nope","logs":["before"],"calls":1}` {
		t.Fatalf("got %v %s", got.isError, toJSON(got.body))
	}
}

func TestTheSandboxHasNoHostGlobals(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada",
		`return [typeof fetch, typeof require, typeof process, typeof __admin, typeof setTimeout];`)
	if toJSON(got.body["result"]) != `["undefined","undefined","undefined","undefined","undefined"]` {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

func TestTheCallLimitStopsEvenAScriptThatCatches(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{MaxCalls: 3}, &saved), "ada",
		`let n = 0; while (true) { try { admin.siteDescribe(); n++; } catch (e) {} } return n;`)
	if !got.isError || got.body["message"] != "The script stopped after 3 calls: The script made more than 3 calls." {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

// With Ops a big result answers its head and size; without them run answers
// as every stack does, whole.
func TestABigResultAnswersItsHeadAndSize(t *testing.T) {
	client := blogClient(t, &[]int{})
	got := run(t, client, "editor", `return "ї".repeat(40000)`)
	result, _ := got.body["result"].(map[string]any)
	head, _ := result["head"].(string)
	if got.isError || result["truncated"] != true || result["bytes"] != float64(80002) || len(head) > 64<<10 || !strings.HasPrefix(head, `"ї`) ||
		!utf8.ValidString(head) || !strings.Contains(result["hint"].(string), "pick fields") {
		t.Fatalf("got %.300s", toJSON(got.body))
	}
	if small := run(t, client, "editor", `return [1, 2]`); toJSON(small.body["result"]) != "[1,2]" {
		t.Fatalf("a small result changed: %s", toJSON(small.body))
	}
	var saved []any
	if whole := run(t, codemodeClient(t, &mcp.Codemode{MaxResultBytes: 1024}, &saved), "ada", `return "ї".repeat(2000)`); whole.body["result"] != strings.Repeat("ї", 2000) {
		t.Fatalf("a run without Ops was cut: %.300s", toJSON(whole.body))
	}
}

func TestTheTimeLimitInterruptsABusyLoop(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{Timeout: 200 * time.Millisecond}, &saved), "ada", `while (true) {}`)
	if !got.isError || got.body["message"] != "The script stopped after 0 calls: The script ran out of time." {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

// A failure always carries logs and calls, empty or not, as in Node.
func TestAFailureWithoutLogsKeepsTheKey(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada", `throw new Error("x");`)
	if got.text != `{"message":"The script stopped after 0 calls: x","logs":[],"calls":0}` {
		t.Fatalf("got %s", got.text)
	}
}

func TestAnEmptyScriptIsRefused(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada", "  ")
	if !got.isError || got.body["message"] != "Pass the script as `code`." {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

// "run" is reserved only while Codemode is on: a host tool of that name keeps working without it.
func TestAHostToolNamedRunClashesOnlyWithCodemode(t *testing.T) {
	config := func(codemode *mcp.Codemode) mcp.Config {
		return mcp.Config{
			Authenticate: func(*web.Request) any { return "ada" },
			Tools:        []mcp.Tool{{Name: "run", Call: func(*web.Request, map[string]any) (any, error) { return nil, nil }}},
			Codemode:     codemode,
		}
	}
	if err := start(mcp.New(panel("posts"), config(nil))); err != nil {
		t.Fatalf("without Codemode: %v", err)
	}
	err := start(mcp.New(panel("posts"), config(&mcp.Codemode{})))
	if err == nil || !strings.Contains(err.Error(), `"run" is declared twice`) {
		t.Fatalf("got %v", err)
	}
}

// Two tool names that camel-case alike would be one admin.* function: refused at start, with Codemode on.
func TestToolNamesThatCamelCaseAlikeClashWithCodemode(t *testing.T) {
	call := func(*web.Request, map[string]any) (any, error) { return nil, nil }
	config := func(codemode *mcp.Codemode) mcp.Config {
		return mcp.Config{
			Authenticate: func(*web.Request) any { return "ada" },
			Tools:        []mcp.Tool{{Name: "site_save", Call: call}, {Name: "site-save", Call: call}},
			Codemode:     codemode,
		}
	}
	if err := start(mcp.New(panel("posts"), config(nil))); err != nil {
		t.Fatalf("without Codemode: %v", err)
	}
	err := start(mcp.New(panel("posts"), config(&mcp.Codemode{})))
	if err == nil || !strings.Contains(err.Error(), `mcp: tools "site_save" and "site-save" are both admin.siteSave in the run tool`) {
		t.Fatalf("got %v", err)
	}
}

// A host tool that never answers stops the script at the deadline instead of holding the request.
// A host tool that panics fails the request, as a panic in a direct call does, and leaves the process up.
func TestAToolThatPanicsFailsTheRequestNotTheProcess(t *testing.T) {
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{
			Authenticate: func(*web.Request) any { return "ada" },
			Tools: []mcp.Tool{{Name: "boom", Description: "Panics.", Call: func(*web.Request, map[string]any) (any, error) {
				panic("boom")
			}}},
			Codemode: &mcp.Codemode{},
		}),
	}})
	res := client.PostJSON("/api/admin/mcp",
		rpc("tools/call", map[string]any{"name": "run", "arguments": map[string]any{"code": "admin.boom({});"}}))
	if res.Status < 500 {
		t.Fatalf("got %d %s", res.Status, res.Body)
	}
}

func TestAToolCallThatNeverAnswersStopsAtTheDeadline(t *testing.T) {
	cancelled := make(chan error, 1)
	p := panel("posts")
	client := laraveltest.New(t, laravel.Options{Packages: []laravel.Package{
		admin.New(p),
		mcp.New(p, mcp.Config{
			Authenticate: func(*web.Request) any { return "ada" },
			Tools: []mcp.Tool{{Name: "hang", Description: "Never answers.", Call: func(r *web.Request, _ map[string]any) (any, error) {
				<-r.Context().Done()
				cancelled <- r.Context().Err()

				return nil, nil
			}}},
			Codemode: &mcp.Codemode{Timeout: 100 * time.Millisecond},
		}),
	}})
	got := run(t, client, "ada", `admin.hang({}); return 1;`)
	if !got.isError || got.body["message"] != "The script stopped after 1 call: The script ran past 0.1s while its last call was still running; that call may still complete." {
		t.Fatalf("got %s", toJSON(got.body))
	}
	select {
	case err := <-cancelled:
		if err == nil {
			t.Fatal("the left-behind call's context was not cancelled")
		}
	case <-time.After(2 * time.Second):
		t.Fatal("the left-behind call never saw its context cancelled")
	}
}

func TestArgumentsThatAreNotAnObjectAreRefused(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{}, &saved), "ada", `admin.siteSave([1]);`)
	if !got.isError || got.body["message"] != "The script stopped after 0 calls: TypeError: admin.siteSave() takes an object of arguments." {
		t.Fatalf("got %s", toJSON(got.body))
	}
}

func TestTheMemoryLimitStopsAScriptThatAllocates(t *testing.T) {
	var saved []any
	got := run(t, codemodeClient(t, &mcp.Codemode{MemoryBytes: 32 << 20}, &saved), "ada",
		`const a = []; while (true) a.push("x".repeat(1e5) + a.length);`)
	if !got.isError || got.body["message"] != "The script stopped after 0 calls: RangeError: Invalid string length" {
		t.Fatalf("got %s", toJSON(got.body))
	}
	got = run(t, codemodeClient(t, &mcp.Codemode{MemoryBytes: 32 << 20}, &saved), "ada",
		`const a = []; try { for (let i = 0; ; i++) a.push({ i, s: "v" + i }); } catch (e) { return "caught"; }`)
	if !got.isError || got.body["message"] != "The script stopped after 0 calls: The script used more than 32 MiB." {
		t.Fatalf("got %s", toJSON(got.body))
	}
}
