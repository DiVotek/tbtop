package main

import "text/template"

var panelTemplate = template.Must(template.New("panel").Parse(`// Package panel is the app's admin panel. List a page in Pages to serve it;
// ` + "`go run . make:tbtop-resource Post`" + ` writes the pages of a model and lists them.
package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
{{- if .Auth}}
	"github.com/DiVotek/tbtop/packages/go/admin/adminauth"
{{- else}}
	"go.laravel.com/auth"
{{- end}}
	"go.laravel.com/web"

	"{{.Module}}/models"
)

// Admin is the panel served under {{.Prefix}}. It renders with the prebuilt
// admin client the module embeds: the app needs no Vite entry for it.
func Admin() *admin.Panel {
	return &admin.Panel{
		ID:     "admin",
		Prefix: "{{.Prefix}}",
		Brand:  "Admin",
		User: func(r *web.Request) any {
			// A nil *User in an interface is not nil: a guest is an untyped nil.
			if user := models.CurrentUser(r.Context()); user != nil {
				return user
			}
			return nil
		},
{{- if .Auth}}
		// Sign-in, password reset, profile and email verification at
		// {{.Prefix}}/login, {{.Prefix}}/profile …; they fill in LoginPath and Logout.
		Packages: []admin.Package{&adminauth.Auth[models.User]{ {{- if .TwoFactor}}TwoFactor: true{{end -}} }},
{{- else}}
		// Guests are sent to the app's own sign-in page.
		LoginPath: "/login",
		Logout:    auth.Logout,
{{- end}}
		Driver:    admin.SQLDriver{},
		HostRules: admin.DatabaseHostRules(),
{{- if .Media}}
		// The media library at {{.Prefix}}/media-library and the media picker fields.
		Media: &admin.Media{},
{{- end}}
		Pages: []*admin.Page{
			dashboardPage(),
{{- if .Media}}
			admin.MediaLibraryPage(),
{{- end}}
		},
	}
}
`))

var dashboardTemplate = template.Must(template.New("dashboard").Parse(`package panel

import (
	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/db"
)

// dashboardPage is the panel's home page, at {{.Prefix}}.
func dashboardPage() *admin.Page {
	return &admin.Page{
		Path:  "",
		Title: "Dashboard",
		Nav:   &admin.NavEntry{Label: "Dashboard", Icon: "home"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.Grid(admin.Cols(3),
					s.Stat("Users").Value(admin.StatValue(func(ctx *admin.Ctx, _ map[string]any) (any, error) {
						return db.Table("users").Count(ctx)
					})).Icon("users"),
				),
				s.DisplayText("Add pages to Pages in panel/panel.go, or run ` + "`go run . make:tbtop-resource Post`" + `.").Variant("muted"),
			), nil
		},
	}
}
`))

var adminUserTemplate = template.Must(template.New("admin_user").Parse(`package commands

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"time"

	"go.laravel.com/console"
	"go.laravel.com/db"
	"go.laravel.com/hash"
	"go.laravel.com/model"

	"{{.Module}}/models"
)

// AdminUser creates a user who can sign in to the admin panel. Its email
// counts as verified, so the panel does not hold the user back for it.
type AdminUser struct {
	name, email, password string
}

func (*AdminUser) Name() string { return "admin:user" }

func (*AdminUser) Description() string {
	return "Create a user who can sign in to the admin panel"
}

func (u *AdminUser) Flags(flags *flag.FlagSet) {
	flags.StringVar(&u.name, "name", "", "The user's ` + "`name`" + ` (asked when left out)")
	flags.StringVar(&u.email, "email", "", "The ` + "`email`" + ` they sign in with (asked when left out)")
	flags.StringVar(&u.password, "password", "", "The ` + "`password`" + ` (asked when left out; prefer the prompt, flags stay in the shell history)")
}

func (u *AdminUser) Run(ctx context.Context, c *console.Console) error {
	var err error
	if u.name == "" {
		if u.name, err = c.Ask(ctx, "Name", console.Required()); err != nil {
			return err
		}
	}
	if u.email == "" {
		if u.email, err = c.Ask(ctx, "Email", console.Required()); err != nil {
			return err
		}
	}
	if u.password == "" {
		if u.password, err = c.Secret(ctx, "Password", console.Required()); err != nil {
			return err
		}
	}
	if len(u.password) < 8 {
		return errors.New("the password needs at least 8 characters")
	}
	hashed, err := hash.Make(ctx, u.password)
	if err != nil {
		return err
	}
	verified := time.Now()
	user := models.User{Name: u.name, Email: u.email, Password: hashed, EmailVerifiedAt: &verified}
	if err := model.Create(ctx, &user); err != nil {
		if db.IsUniqueViolation(err) {
			return fmt.Errorf("a user with email %q exists already", u.email)
		}

		return err
	}
	c.Successf("Created %s: sign in at {{.Prefix}}/login.", user.Email)

	return nil
}
`))
