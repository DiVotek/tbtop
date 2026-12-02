package panel

import (
	"fmt"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
)

func choices(pairs ...string) []admin.Choice {
	out := []admin.Choice{}
	for i := 0; i+1 < len(pairs); i += 2 {
		out = append(out, admin.Choice{Value: pairs[i], Label: pairs[i+1]})
	}

	return out
}

func joined(v any) string {
	list, _ := v.([]any)
	parts := []string{}
	for _, item := range list {
		parts = append(parts, admin.ToString(item))
	}

	return strings.Join(parts, ", ")
}

// newFieldsPage is the choice kinds: checkbox list, toggle buttons and a slider.
func newFieldsPage() *admin.Page {
	return &admin.Page{
		Path:  "new-features",
		Title: "New field kinds (M-89)",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.DisplayText("New field kinds — interact and Save to echo the values").Variant("subheading"),
				s.Form("newFields",
					s.CheckboxList("channels").Label("Notification channels (CheckboxList)").
						Options(choices("email", "Email", "sms", "SMS", "push", "Push")...).Required().Rules("array"),
					s.ToggleButtons("plan").Label("Plan (ToggleButtons, single)").
						Options(choices("free", "Free", "pro", "Pro", "team", "Team")...).Required(),
					s.ToggleButtons("tags").Label("Tags (ToggleButtons, multiple)").Multiple().
						Options(choices("new", "New", "sale", "Sale", "hot", "Hot")...),
					s.Slider("volume").Label("Volume (Slider)").Min(0).Max(100).Step(5).Rules("numeric", "min:0", "max:100"),
					s.ActionsRow(s.Action("save").Label("Save").Color(admin.ColorPrimary).Submit()),
				).Record(map[string]any{
					"channels": []any{"email"}, "plan": "pro", "tags": []any{"new"}, "volume": 40,
				}).OnSubmit(func(ctx *admin.ActionCtx, _ map[string]any) (admin.Outcome, error) {
					f := ctx.Form

					return admin.NewEffects().Notify(fmt.Sprintf("channels=[%s] plan=%s tags=[%s] volume=%s",
						joined(f["channels"]), admin.ToString(f["plan"]), joined(f["tags"]), admin.ToString(f["volume"]))), nil
				}),
			), nil
		},
	}
}

// playgroundPage is the walking skeleton: round-trips, affixes, masks, server actions, layout.
func playgroundPage() *admin.Page {
	return &admin.Page{
		Path:  "playground",
		Title: "Walking Skeleton",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			notify := func(format, key string) func(*admin.ActionCtx, map[string]any) (admin.Outcome, error) {
				return func(_ *admin.ActionCtx, in map[string]any) (admin.Outcome, error) {
					return admin.NewEffects().Notify(fmt.Sprintf(format, admin.ToString(in[key]))), nil
				}
			}

			return s.Stack(
				s.DisplayText("Form round-trip").Variant("subheading"),
				s.Form("profile",
					s.Text("name").Label("Name").Required().Rules("max:50"),
					s.Text("email").Label("Email").Required().Rules("email"),
					s.Time("available_from").Label("Available from").MinuteStep(15).Rules("date_format:H:i"),
					s.Select("roles").Label("Roles").Multiple().
						Options(choices("admin", "Admin", "editor", "Editor", "viewer", "Viewer")...).
						Rules("in:admin,editor,viewer").
						Creatable([]admin.Field{s.Text("label").Label("Role name").Required()},
							func(_ *admin.Ctx, v map[string]any) (admin.Choice, error) {
								label := admin.ToString(v["label"])

								return admin.Choice{Value: strings.ToLower(label), Label: label}, nil
							}),
					s.ActionsRow(s.Action("save").Label("Save").Color(admin.ColorPrimary).Submit()),
				).Record(map[string]any{
					"name": "Ada", "email": "ada@example.com", "available_from": "09:30", "roles": []any{"admin"},
				}).OnSubmit(notify("Saved %s", "name")),

				s.DisplayDivider(),
				s.DisplayText("Input prefixes and suffixes").Variant("subheading"),
				s.Form("affixes",
					s.Text("domain").Label("Domain").Prefix("https://").Suffix(".com"),
					s.Number("monthly_price").Label("Monthly price").Prefix("$").Suffix("USD"),
					s.Select("billing_cycle").Label("Billing cycle").Prefix("Every").Suffix("billing").
						Options(choices("month", "Month", "year", "Year")...),
					s.Select("framework").Label("Searchable select").Searchable().
						Options(choices("laravel", "Laravel", "symfony", "Symfony")...).
						Suffix(s.Action("framework_help").Label("Help").Size("sm").
							Modal("Framework", s.DisplayText("Choose the framework used by this project."))),
					s.Select("markets").Label("Multiple select").Multiple().Prefix("Markets").
						Options(choices("eu", "Europe", "us", "United States", "apac", "Asia Pacific")...),
				).Record(map[string]any{
					"domain": "tabletop", "monthly_price": 49, "billing_cycle": "month",
					"framework": "laravel", "markets": []any{"eu", "us"},
				}),

				s.DisplayDivider(),
				s.DisplayText("Copyable & input masks").Variant("subheading"),
				s.Form("contact",
					s.Text("phone").Label("Phone").Mask("(999) 999-9999").Required().Rules("size:14").
						HelperText("Masked as you type; must be a full number."),
					s.Text("card").Label("Card number").Mask("9999 9999 9999 9999").
						HelperText("Digits group into blocks of four."),
					s.Text("api_token").Label("API token").Copyable("Token copied!").
						HelperText("Use the copy icon to grab the token."),
					s.ActionsRow(s.Action("save_contact").Label("Save").Color(admin.ColorPrimary).Submit()),
				).Record(map[string]any{"api_token": "sk_live_5f3a9c2e8b7d41", "phone": "", "card": ""}).
					OnSubmit(notify("Phone saved: %s", "phone")),

				s.DisplayDivider(),
				s.DisplayText("Server action").Variant("subheading"),
				s.ActionsRow(
					s.Action("ping").Label("Ping server").Handle(func(*admin.ActionCtx) (admin.Outcome, error) {
						return admin.NewEffects().Notify("Pong", "info"), nil
					}),
					s.Action("boom").Label("Dangerous").Color(admin.ColorDanger).
						Confirm("Really?", "This is the confirm-modal path.").
						Handle(func(*admin.ActionCtx) (admin.Outcome, error) {
							return admin.NewEffects().Notify("Boom confirmed", "warning"), nil
						}),
				),

				s.DisplayDivider(),
				s.DisplayText("Form layout: grid breakpoints, section, radio").Variant("subheading"),
				s.Form("preferences",
					s.Section(
						s.Radio("frequency").Label("Email frequency").Options(
							admin.Choice{Value: "realtime", Label: "Real-time", Description: "Send every event as it happens."},
							admin.Choice{Value: "daily", Label: "Daily digest", Description: "One summary email per day."},
							admin.Choice{Value: "off", Label: "Off", Description: "Never email me."},
						).Rules("in:realtime,daily,off"),
						s.Radio("channel").Label("Preferred channel").Inline().
							Options(choices("email", "Email", "sms", "SMS")...).Rules("in:email,sms"),
						s.Text("digest_subject").Label("Digest subject line").
							HelperText("Spans both columns on md+ screens.").
							ColumnSpan(admin.Breakpoints{MD: 2}).Rules("nullable", "max:120"),
					).Title("Notifications").Description("Choose how you want to hear from us.").
						Icon("globe").Columns(admin.Breakpoints{SM: 1, MD: 2}),
					s.Section(
						s.Boolean("beta_features").Label("Enable beta features").Rules("boolean"),
					).Title("Advanced").Description("Rarely-needed settings, collapsed by default.").
						Icon("lock").Collapsible().Collapsed().Variant("card"),
					s.ActionsRow(s.Action("save_preferences").Label("Save").Color(admin.ColorPrimary).Submit()),
				).Record(map[string]any{"frequency": "daily", "channel": "email", "digest_subject": "", "beta_features": false}).
					OnSubmit(notify("Preferences saved: %s", "frequency")),
			), nil
		},
	}
}
