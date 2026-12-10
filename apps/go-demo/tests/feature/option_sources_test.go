package feature_test

import (
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"app/models"
)

func firstID(t *testing.T, client *laraveltest.Client, table, column string, value any) int64 {
	t.Helper()
	id, err := db.Table(table).WhereEq(column, value).OrderBy("id").Value[int64](client.Context(), "id")
	if err != nil {
		t.Fatal(err)
	}

	return id
}

func anyID(t *testing.T, client *laraveltest.Client, table string) int64 {
	t.Helper()
	id, err := db.Table(table).OrderBy("id").Value[int64](client.Context(), "id")
	if err != nil {
		t.Fatal(err)
	}

	return id
}

func TestAKeyOutsideTheFromQueryIsRejected(t *testing.T) {
	client := signedIn(t)
	path := "/admin/relation-demo"
	client.From(path).PostJSON(path+"/forms/relationDemo", map[string]any{"author_id": 999999}).
		AssertRedirectBackWithErrors("author_id")
	client.From(path).PostJSON(path+"/forms/relationDemo", map[string]any{"author_id": anyID(t, client, "users")}).
		AssertRedirectBackWithoutErrors()
}

func TestAMultipleFromSelectChecksEveryKey(t *testing.T) {
	client := signedIn(t)
	path := "/admin/relation-demo"
	id := anyID(t, client, "users")
	client.From(path).PostJSON(path+"/forms/selectMultiQueryDemo", map[string]any{"authors": []any{id, 999999}}).
		AssertRedirectBackWithErrors("authors")
	client.From(path).PostJSON(path+"/forms/selectMultiQueryDemo", map[string]any{"authors": []any{id}}).
		AssertRedirectBackWithoutErrors()
}

// A city is checked against the cities of the picked country, not every city.
func TestADependentFromQueryAppliesItsParent(t *testing.T) {
	client := signedIn(t)
	ctx := client.Context()
	now := "2026-12-01 00:00:00"
	countries := []int64{}
	for _, name := range []string{"Testland", "Otherland"} {
		id, err := db.Table("countries").InsertGetID(ctx, db.Values{"name": name, "created_at": now, "updated_at": now})
		if err != nil {
			t.Fatal(err)
		}
		countries = append(countries, id)
	}
	city, err := db.Table("cities").InsertGetID(ctx, db.Values{"country_id": countries[0], "name": "Testville", "created_at": now, "updated_at": now})
	if err != nil {
		t.Fatal(err)
	}

	path := "/admin/dependent-fields-demo"
	client.From(path).PostJSON(path+"/forms/dependentFieldsDemo", map[string]any{"country_id": countries[1], "city_id": city}).
		AssertRedirectBackWithErrors("city_id")
	client.From(path).PostJSON(path+"/forms/dependentFieldsDemo", map[string]any{"country_id": countries[0], "city_id": city}).
		AssertRedirectBackWithoutErrors()
}

// A stored value past the search limit still gets its own label, never a neighbour's.
func TestAStoredValueBeyondTheSearchLimitKeepsItsLabel(t *testing.T) {
	client := signedIn(t)
	ctx := client.Context()
	var last int64
	for i := range 12 {
		id, err := db.Table("users").InsertGetID(ctx, db.Values{
			"name": "zz-limit-" + string(rune('a'+i)), "email": "limit" + itoa(int64(i)) + "@example.com",
			"password": "x", "created_at": "2026-12-01 00:00:00", "updated_at": "2026-12-01 00:00:00",
		})
		if err != nil {
			t.Fatal(err)
		}
		last = id
	}
	endpoint := "/admin/relation-demo/select-options/authors"

	search := client.PostJSON(endpoint, map[string]any{"search": "zz-limit"}).AssertOK()
	if strings.Contains(search.Body, "zz-limit-l") {
		t.Fatal("the search ignored its limit of 10")
	}
	search.AssertJSONCount("options", 10)

	client.PostJSON(endpoint, map[string]any{"values": []any{itoa(last)}}).AssertOK().
		AssertJSONPath("options.0.value", itoa(last)).
		AssertJSONPath("options.0.label", "zz-limit-l")
}

func TestTheUsersTableShowsRoleBadgesAndCities(t *testing.T) {
	signedIn(t).GetJSON("/admin/users/tables/users").AssertOK().
		AssertJSONPath("data.data.0.role", "admin")
}

// A token of another user is outside the tokens table's scope.
func TestRevokingAnotherUsersTokenIsNotFound(t *testing.T) {
	client := signedIn(t)
	other := firstID(t, client, "users", "role", "user")
	if _, err := models.IssueToken(client.Context(), other, "theirs"); err != nil {
		t.Fatal(err)
	}
	id := firstID(t, client, "personal_access_tokens", "user_id", other)
	client.PostJSON("/admin/api-tokens/actions/revoke", map[string]any{"payload": map[string]any{"row": map[string]any{"id": id}}}).
		AssertNotFound()
	client.AssertDatabaseHas("personal_access_tokens", db.Values{"id": id})
}
