package commands

import (
	"context"
	"errors"
	"flag"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/console"
)

// MediaRegenerate builds the media library variants stored files lack, after a
// profile was added or changed.
type MediaRegenerate struct {
	Force   bool
	Profile string
}

func (*MediaRegenerate) Name() string { return "admin:media-regenerate" }
func (*MediaRegenerate) Description() string {
	return "Generate missing media conversion variants from the stored originals"
}

func (m *MediaRegenerate) Flags(flags *flag.FlagSet) {
	flags.BoolVar(&m.Force, "force", false, "Rebuild variants that already exist, e.g. after changing a profile's size or format")
	flags.StringVar(&m.Profile, "profile", "", "Only these profiles, comma-separated")
}

func (m *MediaRegenerate) Run(ctx context.Context, c *console.Console) error {
	var only []string
	if m.Profile != "" {
		only = strings.Split(m.Profile, ",")
	}
	result, err := admin.From(ctx).Panel("admin").RegenerateMedia(ctx, only, m.Force)
	if err != nil {
		return err
	}
	for _, failure := range result.Failed {
		c.Warn(failure.Error())
	}
	c.Infof("Wrote %d variant(s) for %d media item(s).", result.Variants, result.Media)
	if len(result.Failed) > 0 {
		return errors.New("some media items failed; see the warnings above")
	}

	return nil
}
