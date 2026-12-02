package panel

import (
	"fmt"
	"net/http"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/date"
	"go.laravel.com/db"
)

func formValue(ctx *admin.ActionCtx, key string) string {
	if v := ctx.Form[key]; v != nil && v != "" {
		return admin.ToString(v)
	}

	return "—"
}

// dependentFieldsDemoPage cascades async relations: City depends on Country, User on City.
func dependentFieldsDemoPage() *admin.Page {
	return &admin.Page{
		Path:  "dependent-fields-demo",
		Title: "Dependent fields demo",
		Nav:   &admin.NavEntry{Group: "System", Section: "demos", Label: "Dependent fields demo", Order: 97, Icon: "globe"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			form := s.Form("dependentFieldsDemo",
				s.Relation("country_id").Label("Country").LabelKey("name").Searchable().
					Query(func(*admin.Ctx, map[string]string) (any, error) {
						return db.Table("countries").OrderBy("name"), nil
					}).
					Creatable([]admin.Field{
						s.Text("name").Label("Name").Required().Rules("max:255").Unique("countries", "name"),
					}, func(ctx *admin.Ctx, validated map[string]any, _ map[string]string) (map[string]any, error) {
						return insertRow(ctx, "countries", validated)
					}).
					Rules("nullable", "exists:countries,id"),
				s.Relation("city_id").Label("City").LabelKey("name").Searchable().
					Query(func(_ *admin.Ctx, deps map[string]string) (any, error) {
						return db.Table("cities").WhereEq("country_id", parentKey(deps["country_id"])).OrderBy("name"), nil
					}).
					DependsOn("country_id").
					// A new city belongs to the picked country, so the closure sets it.
					Creatable([]admin.Field{s.Text("name").Label("Name").Required().Rules("max:255")},
						func(ctx *admin.Ctx, validated map[string]any, deps map[string]string) (map[string]any, error) {
							// deps is client input: resolve the parent through its own query.
							count, err := db.Table("countries").WhereEq("id", parentKey(deps["country_id"])).Count(ctx)
							if err != nil {
								return nil, err
							}
							if count == 0 {
								return nil, &admin.HTTPError{Status: http.StatusUnprocessableEntity, Message: "Pick a country first."}
							}
							validated["country_id"] = deps["country_id"]

							return insertRow(ctx, "cities", validated)
						}).
					WhenParentEmpty("disabled").
					HelperText("Disabled until a country is selected.").
					Rules("nullable", "exists:cities,id"),
				s.Relation("user_id").Label("User").LabelKey("name").Searchable().
					Query(func(_ *admin.Ctx, deps map[string]string) (any, error) {
						return db.Table("users").WhereEq("city_id", parentKey(deps["city_id"])).OrderBy("name"), nil
					}).
					DependsOn("city_id").
					WhenParentEmpty("empty").
					HelperText("Stays enabled but lists nothing until a city is selected.").
					Rules("nullable", "exists:users,id"),
				s.ActionsRow(s.Action("save").Label("Save selection").Color("primary").Submit()),
			).Record(map[string]any{"country_id": nil, "city_id": nil, "user_id": nil}).
				OnSubmit(func(ctx *admin.ActionCtx) (admin.Outcome, error) {
					return admin.NewEffects().Notify(fmt.Sprintf("Saved: country=%s, city=%s, user=%s",
						formValue(ctx, "country_id"), formValue(ctx, "city_id"), formValue(ctx, "user_id"))), nil
				})

			return s.Stack(
				s.DisplayText("Cascading async fields").Variant("heading"),
				s.DisplayText("Country, City and User options are all backend queries. City depends on "+
					"Country; User depends on City. Changing a parent resets every field below it. "+
					"Country and City can be created from the picker.").Variant("muted"),
				form,
			), nil
		},
	}
}

// liveRegionDemoPage re-renders a server card whenever the picked user changes.
func liveRegionDemoPage() *admin.Page {
	return &admin.Page{
		Path:  "live-region-demo",
		Title: "Live region demo",
		Nav:   &admin.NavEntry{Group: "System", Section: "demos", Label: "Live region demo", Order: 98, Icon: "refresh-cw"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			form := s.Form("liveRegionDemo",
				s.Relation("user_id").Label("User").LabelKey("name").Searchable().
					Query(func(*admin.Ctx, map[string]string) (any, error) {
						return db.Table("users").OrderBy("name"), nil
					}).
					Rules("nullable", "exists:users,id"),
				s.LiveRegion("userCard").DependsOn("user_id").Render(userCard),
				s.ActionsRow(s.Action("save").Label("Save").Color("primary").Submit()),
			).Record(map[string]any{"user_id": nil}).
				OnSubmit(func(ctx *admin.ActionCtx) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Saved user " + formValue(ctx, "user_id")), nil
				})

			return s.Stack(
				s.DisplayText("Server-rendered live region").Variant("heading"),
				s.DisplayText("The card below is rendered by a Go closure. Picking a user posts the "+
					"current selection back to the server, the closure runs again, and the "+
					"fresh nodes replace the card — no page reload, no custom client code.").Variant("muted"),
				form,
			), nil
		},
	}
}

func userCard(ctx *admin.Ctx, deps map[string]string, r *admin.S) ([]admin.Node, error) {
	type card struct {
		Name    string  `db:"name"`
		Email   string  `db:"email"`
		Role    *string `db:"role"`
		City    *string `db:"city"`
		Country *string `db:"country"`
	}
	users := db.Table("users").
		LeftJoin("cities", "cities.id", "=", "users.city_id").
		LeftJoin("countries", "countries.id", "=", "cities.country_id").
		Select("users.name", "users.email", "users.role", "cities.name as city", "countries.name as country").
		WhereEq("users.id", parentKey(deps["user_id"]))
	user, err := users.First[card](ctx)
	if err != nil {
		return []admin.Node{r.DisplayAlert("Pick a user to see their card.").Color("info")}, nil
	}
	orDash := func(v *string) string {
		if v == nil || *v == "" {
			return "—"
		}

		return *v
	}

	return []admin.Node{r.Section(r.DisplayKeyValue(
		admin.KV("Email", user.Email), admin.KV("Role", orDash(user.Role)),
		admin.KV("City", orDash(user.City)), admin.KV("Country", orDash(user.Country)),
	)).Title(user.Name).Variant("card")}, nil
}

func parentKey(v string) string {
	if v == "" {
		return "0"
	}

	return v
}

// insertRow inserts values with timestamps and answers the stored row with its id.
func insertRow(ctx *admin.Ctx, table string, values map[string]any) (map[string]any, error) {
	row := db.Values{}
	for k, v := range values {
		row[k] = v
	}
	row["created_at"], row["updated_at"] = date.Now(ctx), date.Now(ctx)
	id, err := db.Table(table).InsertGetID(ctx, row)
	if err != nil {
		return nil, err
	}
	values["id"] = id

	return values, nil
}
