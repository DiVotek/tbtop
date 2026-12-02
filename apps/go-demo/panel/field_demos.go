package panel

import (
	"fmt"
	"net/http"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"

	"app/models"
)

type placePick struct {
	CountryID *int64 `json:"country_id"`
	CityID    *int64 `json:"city_id"`
	UserID    *int64 `json:"user_id"`
}

type userPick struct {
	UserID *int64 `json:"user_id"`
}

// dependentFieldsDemoPage cascades async relations: City depends on Country, User on City.
func dependentFieldsDemoPage() *admin.Page {
	return &admin.Page{
		Path:  "dependent-fields-demo",
		Title: "Dependent fields demo",
		Nav:   &admin.NavEntry{Group: "System", Section: "demos", Label: "Dependent fields demo", Order: 97, Icon: "globe"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			form := s.FormFor[placePick]("dependentFieldsDemo",
				s.Relation("country_id").Label("Country").Searchable().
					From(model.Query[models.Country](), "name").
					Creatable([]admin.Field{
						s.Text("name").Label("Name").Required().Rules("max:255").Unique("countries", "name"),
					}, func(ctx *admin.Ctx, validated map[string]any, _ map[string]string) (map[string]any, error) {
						return insertRow(ctx, "countries", validated)
					}),
				// The cities of the picked country only: a city of another country is rejected.
				s.Relation("city_id").Label("City").Searchable().
					FromUsing(func(_ *admin.Ctx, deps map[string]string) *model.Builder[models.City] {
						return model.Query[models.City]().WhereEq("country_id", parentKey(deps["country_id"]))
					}, "name").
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
					HelperText("Disabled until a country is selected."),
				s.Relation("user_id").Label("User").Searchable().
					FromUsing(func(_ *admin.Ctx, deps map[string]string) *model.Builder[models.User] {
						return model.Query[models.User]().WhereEq("city_id", parentKey(deps["city_id"]))
					}, "name").
					DependsOn("city_id").
					WhenParentEmpty("empty").
					HelperText("Stays enabled but lists nothing until a city is selected."),
				s.ActionsRow(s.Action("save").Label("Save selection").Color("primary").Submit()),
			).Record(placePick{}).
				OnSubmit(func(_ *admin.ActionCtx, in placePick) (admin.Outcome, error) {
					return admin.NewEffects().Notify(fmt.Sprintf("Saved: country=%s, city=%s, user=%s",
						orDash(in.CountryID), orDash(in.CityID), orDash(in.UserID))), nil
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
			form := s.FormFor[userPick]("liveRegionDemo",
				s.Relation("user_id").Label("User").Searchable().From(model.Query[models.User](), "name"),
				s.LiveRegion("userCard").DependsOn("user_id").Render(userCard),
				s.ActionsRow(s.Action("save").Label("Save").Color("primary").Submit()),
			).Record(userPick{}).
				OnSubmit(func(_ *admin.ActionCtx, in userPick) (admin.Outcome, error) {
					return admin.NewEffects().Notify("Saved user " + orDash(in.UserID)), nil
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
