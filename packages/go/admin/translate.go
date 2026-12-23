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
// lang/*.json and the packages' translations. ctx must carry the Laravel
// application (a request's context); Ctx.Text calls it only for a Ctx a panel
// built from a request.
func translate(ctx context.Context, locale, text string) string {
	if ctx == nil || text == "" {
		return text
	}
	if locale != "" {
		ctx = lang.WithLocale(ctx, locale)
	}

	return lang.Get(ctx, text)
}
