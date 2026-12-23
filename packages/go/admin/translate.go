package admin

import (
	"context"

	"go.laravel.com/lang"
	"go.laravel.com/web"
)

// localize runs a panel request in the panel's UI locale, so the framework's
// own text follows the language the user picked in the panel: lang.Get in the
// host's handlers, its validation and auth messages, and the emails a request
// sends (password reset, email verification).
func (p *Panel) localize(r *web.Request, next web.Next) *web.Response {
	return next(r.WithContext(lang.WithLocale(r, p.currentLocale(r, p.user(r)))))
}

// translate is lang.Get of text, written in English, in locale: the host's
// lang/*.json and the packages' translations. Outside a Laravel application
// (a plain context.Background in a unit test or a script) text is returned
// as written.
func translate(ctx context.Context, locale, text string) (out string) {
	if ctx == nil || text == "" {
		return text
	}
	defer func() {
		if recover() != nil {
			out = text
		}
	}()
	if locale != "" {
		ctx = lang.WithLocale(ctx, locale)
	}

	return lang.Get(ctx, text)
}
