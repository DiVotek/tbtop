package admin

import (
	"context"
	"embed"
	"encoding/json"
	"strings"
	"sync"
	"time"
)

// Ctx is what one page render reads: the request's context, the panel's
// locales and timezone, the gate and the signed-in user. Outside a request
// (tests, scripts) NewCtx(nil) gives the defaults.
type Ctx struct {
	context.Context
	ContentLocales       []string
	DefaultContentLocale string
	// UnsavedGuard is the panel-wide default of a form's unsaved-changes guard.
	UnsavedGuard bool
	// Timezone is the zone the server formats dates in.
	Timezone *time.Location
	// Can answers an authorize() check; nil falls back to the abilities from DefineAbility.
	Can  func(ability string, args ...any) bool
	User any
	// Locale is the UI locale of this request.
	Locale string
	// Messages override translated server strings by key ("action.save").
	Messages map[string]string
	// ValidationMessages override validation messages by rule ("required", "max.string").
	ValidationMessages map[string]string
	// panel is the panel serving the request; nil outside one.
	panel *Panel
}

// NewCtx returns the default context around parent.
func NewCtx(parent context.Context) *Ctx {
	if parent == nil {
		parent = context.Background()
	}

	return &Ctx{
		Context:              parent,
		ContentLocales:       []string{"en"},
		DefaultContentLocale: "en",
		UnsavedGuard:         true,
		Timezone:             time.UTC,
		Locale:               "en",
	}
}

// DefaultLocale is the default content locale, or the first configured one.
func (c *Ctx) DefaultLocale() string {
	for _, locale := range c.ContentLocales {
		if locale == c.DefaultContentLocale {
			return locale
		}
	}
	if len(c.ContentLocales) > 0 {
		return c.ContentLocales[0]
	}

	return "en"
}

func (c *Ctx) can(ability string, args []any) bool {
	if c.Can != nil {
		return c.Can(ability, args...)
	}
	abilitiesMu.RLock()
	check := abilities[ability]
	abilitiesMu.RUnlock()

	return check != nil && check(c.User, args...)
}

func (c *Ctx) location() *time.Location {
	if c == nil || c.Timezone == nil {
		return time.UTC
	}

	return c.Timezone
}

var (
	abilitiesMu sync.RWMutex
	abilities   = map[string]func(user any, args ...any) bool{}
)

// DefineAbility registers a named ability that authorize() checks against the signed-in user.
func DefineAbility(name string, check func(user any, args ...any) bool) {
	abilitiesMu.Lock()
	defer abilitiesMu.Unlock()
	abilities[name] = check
}

//go:embed lang/*.json
var langFiles embed.FS

var (
	catalogsOnce sync.Once
	catalogs     map[string]map[string]string
)

func loadCatalogs() {
	catalogs = map[string]map[string]string{}
	for _, locale := range []string{"en", "uk"} {
		raw, err := langFiles.ReadFile("lang/" + locale + ".json")
		if err != nil {
			continue
		}
		strings := map[string]string{}
		if json.Unmarshal(raw, &strings) == nil {
			catalogs[locale] = strings
		}
	}
}

// Trans translates a server string by key in the request's locale, with
// :placeholder replacements; English is the fallback, then the key itself.
func (c *Ctx) Trans(key string, replace ...string) string {
	catalogsOnce.Do(loadCatalogs)
	if c == nil {
		c = &Ctx{Locale: "en"}
	}
	text, ok := c.Messages[key]
	if !ok {
		text, ok = catalogs[c.Locale][key]
	}
	if !ok {
		text, ok = catalogs["en"][key]
	}
	if !ok {
		text = key
	}
	for i := 0; i+1 < len(replace); i += 2 {
		text = strings.ReplaceAll(text, ":"+replace[i], replace[i+1])
	}

	return text
}
