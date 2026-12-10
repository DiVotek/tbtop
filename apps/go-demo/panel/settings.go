package panel

import (
	"context"
	"fmt"
	"time"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/cache"
	"go.laravel.com/crypt"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"

	"app/models"
)

// validationRulesPage shows the fluent rule helpers rejecting bad input on the server.
func validationRulesPage() *admin.Page {
	return &admin.Page{
		Path:  "validation-rules",
		Title: "Fluent validation helpers",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("Fluent validation — try invalid input and Save to see server rejection").Variant("subheading"),
				s.Form("validated",
					s.Text("username").Label("Username (3–20 chars, alphanumeric)").Required().MinLength(3).MaxLength(20).AlphaNum(),
					s.Text("slug").Label("Slug (regex: lowercase + dashes)").Required().Regex("/^[a-z0-9-]+$/"),
					s.Number("age").Label("Age (between 18 and 99)").Required().Between(18, 99),
					s.Password("password").Label("Password (min 8 chars, must be confirmed)").Required().MinLength(8).Confirmed(),
					s.Password("password_confirmation").Label("Confirm password"),
					s.Otp("code").Label("OTP (6 digits — length drives both UI and validation)").Length(6).Required(),
					s.ActionsRow(s.Action("save").Label("Save").Color("primary").Submit()),
				).Record(map[string]any{
					"username": "jane99", "slug": "hello-world", "age": 30,
					"password": "", "password_confirmation": "", "code": "",
				}).OnSubmit(func(ctx *admin.ActionCtx, _ map[string]any) (admin.Outcome, error) {
					f := ctx.Form

					return admin.NewEffects().Notify(fmt.Sprintf("Valid! username=%s slug=%s age=%s code=%s",
						admin.ToString(f["username"]), admin.ToString(f["slug"]), admin.ToString(f["age"]), admin.ToString(f["code"]))), nil
				}),
			), nil
		},
	}
}

// softDeletesPage is the trashed/restore flow with aside filters.
func softDeletesPage() *admin.Page {
	return &admin.Page{
		Path:  "soft-deletes",
		Title: "Soft deletes",
		Nav:   &admin.NavEntry{Group: "Content", Label: "Soft deletes", Order: 5, Icon: "trash", Badge: "New", BadgeColor: "danger"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			table := s.Table("posts").Source(admin.TableSource{Table: "posts"}).Columns(
				admin.Col("title").Label("Title").Kind("text").Translatable().Searchable(),
				admin.Col("published").Label("Published").Boolean(),
			).Searchable("title").
				// Filters sit in a panel beside the table; the toolbar button hides it.
				Filters(
					s.InFilter("published").Label("Status").Options(
						admin.Choice{Value: "1", Label: "Published"}, admin.Choice{Value: "0", Label: "Draft"},
					),
					s.Daterange("published_at").Label("Published date"),
				).FiltersIn("aside").DefaultSort("id", admin.Desc).
				Query(func(*admin.Ctx) (any, error) { return db.Table("posts"), nil }).
				RowActions(
					// Returned Effects override DeleteAction's default tail.
					s.DeleteAction(func(ctx *admin.ActionCtx) (*admin.Effects, error) {
						_, err := db.Table("posts").WhereEq("id", ctx.Key()).Update(ctx, db.Values{"deleted_at": date.Now(ctx)})

						return admin.NewEffects().Notify("Post deleted").RefreshTable("posts"), err
					}).Confirm("Delete post?", "It moves to the Trashed tab."),
				)

			return s.Stack(s.SoftDeletes(table, softDeletes)), nil
		},
	}
}

type settingsInput struct {
	SiteName        string     `json:"site_name"`
	Tagline         *string    `json:"tagline"`
	MaintenanceMode bool       `json:"maintenance_mode"`
	MaxUploadMB     int64      `json:"max_upload_mb"`
	LaunchDate      *time.Time `json:"launch_date"`
}

// settingsPage edits the single settings row.
func settingsPage() *admin.Page {
	return &admin.Page{
		Path:  "settings",
		Title: "Site settings",
		Nav:   &admin.NavEntry{Group: "System", Section: "settings", Label: "Site settings", Order: 1, Icon: "settings"},
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			settings, _, err := model.FirstOrCreate[models.Setting](page, db.Values{}, db.Values{})
			if err != nil {
				return nil, err
			}
			return s.Stack(
				s.DisplayText("Site Settings").Variant("heading"),
				s.DisplayText("Manage your site configuration below.").Variant("muted"),
				s.DisplayAlert("Changes are applied immediately after saving.").Title("Heads up").Color("info"),
				s.DisplayDivider(),
				s.DisplayHtml(`<p>For help, visit <a href="https://example.com/docs" target="_blank">the docs</a>.</p>`),
				s.FormFor[settingsInput]("settings",
					s.Section(
						s.Text("site_name").Label("Site name").Required().Rules("max:200"),
						s.Text("tagline").Label("Tagline"),
					).Title("Site"),
					s.Section(
						s.Boolean("maintenance_mode").Label("Maintenance mode").Rules("boolean"),
						s.Number("max_upload_mb").Label("Max upload (MB)").Set("min", 0).Set("step", 1).Required().Rules("integer", "min:0"),
						s.Date("launch_date").Label("Launch date").Rules("nullable", "date"),
					).Title("Operations"),
					s.ActionsRow(s.SaveAction()),
				).Record(settings).OnSubmit(func(ctx *admin.ActionCtx, in settingsInput) (admin.Outcome, error) {
					err := model.Update(ctx, &settings, db.Values{
						"site_name": in.SiteName, "tagline": in.Tagline, "maintenance_mode": in.MaintenanceMode,
						"max_upload_mb": in.MaxUploadMB, "launch_date": in.LaunchDate,
					})

					return admin.NewEffects().Notify("Saved"), err
				}),
			), nil
		},
	}
}

// generalSettingsPage nests under Site settings in the sidebar.
func generalSettingsPage() *admin.Page {
	return &admin.Page{
		Path:  "settings/general",
		Title: "General settings",
		Nav:   &admin.NavEntry{Group: "System", Label: "General", Order: 1, Parent: "settings"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("General settings").Variant("heading"),
				s.DisplayText("Nested under Site settings — see NavEntry.Parent.").Variant("muted"),
			), nil
		},
	}
}

const mailKey = "demo.mail"

var mailSecrets = []string{"password", "api_key"}

// mailSettingsPage keeps secrets encrypted in the cache; the browser never sees them.
func mailSettingsPage() *admin.Page {
	return &admin.Page{
		Path:  "settings/mail",
		Title: "Mail settings",
		Nav:   &admin.NavEntry{Group: "System", Label: "Mail", Order: 2, Parent: "settings"},
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			stored, err := storedMail(page)
			if err != nil {
				return nil, err
			}

			return s.Stack(
				s.DisplayText("Mail settings").Variant("heading"),
				s.DisplayText("Nested under Site settings — see NavEntry.Parent.").Variant("muted"),
				s.Form("mail",
					s.Section(
						s.Text("host").Label("Host").Required(),
						s.Password("password").Label("Password").Secret(),
						s.Password("api_key").Label("Provider API key").
							// Opt-in: the last four characters reach the browser. Fine for a
							// long provider key you need to recognise; leave Preview off a password.
							Preview(func(key string) string {
								if len(key) < 4 {
									return "…"
								}

								return "…" + key[len(key)-4:]
							}).
							Clearable().
							HelperText("Stored encrypted. Leave it alone to keep the current key."),
					).Title("SMTP"),
					s.Action("save").Label("Save").Color("primary").Submit(),
				).Record(stored).OnSubmit(func(ctx *admin.ActionCtx, _ map[string]any) (admin.Outcome, error) {
					if err := storeMail(ctx, ctx.Form); err != nil {
						return nil, err
					}

					return admin.NewEffects().Notify("Mail settings saved"), nil
				}),
			), nil
		},
	}
}

// rawMail is the cached settings, secrets encrypted; seeded on first read.
func rawMail(ctx context.Context) (map[string]any, error) {
	raw, ok, err := cache.Get[map[string]any](ctx, mailKey)
	if err != nil || ok {
		return raw, err
	}
	key, err := crypt.EncryptString(ctx, "re_demo_8f2a91c4")

	return map[string]any{"host": "smtp.example.com", "password": nil, "api_key": key}, err
}

// storedMail is the settings with secrets decrypted, as an encrypted cast gives them.
func storedMail(ctx context.Context) (map[string]any, error) {
	out, err := rawMail(ctx)
	if err != nil {
		return nil, err
	}
	for _, key := range mailSecrets {
		payload, ok := out[key].(string)
		if !ok {
			out[key] = nil

			continue
		}
		if out[key], err = crypt.DecryptString(ctx, payload); err != nil {
			return nil, err
		}
	}

	return out, nil
}

// storeMail merges the form in: an absent secret keeps the stored value, null clears it.
func storeMail(ctx context.Context, form map[string]any) error {
	raw, err := rawMail(ctx)
	if err != nil {
		return err
	}
	for key, value := range form {
		if text, ok := value.(string); ok && (key == "password" || key == "api_key") {
			if value, err = crypt.EncryptString(ctx, text); err != nil {
				return err
			}
		}
		raw[key] = value
	}

	return cache.Put(ctx, mailKey, raw, 10*365*24*time.Hour)
}
