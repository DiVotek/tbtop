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
	// Can answers an authorize() check; nil denies every ability.
	Can  func(ability string, args ...any) bool
	User any
	// Locale is the UI locale of this request.
	Locale string
	// Messages override translated server strings by key ("action.save"),
	// above the host's lang files (Panel.Messages of the request's locale).
	Messages map[string]string
	// Strings is the host dictionary of this request's locale (Panel.Strings):
	// Text translates a string equal to one of its keys.
	Strings map[string]string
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
	return c.Can != nil && c.Can(ability, args...)
}

func (c *Ctx) location() *time.Location {
	if c == nil || c.Timezone == nil {
		return time.UTC
	}

	return c.Timezone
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

// builtinTexts are the English labels the DSL writes itself into a static
// option list (Radio Boolean and Ternary), by their catalog keys.
var builtinTexts = map[string]string{
	"Yes": "field.boolean.yes",
	"No":  "field.boolean.no",
	"Any": "field.boolean.any",
}

// Text is the host's text in the request's UI locale: the entry of the host
// dictionary (Strings) when text is one of its keys, else lang.Get of text,
// so a label written in English reads from the host's lang/*.json like any
// other text of a Laravel application; one of the panel's own builtinTexts
// the host doesn't translate reads from the panel's catalog; text as written
// when none has it.
func (c *Ctx) Text(text string) string {
	if c == nil {
		return text
	}
	if translated, ok := c.Strings[text]; ok {
		return translated
	}
	if c.panel == nil {
		// NewCtx outside a panel request (a test, a script): no application to ask.
		return text
	}
	translated := translate(c.Context, c.Locale, text)
	if key, ok := builtinTexts[text]; ok && translated == text {
		return c.Trans(key)
	}

	return translated
}

// Trans translates a server string by key in the request's locale, with
// :placeholder replacements. Panel.Messages win; then the application's
// translations (lang.Get), where the host's lang/<locale>.json overrides the
// package's own catalog, which admin.New registers with the framework; outside
// an application the embedded catalog. English is the fallback, then the key
// itself.
func (c *Ctx) Trans(key string, replace ...string) string {
	if c == nil {
		c = &Ctx{Locale: "en"}
	}
	text, ok := c.Messages[key]
	if !ok {
		text, ok = c.catalogText(key)
	}
	if !ok {
		text = key
	}
	for i := 0; i+1 < len(replace); i += 2 {
		text = strings.ReplaceAll(text, ":"+replace[i], replace[i+1])
	}

	return text
}

// catalogText is the package string for key: lang.Get in a panel request (the
// host's lang files over the registered catalog, then APP_FALLBACK_LOCALE),
// else, or when the application has none, the embedded catalog of the locale,
// then of English.
func (c *Ctx) catalogText(key string) (string, bool) {
	if c.panel != nil {
		if text := translate(c.Context, c.Locale, key); text != key {
			return text, true
		}
	}
	catalogsOnce.Do(loadCatalogs)
	if text, ok := catalogs[c.Locale][key]; ok {
		return text, true
	}
	text, ok := catalogs["en"][key]

	return text, ok
}
