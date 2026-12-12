package feature_test

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"image"
	"image/color"
	"image/png"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/DiVotek/tbtop/packages/go/admin"
	"github.com/DiVotek/tbtop/packages/go/admin/admintest"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/storage"
	"go.laravel.com/webtest"

	"app/panel"
	"app/tests"
)

// librarian is a signed-in admin with faked disks; media config changes are undone.
func librarian(t *testing.T) *laraveltest.Client {
	t.Helper()
	before := *panel.MediaLibrary
	t.Cleanup(func() { *panel.MediaLibrary = before })
	client := tests.New(t, laraveltest.FakeDisk("public", "local"))
	client.Seed("database")
	admin := seededAdmin(t, client)

	return client.ActingAs(&admin)
}

func pngOf(w, h int) []byte {
	img := image.NewNRGBA(image.Rect(0, 0, w, h))
	for x := range w {
		img.Set(x, x%h, color.NRGBA{R: 200, A: 255})
	}
	var buf bytes.Buffer
	_ = png.Encode(&buf, img)

	return buf.Bytes()
}

type mediaJSON struct {
	ID       int64  `json:"id"`
	Name     string `json:"name"`
	FolderID *int64 `json:"folderId"`
	Mime     string `json:"mime"`
	Size     int64  `json:"size"`
	Width    *int   `json:"width"`
	Height   *int   `json:"height"`
	URL      string `json:"url"`
	Sizes    map[string]struct {
		URL    string `json:"url"`
		Width  int    `json:"width"`
		Height int    `json:"height"`
		Mime   string `json:"mime"`
	} `json:"sizes"`
	Tags []string `json:"tags"`
}

func upload(t *testing.T, client *laraveltest.Client, name string, content []byte, fields url.Values) mediaJSON {
	t.Helper()

	return client.Upload("/admin/api/media/upload", fields, webtest.File{Field: "file", Name: name, Content: content}).
		AssertCreated().JSON[mediaJSON]()
}

// stored are the original's and every variant's paths of a row.
func stored(t *testing.T, client *laraveltest.Client, id int64) []string {
	t.Helper()
	row, err := db.Table("tbtop_media").WhereEq("id", id).First[struct {
		Path  string  `db:"path"`
		Sizes *string `db:"sizes"`
	}](client.Context())
	if err != nil {
		t.Fatal(err)
	}
	out := []string{row.Path}
	if row.Sizes != nil {
		for _, part := range strings.Split(*row.Sizes, `"path":"`)[1:] {
			out = append(out, strings.ReplaceAll(part[:strings.Index(part, `"`)], `\/`, "/"))
		}
	}

	return out
}

func TestMediaUploadMakesVariantsWithTheirSizes(t *testing.T) {
	client := librarian(t)

	item := upload(t, client, "wide.png", pngOf(2000, 1000), nil)
	if item.ID <= 0 || item.Mime != "image/png" || *item.Width != 2000 || *item.Height != 1000 || item.URL == "" {
		t.Fatalf("item = %+v", item)
	}
	want := map[string][2]int{"thumb": {320, 160}, "sm": {640, 320}, "md": {1024, 512}, "lg": {1600, 800}}
	for name, size := range want {
		v, ok := item.Sizes[name]
		if !ok || v.Width != size[0] || v.Height != size[1] || v.Mime != "image/webp" || v.URL == "" {
			t.Errorf("variant %s = %+v, want %v webp", name, v, size)
		}
	}
	files := stored(t, client, item.ID)
	if len(files) != 5 {
		t.Fatalf("stored files = %v", files)
	}
	for _, file := range files {
		client.Disk("public").AssertExists(file)
	}
	if !strings.Contains(strings.Join(files, ","), strings.TrimSuffix(files[0], ".png")+"-thumb.webp") {
		t.Errorf("variant paths = %v", files)
	}
}

func TestMediaUploadSkipsResponsiveSizesWiderThanTheImageAndNonImages(t *testing.T) {
	client := librarian(t)

	small := upload(t, client, "small.png", pngOf(500, 250), nil)
	if len(small.Sizes) != 1 || small.Sizes["thumb"].Width != 320 {
		t.Errorf("small sizes = %+v, want thumb only", small.Sizes)
	}
	text := upload(t, client, "notes.txt", []byte("plain notes"), nil)
	if text.Width != nil || text.Height != nil || len(text.Sizes) != 0 || text.Mime != "text/plain" {
		t.Errorf("text item = %+v", text)
	}
	if text.Tags == nil {
		t.Error("tags must be an empty list, not null")
	}
}

func TestMediaUploadRefusesActiveContentOversizeAndMissingFiles(t *testing.T) {
	client := librarian(t)

	client.Upload("/admin/api/media/upload", nil, webtest.File{Field: "file", Name: "x.html", Content: []byte("<html><script>alert(1)</script>")}).
		AssertUnprocessable().AssertJSONPath("message", "This file type is not allowed.")
	client.Upload("/admin/api/media/upload", nil, webtest.File{Field: "file", Name: "fake.png", Content: []byte{0, 1, 2}}).
		AssertUnprocessable()
	client.Upload("/admin/api/media/upload", nil).AssertUnprocessable().AssertInvalid("file")
	client.Upload("/admin/api/media/upload", url.Values{"folderId": {"999"}}, webtest.File{Field: "file", Name: "a.png", Content: pixel}).
		AssertUnprocessable().AssertInvalid("folderId")

	panel.MediaLibrary.MaxSize = 100
	client.Upload("/admin/api/media/upload", nil, webtest.File{Field: "file", Name: "big.png", Content: pngOf(300, 300)}).
		AssertUnprocessable().AssertJSONPath("message", "The file exceeds the maximum allowed size.")
	client.AssertDatabaseCount("tbtop_media", 0)
}

func folder(t *testing.T, client *laraveltest.Client, name string, parent any) int64 {
	t.Helper()

	return client.PostJSON("/admin/api/media/folders", map[string]any{"name": name, "parentId": parent}).
		AssertCreated().JSON[struct {
		ID int64 `json:"id"`
	}]().ID
}

func TestMediaIndexListsAFolderLevelSearchesSortsAndPaginates(t *testing.T) {
	client := librarian(t)
	docs := folder(t, client, "Docs", nil)
	folder(t, client, "Archive", nil)
	folder(t, client, "Nested", docs)
	upload(t, client, "b_100%.txt", []byte("bb"), nil)
	upload(t, client, "a.txt", []byte("aaaa"), nil)
	upload(t, client, "bxx100y.txt", []byte("c"), nil)
	upload(t, client, "inside.txt", []byte("x"), url.Values{"folderId": {fmt.Sprint(docs)}})

	client.GetJSON("/admin/api/media?sort=name&dir=asc").AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
		j.Equals("total", 3).Count("data", 3).Equals("data.0.name", "a.txt").Equals("page", 1).Equals("perPage", 24)
		j.Count("folders", 2).Equals("folders.0.name", "Archive").Equals("folders.1.name", "Docs")
		j.Etc()
	})
	client.GetJSON("/admin/api/media?folder=" + fmt.Sprint(docs)).AssertJSONMatches(func(j *webtest.JSON) {
		j.Equals("total", 1).Equals("data.0.name", "inside.txt").Count("folders", 1).Equals("folders.0.name", "Nested").Etc()
	})
	client.GetJSON("/admin/api/media?search=" + url.QueryEscape("_100%")).AssertJSONMatches(func(j *webtest.JSON) {
		j.Equals("total", 1).Equals("data.0.name", "b_100%.txt").Etc()
	})
	client.GetJSON("/admin/api/media?sort=size&dir=desc&perPage=1&page=2").AssertJSONMatches(func(j *webtest.JSON) {
		j.Equals("total", 3).Count("data", 1).Equals("data.0.name", "b_100%.txt").Etc()
	})
	client.GetJSON("/admin/api/media?sort=drop+table&dir=sideways").AssertOK()
	client.GetJSON("/admin/api/media/folders").AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
		j.Count("", 3).Equals("0.name", "Archive").Equals("2.name", "Nested").Etc()
	})
}

func TestMediaShowsDownloadsAndAnswers404s(t *testing.T) {
	client := librarian(t)
	item := upload(t, client, "report.txt", []byte("hello"), nil)
	id := fmt.Sprint(item.ID)

	client.GetJSON("/admin/api/media/"+id).AssertOK().AssertJSONPath("name", "report.txt")
	client.Get("/admin/api/media/"+id+"/download").AssertOK().AssertDownload("report.txt").
		AssertHeader("X-Content-Type-Options", "nosniff")
	client.GetJSON("/admin/api/media/999").AssertNotFound()
	client.Get("/admin/api/media/999/download").AssertNotFound()

	if err := client.Disk("public").Delete(client.Context(), stored(t, client, item.ID)[0]); err != nil {
		t.Fatal(err)
	}
	client.Get("/admin/api/media/" + id + "/download").AssertNotFound()
}

func TestMediaPatchUpdatesDetailsWithPHPsRules(t *testing.T) {
	client := librarian(t)
	item := upload(t, client, "a.txt", []byte("a"), nil)
	docs := folder(t, client, "Docs", nil)
	at := "/admin/api/media/" + fmt.Sprint(item.ID)

	client.PatchJSON(at, map[string]any{"name": "b.txt", "alt": "Alt", "description": "Desc", "tags": []string{"x", "y"}, "folderId": docs}).
		AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
		j.Equals("name", "b.txt").Equals("alt", "Alt").Equals("description", "Desc").Equals("tags", []any{"x", "y"}).Equals("folderId", docs).Etc()
	})
	client.PatchJSON(at, map[string]any{"folderId": fmt.Sprint(docs)}).AssertOK().AssertJSONPath("folderId", docs)
	client.PatchJSON(at, map[string]any{"folderId": nil, "tags": nil}).AssertOK().
		AssertJSONPath("folderId", nil).AssertJSONPath("tags", []any{}).AssertJSONPath("name", "b.txt")
	many := make([]string, 31)
	for i := range many {
		many[i] = "t"
	}
	client.PatchJSON(at, map[string]any{"tags": many}).AssertUnprocessable().AssertInvalid("tags")
	client.PatchJSON(at, map[string]any{"tags": []string{strings.Repeat("x", 51)}}).AssertUnprocessable().AssertInvalid("tags.0")
	client.PatchJSON(at, map[string]any{"folderId": 999}).AssertUnprocessable().AssertInvalid("folderId")
	client.PatchJSON(at, map[string]any{"name": strings.Repeat("n", 256)}).AssertUnprocessable().AssertInvalid("name")
	client.PatchJSON("/admin/api/media/999", map[string]any{"name": "x"}).AssertNotFound()
}

func TestMediaReplaceSwapsFilesAndARefusedOneKeepsTheOld(t *testing.T) {
	client := librarian(t)
	item := upload(t, client, "old.png", pngOf(800, 400), nil)
	old := stored(t, client, item.ID)
	at := "/admin/api/media/" + fmt.Sprint(item.ID) + "/replace"

	client.Upload(at, nil, webtest.File{Field: "file", Name: "bad.html", Content: []byte("<html>")}).AssertUnprocessable()
	for _, file := range old {
		client.Disk("public").AssertExists(file)
	}

	fresh := client.Upload(at, nil, webtest.File{Field: "file", Name: "new.txt", Content: []byte("text now")}).AssertOK().JSON[mediaJSON]()
	if fresh.Name != "new.txt" || fresh.Mime != "text/plain" || fresh.Width != nil || len(fresh.Sizes) != 0 {
		t.Errorf("replaced item = %+v", fresh)
	}
	for _, file := range old {
		client.Disk("public").AssertMissing(file)
	}
	client.Disk("public").AssertExists(stored(t, client, item.ID)[0])
}

func TestMediaDeleteRemovesTheRowAndEveryFile(t *testing.T) {
	client := librarian(t)
	item := upload(t, client, "pic.png", pngOf(700, 300), nil)
	files := stored(t, client, item.ID)

	client.DeleteJSON("/admin/api/media/" + fmt.Sprint(item.ID)).AssertNoContent()
	client.AssertDatabaseCount("tbtop_media", 0)
	for _, file := range files {
		client.Disk("public").AssertMissing(file)
	}
	client.DeleteJSON("/admin/api/media/" + fmt.Sprint(item.ID)).AssertNotFound()
}

func TestMediaFoldersMoveRenameRefuseCyclesAndNonEmptyDeletes(t *testing.T) {
	client := librarian(t)
	parent := folder(t, client, "Parent", nil)
	child := folder(t, client, "Child", parent)
	other := folder(t, client, "Other", nil)

	client.PatchJSON("/admin/api/media/folders/"+fmt.Sprint(parent), map[string]any{"name": "Renamed"}).AssertOK().AssertJSONPath("name", "Renamed")
	client.PatchJSON("/admin/api/media/folders/"+fmt.Sprint(parent), map[string]any{"parentId": child}).
		AssertUnprocessable().AssertInvalidMessage("parentId", "The folder cannot be moved into itself or one of its subfolders.")
	client.PatchJSON("/admin/api/media/folders/"+fmt.Sprint(parent), map[string]any{"parentId": parent}).AssertUnprocessable()
	client.PatchJSON("/admin/api/media/folders/"+fmt.Sprint(child), map[string]any{"parentId": other}).AssertOK().AssertJSONPath("parentId", other)
	client.PostJSON("/admin/api/media/folders", map[string]any{"name": ""}).AssertUnprocessable().AssertInvalid("name")

	client.DeleteJSON("/admin/api/media/folders/"+fmt.Sprint(other)).AssertConflict().AssertJSONPath("message", "The folder is not empty.")
	upload(t, client, "in.txt", []byte("x"), url.Values{"folderId": {fmt.Sprint(parent)}})
	client.DeleteJSON("/admin/api/media/folders/" + fmt.Sprint(parent)).AssertConflict()
	client.DeleteJSON("/admin/api/media/folders/" + fmt.Sprint(child)).AssertNoContent()
	client.DeleteJSON("/admin/api/media/folders/" + fmt.Sprint(other)).AssertNoContent()
	client.DeleteJSON("/admin/api/media/folders/999").AssertNotFound()
}

// fetchFrom answers URL imports from canned responses, by URL.
func fetchFrom(files map[string]func() *http.Response) func(context.Context, string) (*http.Response, error) {
	return func(_ context.Context, url string) (*http.Response, error) {
		res, ok := files[url]
		if !ok {
			return nil, errors.New("unreachable")
		}

		return res(), nil
	}
}

func answer(status int, contentType string, body []byte) func() *http.Response {
	return func() *http.Response {
		return &http.Response{StatusCode: status, Header: http.Header{"Content-Type": {contentType}}, Body: io.NopCloser(bytes.NewReader(body)), ContentLength: int64(len(body))}
	}
}

func TestMediaImportsFromAURL(t *testing.T) {
	client := librarian(t)
	panel.MediaLibrary.Fetch = fetchFrom(map[string]func() *http.Response{
		"https://cdn.example.com/img/cat.png": answer(200, "image/png", pngOf(900, 900)),
		"https://CDN.example.com/img/cat.png": answer(200, "image/png", pixel),
		"https://cdn.example.com/missing.png": answer(404, "text/html", nil),
		"https://cdn.example.com/page":        answer(200, "text/html", []byte("<html>")),
		"https://cdn.example.com/lies.png":    answer(200, "image/png", []byte("<html><script>")),
	})
	docs := folder(t, client, "Docs", nil)

	item := client.PostJSON("/admin/api/media/import-url", map[string]any{"url": "https://cdn.example.com/img/cat.png", "folderId": docs}).
		AssertCreated().JSON[mediaJSON]()
	if item.Name != "cat.png" || *item.FolderID != docs || item.Sizes["thumb"].Width != 320 {
		t.Errorf("imported = %+v", item)
	}
	client.PostJSON("/admin/api/media/import-url", map[string]any{"url": "https://cdn.example.com/img/cat.png", "name": "Kitty"}).
		AssertCreated().AssertJSONPath("name", "Kitty")
	for target, message := range map[string]string{
		"https://cdn.example.com/missing.png": "Could not download the file from the given URL.",
		"https://cdn.example.com/page":        "This file type is not allowed.",
		"https://cdn.example.com/lies.png":    "This file type is not allowed.",
		"https://cdn.example.com/unknown.png": "Could not download the file from the given URL.",
		"ftp://cdn.example.com/cat.png":       "The URL is not allowed (blocked for security reasons).",
		"file:///etc/passwd":                  "The URL is not allowed (blocked for security reasons).",
	} {
		client.PostJSON("/admin/api/media/import-url", map[string]any{"url": target}).
			AssertUnprocessable().AssertJSONPath("message", message)
	}
	client.PostJSON("/admin/api/media/import-url", map[string]any{}).AssertUnprocessable().AssertInvalid("url")

	panel.MediaLibrary.MaxSize = 1000
	client.PostJSON("/admin/api/media/import-url", map[string]any{"url": "https://cdn.example.com/img/cat.png"}).
		AssertUnprocessable().AssertJSONPath("message", "The file exceeds the maximum allowed size.")

	panel.MediaLibrary.MaxSize = 0
	panel.MediaLibrary.AllowedHosts = []string{"*.EXAMPLE.com"}
	client.PostJSON("/admin/api/media/import-url", map[string]any{"url": "https://CDN.example.com/img/cat.png"}).AssertCreated()
	panel.MediaLibrary.AllowedHosts = []string{"images.example.org"}
	client.PostJSON("/admin/api/media/import-url", map[string]any{"url": "https://cdn.example.com/img/cat.png"}).
		AssertUnprocessable().AssertJSONPath("message", "The URL is not allowed (blocked for security reasons).")
	client.AssertDatabaseCount("tbtop_media", 3)
}

func TestMediaImportRefusesPrivateAddressesByDefault(t *testing.T) {
	client := librarian(t)

	for _, target := range []string{"http://127.0.0.1/a.png", "http://169.254.169.254/latest/meta-data", "http://[::1]/a.png", "http://localhost:8000/a.png"} {
		client.PostJSON("/admin/api/media/import-url", map[string]any{"url": target}).
			AssertUnprocessable().AssertJSONPath("message", "The URL is not allowed (blocked for security reasons).")
	}
}

func TestMediaAPIIsBehindAuthAndTheGate(t *testing.T) {
	signedOut(t).GetJSON("/admin/api/media").AssertUnauthorized()

	client := librarian(t)
	panel.MediaLibrary.Gate = "manage-media"
	client.GetJSON("/admin/api/media").AssertForbidden()
	client.GetJSON("/admin/api/media/folders").AssertForbidden()
	client.Upload("/admin/api/media/upload", nil, webtest.File{Field: "file", Name: "a.png", Content: pixel}).AssertForbidden()
	client.AssertDatabaseCount("tbtop_media", 0)
}

func TestTheMediaLibraryPageRendersTheClientBlock(t *testing.T) {
	client := librarian(t)

	client.Get("/admin/media-library").AssertOK().AssertProp("title", "Media Library")
}

func TestMediaRegenerateFillsMissingVariantsAndForceDropsStaleOnes(t *testing.T) {
	client := librarian(t)
	panel.MediaLibrary.Profiles = []admin.MediaProfile{{Name: "thumb", Width: 100, Height: 100}}
	item := upload(t, client, "pic.png", pngOf(1200, 600), nil)
	p := admin.From(client.Context()).Panel("admin")

	panel.MediaLibrary.Profiles = []admin.MediaProfile{{Name: "thumb", Width: 100, Height: 100}, {Name: "wide", Width: 800}}
	result, err := p.RegenerateMedia(client.Context(), nil, false)
	if err != nil || result.Variants != 1 || result.Media != 1 {
		t.Fatalf("regenerate = %+v, %v", result, err)
	}
	client.GetJSON("/admin/api/media/"+fmt.Sprint(item.ID)).AssertJSONPath("sizes.wide.width", 800).AssertJSONPath("sizes.thumb.width", 100)

	thumbJPEG := []admin.MediaProfile{{Name: "thumb", Width: 50, Height: 50, Format: "jpeg"}, {Name: "wide", Width: 800}}
	panel.MediaLibrary.Profiles = thumbJPEG
	before := stored(t, client, item.ID)
	if _, err := p.RegenerateMedia(client.Context(), []string{"thumb"}, true); err != nil {
		t.Fatal(err)
	}
	client.GetJSON("/admin/api/media/"+fmt.Sprint(item.ID)).AssertJSONPath("sizes.thumb.mime", "image/jpeg").AssertJSONPath("sizes.thumb.width", 50)
	for _, file := range before {
		if strings.HasSuffix(file, "-thumb.webp") {
			client.Disk("public").AssertMissing(file)
		}
	}
	if _, err := p.RegenerateMedia(client.Context(), []string{"nope"}, false); err == nil {
		t.Error("an unknown profile must be refused")
	}
}

func TestDemoMediaPagesCreateAndDeleteWithTheFile(t *testing.T) {
	client := librarian(t)
	path := client.Upload("/admin/media/new/uploads/file", nil, webtest.File{Field: "file", Name: "cat.png", Content: pixel}).
		AssertOK().JSON[struct {
		Data struct {
			Path string `json:"path"`
		} `json:"data"`
	}]().Data.Path
	pages := admintest.New(t, client.Client, "/admin")

	pages.Page("media/new").Form("upload").Fill(admintest.Bag{"file": path}).Submit().AssertRedirect("/admin/media")
	client.AssertDatabaseHas("media", map[string]any{"path": path, "mime_type": "image/png", "width": 1})
	id, err := db.Table("media").Value[int64](client.Context(), "id")
	if err != nil {
		t.Fatal(err)
	}
	pages.Page("media").Table("media").CallRowAction("delete", id).AssertHasNoErrors().AssertNotified("File deleted")
	client.AssertDatabaseCount("media", 0)
	client.Disk("public").AssertMissing(path)
}

// A package imports a file through Panel.ImportMedia (the cms pages API's
// POST media) with the URL import's checks; a refusal names its message.
func TestImportMediaAddsAFileForAPackage(t *testing.T) {
	client := librarian(t)
	panel.MediaLibrary.Fetch = fetchFrom(map[string]func() *http.Response{
		"https://cdn.example.com/img/cat.png": answer(200, "image/png", pngOf(40, 40)),
		"https://cdn.example.com/page":        answer(200, "text/html", []byte("<html>")),
	})
	p := admin.From(client.Context()).Panel("admin")

	item, err := p.ImportMedia(client.Context(), admin.MediaImport{URL: "https://cdn.example.com/img/cat.png", Name: "Kitty", Alt: "A cat"})
	if err != nil || item.ID == 0 || !strings.HasSuffix(item.URL, ".png") {
		t.Fatalf("ImportMedia = %+v, %v", item, err)
	}
	client.AssertDatabaseHas("tbtop_media", map[string]any{"id": item.ID, "name": "Kitty", "alt": "A cat"})

	_, err = p.ImportMedia(client.Context(), admin.MediaImport{URL: "https://cdn.example.com/page"})
	var refusal *admin.MediaRefusal
	if !errors.As(err, &refusal) || refusal.Reason != "mime_not_allowed" {
		t.Fatalf("a page = %v, want a mime_not_allowed refusal", err)
	}
	if got := (&admin.Ctx{Locale: "en"}).Trans("media.errors." + refusal.Reason); got != "This file type is not allowed." {
		t.Errorf("message = %q", got)
	}
	_, err = p.ImportMedia(client.Context(), admin.MediaImport{URL: "http://127.0.0.1/a.png"})
	if !errors.As(err, &refusal) || refusal.Reason != "blocked_url" {
		t.Errorf("a private address = %v, want blocked_url", err)
	}
	client.AssertDatabaseCount("tbtop_media", 1)
}

// A host's import adds a local file with an upload's processing; a second add
// under the same Key returns the first item without reading the file again.
func TestAddMediaAddsALocalFileOnceUnderItsKey(t *testing.T) {
	client := librarian(t)
	p := admin.From(client.Context()).Panel("admin")
	photo := filepath.Join(t.TempDir(), "Brand_Model_1.jpg")
	if err := os.WriteFile(photo, pngOf(1200, 800), 0o600); err != nil {
		t.Fatal(err)
	}

	item, err := p.AddMedia(client.Context(), admin.MediaFile{Path: photo, Key: "Brand_Model_1.jpg", Alt: "Brand Model"})
	if err != nil || item.ID == 0 || item.Existed || !strings.HasSuffix(item.URL, ".png") {
		t.Fatalf("AddMedia = %+v, %v", item, err)
	}
	client.AssertDatabaseHas("tbtop_media", map[string]any{"id": item.ID, "name": "Brand_Model_1.jpg", "alt": "Brand Model", "mime": "image/png", "source_key": "Brand_Model_1.jpg"})
	if files := stored(t, client, item.ID); len(files) != 4 {
		t.Errorf("stored files = %v, want the original and the thumb, sm and md variants", files)
	}

	if err := os.Remove(photo); err != nil {
		t.Fatal(err)
	}
	again, err := p.AddMedia(client.Context(), admin.MediaFile{Path: photo, Key: "Brand_Model_1.jpg"})
	if err != nil || again.ID != item.ID || again.URL != item.URL || !again.Existed {
		t.Fatalf("second AddMedia = %+v, %v, want item %d again", again, err, item.ID)
	}
	found, ok, err := p.FindMedia(client.Context(), "Brand_Model_1.jpg")
	if err != nil || !ok || found.ID != item.ID {
		t.Errorf("FindMedia = %+v, %v, %v", found, ok, err)
	}
	if _, ok, err := p.FindMedia(client.Context(), "Brand_Model_2.jpg"); ok || err != nil {
		t.Errorf("FindMedia of an unknown key = %v, %v", ok, err)
	}

	from, err := p.AddMedia(client.Context(), admin.MediaFile{Body: bytes.NewReader(pngOf(10, 10)), Name: "dot.png"})
	if err != nil || from.ID == item.ID {
		t.Fatalf("AddMedia from bytes = %+v, %v", from, err)
	}
	_, err = p.AddMedia(client.Context(), admin.MediaFile{Body: strings.NewReader("<html>"), Name: "page.html", Key: "page"})
	var refusal *admin.MediaRefusal
	if !errors.As(err, &refusal) || refusal.Reason != "mime_not_allowed" {
		t.Errorf("an html file = %v, want a mime_not_allowed refusal", err)
	}
	if _, err := p.AddMedia(client.Context(), admin.MediaFile{Body: bytes.NewReader(pngOf(10, 10)), Name: "long.png", Key: strings.Repeat("k", 192)}); err == nil {
		t.Error("a Key over 191 bytes was taken")
	}
	client.AssertDatabaseCount("tbtop_media", 2)
}

func TestMediaUploadSanitizesSVGAndRefusesABrokenOne(t *testing.T) {
	client := librarian(t)
	dirty := `<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><rect width="5" height="5"/></svg>`

	item := upload(t, client, "logo.svg", []byte(dirty), nil)
	if item.Mime != "image/svg+xml" || len(item.Sizes) != 0 {
		t.Errorf("svg item = %+v", item)
	}
	saved, err := client.Disk("public").Get(client.Context(), stored(t, client, item.ID)[0])
	if err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(saved), "alert") || !strings.Contains(string(saved), "<rect") {
		t.Errorf("stored svg = %s", saved)
	}
	client.Upload("/admin/api/media/upload", nil, webtest.File{Field: "file", Name: "broken.svg", Content: []byte(`<svg xmlns="http://www.w3.org/2000/svg"><g>`)}).
		AssertUnprocessable().AssertJSONPath("message", "This file is corrupted or is not a valid SVG.")
	client.Upload("/admin/upload-demo/uploads/doc", nil, webtest.File{Field: "file", Name: "logo.svg", Content: []byte(dirty)}).AssertOK()
	client.Upload("/admin/api/media/upload", nil, webtest.File{Field: "file", Name: "fake.svg", Content: pixel}).
		AssertUnprocessable().AssertJSONPath("message", "This file is corrupted or is not a valid SVG.")
	client.Upload("/admin/upload-demo/uploads/doc", nil, webtest.File{Field: "file", Name: "fake.svg", Content: pixel}).AssertUnprocessable()
	client.AssertDatabaseCount("tbtop_media", 1)
}

// A cover profile fills its box exactly: the image is scaled to cover it and
// the overflow cropped around the centre. Never upscaled: an image smaller
// than the box is cropped to the box's ratio at its own size.
func TestMediaCoverProfileCropsAroundTheCentre(t *testing.T) {
	client := librarian(t)
	panel.MediaLibrary.Profiles = []admin.MediaProfile{{Name: "square", Width: 400, Height: 400, Fit: admin.FitCover, Format: "png"}}
	// 1200×600: red left quarter, green middle half, blue right quarter.
	img := image.NewNRGBA(image.Rect(0, 0, 1200, 600))
	for x := range 1200 {
		c := color.NRGBA{G: 255, A: 255}
		switch {
		case x < 300:
			c = color.NRGBA{R: 255, A: 255}
		case x >= 900:
			c = color.NRGBA{B: 255, A: 255}
		}
		for y := range 600 {
			img.Set(x, y, c)
		}
	}
	var buf bytes.Buffer
	_ = png.Encode(&buf, img)

	item := upload(t, client, "stripes.png", buf.Bytes(), nil)
	v := item.Sizes["square"]
	if v.Width != 400 || v.Height != 400 {
		t.Fatalf("square = %+v, want 400×400", v)
	}
	var path string
	for _, file := range stored(t, client, item.ID) {
		if strings.HasSuffix(file, "-square.png") {
			path = file
		}
	}
	data, err := storage.Use("public").Get(client.Context(), path)
	if err != nil {
		t.Fatal(err)
	}
	square, err := png.Decode(bytes.NewReader(data))
	if err != nil {
		t.Fatal(err)
	}
	for _, at := range [][2]int{{1, 1}, {398, 1}, {1, 398}, {398, 398}, {200, 200}} {
		if r, g, b, _ := square.At(at[0], at[1]).RGBA(); r > 0x1000 || b > 0x1000 || g < 0xf000 {
			t.Errorf("pixel %v = %v, want the green middle only", at, square.At(at[0], at[1]))
		}
	}

	small := upload(t, client, "small.png", pngOf(300, 150), nil)
	if s := small.Sizes["square"]; s.Width != 150 || s.Height != 150 {
		t.Errorf("small square = %+v, want 150×150 (cropped, not upscaled)", s)
	}
}

func TestLinkMediaShowsAFileStoredElsewhereWithoutCopyingIt(t *testing.T) {
	client := librarian(t)
	p := admin.From(client.Context()).Panel("admin")
	link := admin.MediaLink{
		URL:   "https://cdn.example.com/photos/sofa.jpg",
		Sizes: map[string]admin.MediaLinkSize{"thumb": {URL: "https://cdn.example.com/photos/sofa-thumb.webp", Width: 320, Height: 213}},
		Width: 1500, Height: 1000, Key: "platform/sofa", Alt: "Sofa",
	}

	item, err := p.LinkMedia(client.Context(), link)
	if err != nil || item.URL != link.URL {
		t.Fatalf("LinkMedia = %+v, %v", item, err)
	}
	client.GetJSON("/admin/api/media/"+fmt.Sprint(item.ID)).AssertOK().
		AssertJSONPath("url", link.URL).AssertJSONPath("mime", "image/jpeg").AssertJSONPath("name", "sofa.jpg").
		AssertJSONPath("sizes.thumb.url", "https://cdn.example.com/photos/sofa-thumb.webp").AssertJSONPath("sizes.thumb.mime", "image/webp")
	client.Get("/admin/api/media/" + fmt.Sprint(item.ID) + "/download").AssertRedirect(link.URL)
	for file := range client.Disk("public").AllFiles(client.Context(), "") {
		t.Errorf("a link stored %s", file)
	}

	again, err := p.LinkMedia(client.Context(), link)
	if err != nil || again.ID != item.ID || !again.Existed {
		t.Errorf("second LinkMedia = %+v, %v, want item %d again", again, err, item.ID)
	}
	result, err := p.RegenerateMedia(client.Context(), nil, true)
	if err != nil || len(result.Failed) != 0 || result.Media != 0 {
		t.Errorf("regenerate over a link = %+v, %v, want it skipped", result, err)
	}
	if _, err := p.LinkMedia(client.Context(), admin.MediaLink{URL: "/storage/sofa.jpg"}); err == nil {
		t.Error("a relative URL was linked")
	}
	var refusal *admin.MediaRefusal
	if _, err := p.LinkMedia(client.Context(), admin.MediaLink{URL: "https://cdn.example.com/page.html"}); !errors.As(err, &refusal) {
		t.Errorf("an html link = %v, want a refusal", err)
	}

	client.DeleteJSON("/admin/api/media/" + fmt.Sprint(item.ID)).AssertNoContent()
	client.AssertDatabaseCount("tbtop_media", 0)
}

func TestLinkMediaAgainUnderItsKeyUpdatesTheItem(t *testing.T) {
	client := librarian(t)
	p := admin.From(client.Context()).Panel("admin")
	item, err := p.LinkMedia(client.Context(), admin.MediaLink{URL: "https://cdn.example.com/v1/sofa.jpg", Key: "platform/sofa", Alt: "Sofa", Width: 1500, Height: 1000})
	if err != nil {
		t.Fatal(err)
	}
	at := "/admin/api/media/" + fmt.Sprint(item.ID)
	client.PatchJSON(at, map[string]any{"alt": "Grey sofa"}).AssertOK()

	moved := admin.MediaLink{
		URL:   "https://cdn.example.com/v2/sofa.png",
		Sizes: map[string]admin.MediaLinkSize{"thumb": {URL: "https://cdn.example.com/v2/sofa-thumb.webp", Width: 300, Height: 200}},
		Key:   "platform/sofa", Width: 1200, Height: 800,
	}
	again, err := p.LinkMedia(client.Context(), moved)
	if err != nil || again.ID != item.ID || !again.Existed || again.URL != moved.URL {
		t.Fatalf("LinkMedia again = %+v, %v, want item %d at the new URL", again, err, item.ID)
	}
	client.GetJSON(at).AssertOK().
		AssertJSONPath("url", moved.URL).AssertJSONPath("mime", "image/png").AssertJSONPath("width", 1200).
		AssertJSONPath("sizes.thumb.url", "https://cdn.example.com/v2/sofa-thumb.webp").
		AssertJSONPath("alt", "Grey sofa").AssertJSONPath("name", "sofa.jpg")
	client.AssertDatabaseCount("tbtop_media", 1)
}

func TestLinkMediaTakesOverAnUploadedItemOnlyWithReplaceUpload(t *testing.T) {
	client := librarian(t)
	p := admin.From(client.Context()).Panel("admin")
	uploaded, err := p.AddMedia(client.Context(), admin.MediaFile{Body: bytes.NewReader(pngOf(800, 600)), Name: "sofa.png", Key: "platform/sofa"})
	if err != nil || len(stored(t, client, uploaded.ID)) == 0 {
		t.Fatalf("AddMedia = %+v, %v, want stored files", uploaded, err)
	}

	link := admin.MediaLink{URL: "https://cdn.example.com/sofa.png", Key: "platform/sofa"}
	if _, err := p.LinkMedia(client.Context(), link); !errors.Is(err, admin.ErrMediaUploaded) {
		t.Fatalf("LinkMedia over an upload without ReplaceUpload = %v, want ErrMediaUploaded", err)
	}
	files := stored(t, client, uploaded.ID)
	if kept, err := client.Disk("public").Exists(client.Context(), files[0]); err != nil || !kept {
		t.Fatalf("a refused link deleted the upload's %s: %v", files[0], err)
	}

	link.ReplaceUpload = true
	linked, err := p.LinkMedia(client.Context(), link)
	if err != nil || linked.ID != uploaded.ID || linked.URL != "https://cdn.example.com/sofa.png" {
		t.Fatalf("LinkMedia over an upload = %+v, %v", linked, err)
	}
	for file := range client.Disk("public").AllFiles(client.Context(), "") {
		t.Errorf("the upload's file %s was kept", file)
	}
	client.AssertDatabaseHas("tbtop_media", map[string]any{"id": uploaded.ID, "disk": admin.MediaLinkDisk, "source_key": "platform/sofa"})
}

// Regenerating writes the original's decoded (upright) size back to the row,
// so a phone photo stored before EXIF orientation was applied gets its sides
// fixed along with its variants.
func TestMediaRegenerateRewritesTheOriginalsSize(t *testing.T) {
	client := librarian(t)
	panel.MediaLibrary.Profiles = []admin.MediaProfile{{Name: "thumb", Width: 100, Height: 100}}
	item := upload(t, client, "pic.png", pngOf(60, 30), nil)
	if _, err := db.Table("tbtop_media").WhereEq("id", item.ID).Update(client.Context(), map[string]any{"width": 30, "height": 60}); err != nil {
		t.Fatal(err)
	}

	if _, err := admin.From(client.Context()).Panel("admin").RegenerateMedia(client.Context(), nil, true); err != nil {
		t.Fatal(err)
	}
	client.AssertDatabaseHas("tbtop_media", map[string]any{"id": item.ID, "width": 60, "height": 30})
}

func TestLinkMediaAgainWithTheSameValuesWritesNothing(t *testing.T) {
	client := librarian(t)
	p := admin.From(client.Context()).Panel("admin")
	link := admin.MediaLink{
		URL:   "https://cdn.example.com/photos/sofa.jpg",
		Sizes: map[string]admin.MediaLinkSize{"thumb": {URL: "https://cdn.example.com/photos/sofa-thumb.webp", Width: 320, Height: 213}},
		Key:   "platform/sofa", Alt: "Sofa", Width: 1500,
	}
	item, err := p.LinkMedia(client.Context(), link)
	if err != nil {
		t.Fatal(err)
	}
	past := time.Date(2020, 1, 2, 3, 4, 5, 0, time.UTC)
	if _, err := db.Table("tbtop_media").WhereEq("id", item.ID).Update(client.Context(), db.Values{"updated_at": past}); err != nil {
		t.Fatal(err)
	}

	if _, err := p.LinkMedia(client.Context(), link); err != nil {
		t.Fatal(err)
	}
	row, err := db.Table("tbtop_media").WhereEq("id", item.ID).First[struct {
		UpdatedAt time.Time `db:"updated_at"`
	}](client.Context())
	if err != nil || !row.UpdatedAt.Equal(past) {
		t.Errorf("updated_at after an unchanged link = %v, %v, want %v", row.UpdatedAt, err, past)
	}
}
