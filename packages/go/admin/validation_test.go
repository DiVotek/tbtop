package admin_test

import (
	"encoding/json"
	"reflect"
	"slices"
	"sort"
	"strings"
	"testing"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

func errorsOf(t *testing.T, data map[string]any, rules map[string][]string) admin.ValidationErrors {
	t.Helper()
	_, errs, err := admin.Validate(admin.NewCtx(nil), data, rules, admin.ValidateOptions{})
	if err != nil {
		t.Fatalf("validate: %v", err)
	}
	if errs == nil {
		return admin.ValidationErrors{}
	}

	return errs
}

func expectErrors(t *testing.T, got, want admin.ValidationErrors) {
	t.Helper()
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("errors:\n got %v\nwant %v", got, want)
	}
}

func TestPresentRejectsAMissingKeyEvenWithNullable(t *testing.T) {
	for _, rules := range [][]string{{"present"}, {"nullable", "present"}} {
		expectErrors(t, errorsOf(t, map[string]any{}, map[string][]string{"a": rules}),
			admin.ValidationErrors{"a": {"The a field must be present."}})
	}
}

func TestPresentAcceptsNullAndEmptyValues(t *testing.T) {
	for _, a := range []any{nil, "", []any{}, "value"} {
		validated, errs, err := admin.Validate(admin.NewCtx(nil), map[string]any{"a": a}, map[string][]string{"a": {"present"}}, admin.ValidateOptions{})
		if err != nil || errs != nil || !reflect.DeepEqual(validated, map[string]any{"a": a}) {
			t.Fatalf("a=%v: validated %v errs %v err %v", a, validated, errs, err)
		}
	}
}

func TestPresentChecksNestedAndWildcardKeys(t *testing.T) {
	data := map[string]any{"rows": []any{map[string]any{"a": nil}, map[string]any{}}}
	expectErrors(t, errorsOf(t, data, map[string][]string{"rows.*.a": {"present"}}),
		admin.ValidationErrors{"rows.1.a": {"The rows.1.a field must be present."}})
	expectErrors(t, errorsOf(t, map[string]any{"row": map[string]any{"a": ""}}, map[string][]string{"row.a": {"present"}}), admin.ValidationErrors{})
	expectErrors(t, errorsOf(t, map[string]any{"row": map[string]any{}}, map[string][]string{"row.a": {"present"}}),
		admin.ValidationErrors{"row.a": {"The row.a field must be present."}})
}

func TestAbsentKeysSkipNonImplicitRules(t *testing.T) {
	expectErrors(t, errorsOf(t, map[string]any{}, map[string][]string{"a": {"string", "max:3"}}), admin.ValidationErrors{})
	expectErrors(t, errorsOf(t, map[string]any{"a": nil}, map[string][]string{"a": {"string"}}),
		admin.ValidationErrors{"a": {"The a field must be a string."}})
	expectErrors(t, errorsOf(t, map[string]any{"a": nil}, map[string][]string{"a": {"nullable", "string"}}), admin.ValidationErrors{})
}

func TestURLRefusesScriptSchemes(t *testing.T) {
	ok := func(value string, rule string) bool {
		return len(errorsOf(t, map[string]any{"a": value}, map[string][]string{"a": {rule}})) == 0
	}
	cases := []struct {
		value, rule string
		want        bool
	}{
		{"https://example.com/a?b=1", "url", true},
		{"ftp://files.example.com", "url", true},
		{"javascript://%0Aalert(1)", "url", false},
		{"JavaScript://x%0Aalert(1)", "url", false},
		{"vbscript://x", "url", false},
		{"example.com", "url", false},
		{"ftp://files.example.com", "url:http,https", false},
		{"HTTPS://example.com", "url:http,https", true},
	}
	for _, c := range cases {
		if ok(c.value, c.rule) != c.want {
			t.Errorf("%s %s: want %v", c.rule, c.value, c.want)
		}
	}
}

func TestImplicitFailureStopsTheKey(t *testing.T) {
	expectErrors(t, errorsOf(t, map[string]any{}, map[string][]string{"a": {"required", "min:3"}}),
		admin.ValidationErrors{"a": {"The a field is required."}})
	expectErrors(t, errorsOf(t, map[string]any{"a": "x"}, map[string][]string{"a": {"min:3", `regex:/^\d+$/`}}),
		admin.ValidationErrors{"a": {"The a field must be at least 3 characters.", "The a field format is invalid."}})
}

func TestSizeRulesReadTheDeclaredType(t *testing.T) {
	expectErrors(t, errorsOf(t, map[string]any{"n": "12"}, map[string][]string{"n": {"integer", "max:10"}}),
		admin.ValidationErrors{"n": {"The n field must not be greater than 10."}})
	expectErrors(t, errorsOf(t, map[string]any{"t": []any{"a", "b"}}, map[string][]string{"t": {"array", "max:1"}}),
		admin.ValidationErrors{"t": {"The t field must not have more than 1 items."}})
}

func TestWildcardsExpandAndValidatedKeepsDeclaredKeys(t *testing.T) {
	data := map[string]any{"rows": []any{map[string]any{"h": "x", "evil": 1.0}, map[string]any{"h": ""}}, "other": 1.0}
	expectErrors(t, errorsOf(t, data, map[string][]string{"rows": {"array"}, "rows.*.h": {"required"}}),
		admin.ValidationErrors{"rows.1.h": {"The rows.1.h field is required."}})
	validated, errs, err := admin.Validate(admin.NewCtx(nil),
		map[string]any{"rows": []any{map[string]any{"h": "x", "evil": 1.0}}, "other": 1.0},
		map[string][]string{"rows.*.h": {"required"}}, admin.ValidateOptions{})
	want := map[string]any{"rows": []any{map[string]any{"h": "x"}}}
	if err != nil || errs != nil || !reflect.DeepEqual(validated, want) {
		t.Fatalf("validated %#v errs %v err %v", validated, errs, err)
	}
}

func TestCrossFieldRules(t *testing.T) {
	rules := map[string][]string{
		"company": {"required_if:type,company"},
		"b":       {"required_with:a"},
		"c":       {"same:a"},
		"a":       {"confirmed"},
	}
	expectErrors(t, errorsOf(t, map[string]any{"type": "company", "a": "x", "c": "y"}, rules), admin.ValidationErrors{
		"company": {"The company field is required when type is company."},
		"b":       {"The b field is required when a is present."},
		"c":       {"The c field must match a."},
		"a":       {"The a field confirmation does not match."},
	})
}

func TestUnknownRuleFailsClosed(t *testing.T) {
	ctx := admin.NewCtx(nil)
	data := map[string]any{"a": "x"}
	rules := map[string][]string{"a": {"exists:users,id"}}
	if _, _, err := admin.Validate(ctx, data, rules, admin.ValidateOptions{}); err == nil || !strings.Contains(err.Error(), "not supported") {
		t.Fatalf("want a not-supported error, got %v", err)
	}
	host := map[string]admin.HostRule{"exists": {
		Check:   func(*admin.Ctx, any, []string, string) (bool, string, error) { return false, "", nil },
		Message: "The selected :attribute is invalid.",
	}}
	_, errs, err := admin.Validate(ctx, data, rules, admin.ValidateOptions{HostRules: host})
	if err != nil {
		t.Fatal(err)
	}
	expectErrors(t, errs, admin.ValidationErrors{"a": {"The selected a is invalid."}})
}

func TestBadPatternFailsClosed(t *testing.T) {
	_, _, err := admin.Validate(admin.NewCtx(nil), map[string]any{"a": "x"}, map[string][]string{"a": {"regex:/(/"}}, admin.ValidateOptions{})
	if err == nil {
		t.Fatal("a broken regex must be an error, not a pass")
	}
}

func TestLookaroundPatterns(t *testing.T) {
	rules := map[string][]string{"p": {`regex:/^(?=.*\d)(?=.*[a-z]).{6,}$/`}}
	expectErrors(t, errorsOf(t, map[string]any{"p": "abc123"}, rules), admin.ValidationErrors{})
	if len(errorsOf(t, map[string]any{"p": "abcdef"}, rules)) == 0 {
		t.Fatal("lookahead must reject a password without a digit")
	}
}

func TestDistinctOnAMultipleSelect(t *testing.T) {
	ctx := admin.NewCtx(nil)
	s := admin.NewS(ctx)
	rules := admin.CollectRules(ctx, []any{s.Select("tags").Multiple().Rules("distinct")})
	if !slices.Contains(rules["tags.*"], "distinct") {
		t.Fatalf("tags.* rules: %v", rules["tags.*"])
	}
	expectErrors(t, errorsOf(t, map[string]any{"tags": []any{"php", "go"}}, rules), admin.ValidationErrors{})
	errs := errorsOf(t, map[string]any{"tags": []any{"php", "php"}}, rules)
	keys := []string{}
	for k := range errs {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	if !reflect.DeepEqual(keys, []string{"tags.0", "tags.1"}) {
		t.Fatalf("keys %v", keys)
	}
}

func TestDistinctLooseStrictAndIgnoreCase(t *testing.T) {
	if len(errorsOf(t, map[string]any{"ids": []any{1.0, "1"}}, map[string][]string{"ids.*": {"distinct"}})) == 0 {
		t.Fatal("loose distinct must reject 1 and \"1\"")
	}
	expectErrors(t, errorsOf(t, map[string]any{"ids": []any{1.0, "1"}}, map[string][]string{"ids.*": {"distinct:strict"}}), admin.ValidationErrors{})
	if len(errorsOf(t, map[string]any{"t": []any{"A", "a"}}, map[string][]string{"t.*": {"distinct:ignore_case"}})) == 0 {
		t.Fatal("ignore_case must fold case")
	}
}

func TestCollectRulesKeys(t *testing.T) {
	ctx := admin.NewCtx(nil)
	ctx.ContentLocales = []string{"en", "uk"}
	s := admin.NewS(ctx)
	rules := admin.CollectRules(ctx, []any{
		s.Section(s.Text("title").Required().Translatable()).Title("x"),
		s.Select("tags").Multiple().Rules("required|in:a,b"),
		s.Repeater("rows").Set("fields", []any{s.Text("h").Required()}),
		s.Number("n"),
	})
	want := map[string][]string{
		"title": {"nullable", "array"}, "title.en": {"required"}, "title.uk": {"nullable"},
		"tags": {"array", "required"}, "tags.*": {"in:a,b"},
		"rows": {"nullable"}, "rows.*.h": {"required"}, "n": {"numeric", "nullable"},
	}
	if !reflect.DeepEqual(rules, want) {
		t.Fatalf("rules:\n got %v\nwant %v", rules, want)
	}
}

func TestNumberFieldImpliesNumeric(t *testing.T) {
	ctx := admin.NewCtx(nil)
	s := admin.NewS(ctx)
	rules := admin.CollectRules(ctx, []any{
		s.Number("price"),
		s.Number("stock").Required().Rules("min:0"),
		s.Number("rating").Rules("numeric"),
	})
	want := map[string][]string{
		"price":  {"numeric", "nullable"},
		"stock":  {"required", "min:0", "numeric"},
		"rating": {"numeric"},
	}
	if !reflect.DeepEqual(rules, want) {
		t.Fatalf("rules:\n got %v\nwant %v", rules, want)
	}
	if len(errorsOf(t, map[string]any{"price": "1 2", "stock": 3.0, "rating": 1.0}, rules)) == 0 {
		t.Fatal("text a number field could not read must fail")
	}
	expectErrors(t, errorsOf(t, map[string]any{"price": nil, "stock": 3.0, "rating": 1.0}, rules), admin.ValidationErrors{})
	expectErrors(t, errorsOf(t, map[string]any{"price": 12.5, "stock": 3.0, "rating": 1.0}, rules), admin.ValidationErrors{})
}

func TestFieldLabelsReachMessages(t *testing.T) {
	ctx := admin.NewCtx(nil)
	s := admin.NewS(ctx)
	nodes := []any{s.Text("title").Label("Post title").Required()}
	_, errs, err := admin.Validate(ctx, map[string]any{}, admin.CollectRules(ctx, nodes),
		admin.ValidateOptions{Attributes: admin.CollectAttributes(ctx, nodes)})
	if err != nil {
		t.Fatal(err)
	}
	expectErrors(t, errs, admin.ValidationErrors{"title": {"The Post title field is required."}})
}

// A translatable field's own key (its locale map, in a repeater row too)
// names the field by its label, not "rows.0.title".
func TestATranslatableFieldsOwnErrorUsesItsLabel(t *testing.T) {
	ctx := admin.NewCtx(nil)
	ctx.ContentLocales = []string{"en", "uk"}
	s := admin.NewS(ctx)
	nodes := []any{
		s.Text("title").Label("Title").Translatable(),
		s.Repeater("rows").Fields(s.Text("caption").Label("Caption").Translatable()),
	}
	input := map[string]any{"title": "plain", "rows": []any{map[string]any{"caption": "plain"}}}
	_, errs, err := admin.Validate(ctx, input, admin.CollectRules(ctx, nodes),
		admin.ValidateOptions{Attributes: admin.CollectAttributes(ctx, nodes)})
	if err != nil {
		t.Fatal(err)
	}
	for key, label := range map[string]string{"title": "Title", "rows.0.caption": "Caption"} {
		if len(errs[key]) == 0 || !strings.Contains(errs[key][0], "The "+label+" field") {
			t.Errorf("%s: %v", key, errs)
		}
	}
}

func TestSometimesAndBail(t *testing.T) {
	validated, errs, err := admin.Validate(admin.NewCtx(nil), map[string]any{}, map[string][]string{"name": {"sometimes", "required", "string"}}, admin.ValidateOptions{})
	if err != nil || errs != nil || len(validated) != 0 {
		t.Fatalf("validated %v errs %v err %v", validated, errs, err)
	}
	failed := errorsOf(t, map[string]any{"name": 5.0}, map[string][]string{"name": {"bail", "string", "min:3"}})
	if len(failed["name"]) != 1 {
		t.Fatalf("bail: %v", failed)
	}
}

func TestDateRefusesImpossibleDays(t *testing.T) {
	cases := map[string]bool{"2024-02-30": false, "2024-02-29": true, "2024-02-29 10:00:00": true}
	for value, want := range cases {
		got := len(errorsOf(t, map[string]any{"d": value}, map[string][]string{"d": {"date"}})) == 0
		if got != want {
			t.Errorf("%s: want %v", value, want)
		}
	}
}

func TestNumberSignedShipsOnTheWire(t *testing.T) {
	s := admin.NewS(nil)
	wired, err := admin.Materialize(nil, s.Number("delta").Signed())
	if err != nil {
		t.Fatal(err)
	}
	raw, err := json.Marshal(wired)
	if err != nil {
		t.Fatal(err)
	}
	var node struct {
		Options map[string]any `json:"options"`
	}
	if err := json.Unmarshal(raw, &node); err != nil {
		t.Fatal(err)
	}
	if node.Options["signed"] != true {
		t.Fatalf("signed: got %v in %s", node.Options["signed"], raw)
	}
}

// Laravel compares multiple_of in exact decimals (BigDecimal), so a price of
// 19.99 is a multiple of 0.01, whether it comes as a string or a JSON number.
func TestMultipleOfIsExactForDecimalSteps(t *testing.T) {
	for _, value := range []any{"19.99", 19.99, "0.3", 0.3, "10", 10.0, "-4.5"} {
		expectErrors(t, errorsOf(t, map[string]any{"price": value},
			map[string][]string{"price": {"numeric", "multiple_of:0.01"}}), admin.ValidationErrors{})
	}
	for _, value := range []any{"19.995", 0.001, "abc"} {
		got := errorsOf(t, map[string]any{"price": value}, map[string][]string{"price": {"multiple_of:0.01"}})
		if len(got["price"]) == 0 || got["price"][0] != "The price field must be a multiple of 0.01." {
			t.Fatalf("%v: got %v", value, got)
		}
	}
	got := errorsOf(t, map[string]any{"price": "5"}, map[string][]string{"price": {"multiple_of:0"}})
	if len(got["price"]) == 0 {
		t.Fatalf("multiple_of:0 must fail, got %v", got)
	}
}

// decimal:min[,max] counts the digits after the point as written, like Laravel.
func TestDecimalRuleCountsPlaces(t *testing.T) {
	pass := map[string][]any{
		"decimal:2":   {"19.99", "-0.10", 19.99},
		"decimal:0,2": {"19", "19.9", "19.99", "+.5", 20.0},
		"decimal:1,3": {"1.5", "1.555"},
	}
	for rule, values := range pass {
		for _, value := range values {
			expectErrors(t, errorsOf(t, map[string]any{"price": value},
				map[string][]string{"price": {rule}}), admin.ValidationErrors{})
		}
	}
	cases := []struct {
		rule  string
		value any
		msg   string
	}{
		{"decimal:2", "19.9", "The price field must have 2 decimal places."},
		{"decimal:0,2", "19.999", "The price field must have 0-2 decimal places."},
		{"decimal:0,2", "abc", "The price field must have 0-2 decimal places."},
		{"decimal:0,2", "1e3", "The price field must have 0-2 decimal places."},
	}
	for _, c := range cases {
		expectErrors(t, errorsOf(t, map[string]any{"price": c.value}, map[string][]string{"price": {c.rule}}),
			admin.ValidationErrors{"price": {c.msg}})
	}
}
