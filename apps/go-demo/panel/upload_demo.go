package panel

import "github.com/DiVotek/tbtop/packages/go/admin"

const maxImage = 5 * 1024 * 1024

// uploadDemoPage is the inline-config upload path: disk, directory, visibility and
// image conversion live on the field; the multi media picker browses the media library.
func uploadDemoPage() *admin.Page {
	return &admin.Page{
		Path:  "upload-demo",
		Title: "Upload demo",
		Nav:   &admin.NavEntry{Group: "System", Section: "demos", Label: "Upload field demo", Order: 97, Icon: "archive"},
		View: func(s *admin.S, _ *admin.PageCtx) (admin.Node, error) {
			back := func(ctx *admin.ActionCtx, _ map[string]any) (admin.Outcome, error) {
				return admin.Redirect(ctx.URL("upload-demo")), nil
			}

			return s.Stack(
				s.DisplayText("Inline-config upload").Variant("heading"),
				s.Form("upload",
					// Public disk: stored under public:docs, publicly linkable.
					s.Upload("doc").Label("Public document").Required().
						Disk("public").Directory("docs").Visibility("public").
						Accept("image/*").MaxSize(maxImage).ConvertTo("webp").Quality(80),
					// Private disk: stored on `local`, served only through the app.
					s.Upload("secret").Label("Private document").
						Disk("local").Directory("private-docs").Visibility("private").
						Accept("image/*").MaxSize(maxImage).ConvertTo("webp").Quality(80),
					s.Upload("gallery").Label("Gallery (multi, reorderable)").
						Disk("public").Directory("gallery").Visibility("public").
						Accept("image/*").MaxSize(maxImage).Multiple().MaxFiles(8).Reorderable(),
					s.Upload("cover").Label("Cover (crop)").
						Disk("public").Directory("covers").Visibility("public").
						Accept("image/*").CropAspects("16:9", "4:3", "free").ConvertTo("webp").Quality(80),
					s.Upload("avatar").Label("Avatar (round crop)").
						Disk("public").Directory("avatars").Visibility("public").
						Accept("image/*").Crop("1:1").CropCircle(),
					s.ActionsRow(s.SaveAction()),
				).Record(map[string]any{
					"doc": "docs/sample.webp", "secret": "private-docs/sample.webp",
					"gallery": []any{}, "cover": nil, "avatar": nil,
				}).OnSubmit(back),
				s.DisplayText("Multi media picker").Variant("heading"),
				s.DisplayText("Browse the media library and pick several images at once.").Variant("muted"),
				s.Form("gallery",
					s.Media("gallery_media_ids").Label("Gallery images").Multiple().Reorderable().
						Accept("image/*").Rules("nullable", "array"),
					s.ActionsRow(s.SaveAction()),
				).OnSubmit(back),
				s.DisplayText("Upload inside a repeater").Variant("heading"),
				s.Form("slides",
					// Over MCP the row image is excluded: an agent may resend a row's
					// stored image unchanged but cannot set a new one.
					s.Repeater("slides").Label("Slides").Fields(
						s.Text("caption").Label("Caption").Required(),
						s.Upload("image").Label("Image").
							Disk("public").Directory("slides").Visibility("public").
							Accept("image/*").MaxSize(maxImage),
					),
					s.ActionsRow(s.SaveAction()),
				).Record(map[string]any{
					"slides": []any{map[string]any{"caption": "Sample", "image": "docs/sample.webp"}},
				}).OnSubmit(back),
			), nil
		},
	}
}
