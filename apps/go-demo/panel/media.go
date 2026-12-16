package panel

import (
	"bytes"
	"context"
	"image"
	"path"
	"strings"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/model"
	"go.laravel.com/storage"

	"app/models"
)

// The demo's own uploads table: a plain upload field whose file becomes a row.
// The package's media library is admin.MediaLibraryPage at /admin/media-library.

const mediaDisk = "public"

func mediaPage() *admin.Page {
	return &admin.Page{
		Path:  "media",
		Title: "Media",
		Nav:   &admin.NavEntry{Label: "Media", Icon: "image", Group: "Content", Order: 2},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.Stack(
				s.ActionsRow(s.Action("upload").Label("Upload").Color("primary").URL("/admin/media/new")),
				s.TableFor[models.Media]().Columns(
					// Only images get a preview; a blank cell beats a broken <img> for PDFs.
					admin.Col("url").Label("Preview").Image().Square().Alt("Preview").
						FormatUsing(func(url any, media models.Media) any {
							if strings.HasPrefix(media.MimeType, "image/") {
								return url
							}

							return nil
						}),
					admin.Col("filename").Label("Filename"),
					admin.Col("mime_type").Label("Type"),
					admin.Col("filesize").Label("Size"),
				).
					DefaultSort("created_at", "desc").
					RowActions(
						s.Action("edit").Label("Edit").URL("/admin/media/{row.id}/edit"),
						s.RowAction("delete", deleteMedia).Label("Delete").Color("danger").
							Confirm("Delete file?", "This cannot be undone."),
					),
			), nil
		},
	}
}

// deleteMedia removes the row and its stored file, so no file is orphaned.
func deleteMedia(ctx *admin.ActionCtx, media models.Media) (*admin.Effects, error) {
	if err := model.Delete(ctx, &media); err != nil {
		return nil, err
	}
	if err := storage.Use(mediaDisk).Delete(ctx, media.Path); err != nil {
		return nil, err
	}

	return admin.NewEffects().Notify("File deleted").RefreshTable("media"), nil
}

// NewMediaInput is the upload form's value: the stored path.
type NewMediaInput struct {
	File *string `json:"file"`
}

// MediaInput is the edit form's value.
type MediaInput struct {
	File *string `json:"file"`
	Alt  *string `json:"alt"`
}

func mediaNewPage() *admin.Page {
	return &admin.Page{
		Path:  "media/new",
		Title: "Upload media",
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			return s.FormFor[NewMediaInput]("upload",
				s.Upload("file").Label("Image").Required().Disk(mediaDisk).Directory("uploads").Accept("image/*"),
				s.SaveCancel("/admin/media"),
			).Record(map[string]any{"file": nil}).OnSubmit(func(ctx *admin.ActionCtx, in NewMediaInput) (admin.Outcome, error) {
				if in.File != nil {
					values, err := fileMetadata(ctx, *in.File)
					if err != nil {
						return nil, err
					}
					values["created_at"], values["updated_at"] = date.Now(ctx), date.Now(ctx)
					if _, err := db.Table("media").InsertGetID(ctx, values); err != nil {
						return nil, err
					}
				}

				return admin.Redirect("/admin/media"), nil
			}), nil
		},
	}
}

func mediaEditPage() *admin.Page {
	return &admin.Page{
		Path:  "media/{media}/edit",
		Title: "Edit media",
		View: func(s *admin.S, page *admin.PageCtx) (admin.Node, error) {
			media, err := model.Find[models.Media](page, page.Params["media"])
			if err != nil {
				return nil, err
			}

			return s.FormFor[MediaInput]("media",
				s.Section(
					s.Upload("file").Label("Image").Required().Rules("sometimes").
						Disk(mediaDisk).Directory("uploads").Accept("image/*"),
				).Title("Image"),
				s.Section(s.Text("alt").Label("Alt text").Rules("nullable", "max:500")).Title("Details"),
				s.SaveCancel("/admin/media"),
			).Record(map[string]any{"file": media.Path, "alt": media.Alt}).
				OnSubmit(func(ctx *admin.ActionCtx, in MediaInput) (admin.Outcome, error) {
					return saveMedia(ctx, media, in)
				}), nil
		},
	}
}

// saveMedia updates the alt text and, for a new file, its metadata; the old
// file is deleted once the row points at the new one.
func saveMedia(ctx *admin.ActionCtx, media models.Media, in MediaInput) (admin.Outcome, error) {
	values := db.Values{"alt": in.Alt}
	replaced := in.File != nil && *in.File != media.Path
	if replaced {
		meta, err := fileMetadata(ctx, *in.File)
		if err != nil {
			return nil, err
		}
		for k, v := range meta {
			values[k] = v
		}
	}
	old := media.Path
	if err := model.Update(ctx, &media, values); err != nil {
		return nil, err
	}
	if replaced {
		if err := storage.Use(mediaDisk).Delete(ctx, old); err != nil {
			return nil, err
		}
	}

	return admin.NewEffects().Notify("Saved"), nil
}

// fileMetadata reads what the media row keeps from the stored file itself.
func fileMetadata(ctx context.Context, stored string) (db.Values, error) {
	d := storage.Use(mediaDisk)
	data, err := d.Get(ctx, stored)
	if err != nil {
		return nil, err
	}
	mime, err := d.MimeType(ctx, stored)
	if err != nil {
		return nil, err
	}
	url, err := d.URL(ctx, stored)
	if err != nil {
		return nil, err
	}
	values := db.Values{
		"path": stored, "filename": path.Base(stored), "url": url, "mime_type": mime,
		"filesize": len(data), "width": nil, "height": nil,
	}
	if cfg, _, err := image.DecodeConfig(bytes.NewReader(data)); err == nil {
		values["width"], values["height"] = cfg.Width, cfg.Height
	}

	return values, nil
}
