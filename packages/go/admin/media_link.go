package admin

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	stdmime "mime"
	"net/url"
	"path"
	"time"

	"go.laravel.com/db"
)

// MediaLink is a file LinkMedia adds to the library by its address: a file
// another service stores and has already cut into sizes, such as a platform's
// product photos a shop shows. The library keeps only the row.
type MediaLink struct {
	// URL is the original file's absolute http(s) address.
	URL string
	// Sizes are the variants the source has already made, by profile name
	// (thumb, sm, md, lg for DefaultMediaProfiles); a name the panel's
	// profiles lack is kept and shown all the same.
	Sizes map[string]MediaLinkSize
	// Name is the library name; "" takes the URL's file name.
	Name string
	// Mime is the file's type; "" takes the URL's extension. It must pass
	// Media.Accept.
	Mime string
	// Size is the original's size in bytes, 0 when unknown.
	Size int64
	// Width and Height are the original's pixels, 0 when unknown.
	Width, Height int
	// Key makes the link idempotent, as AddMedia's Key does: an item linked
	// before under this Key is returned as is. Needs MediaKeyMigration.
	Key string
	// FolderID is the folder it goes in; nil for the root.
	FolderID *int64
	// Alt is the alt text; "" leaves it empty.
	Alt string
	// ReplaceUpload lets the link take over an item uploaded under Key
	// (AddMedia, or a replace in the library): the item becomes a link and
	// its stored files are deleted. Without it such an item is left alone and
	// LinkMedia returns ErrMediaUploaded.
	ReplaceUpload bool
}

// ErrMediaUploaded is LinkMedia's answer when the item under the Key holds an
// uploaded file and MediaLink.ReplaceUpload is not set.
var ErrMediaUploaded = errors.New("admin: LinkMedia: the item under this Key is an upload; set ReplaceUpload to turn it into a link")

// MediaLinkSize is one variant of a MediaLink.
type MediaLinkSize struct {
	// URL is the variant's absolute http(s) address.
	URL string
	// Width and Height are its pixels.
	Width, Height int
	// Mime is its type; "" takes the URL's extension.
	Mime string
}

// MediaLinkDisk is the disk of a LinkMedia row: its path and variant paths are
// absolute URLs, so a reader of tbtop_media uses them as they are.
const MediaLinkDisk = "url"

// LinkMedia adds a file stored elsewhere to the media library without copying
// it: the row points at URL and at the variants in Sizes, so fields and pages
// use it like an uploaded item while no file lands on the panel's disk.
// Deleting the item deletes only the row; RegenerateMedia skips it; replacing
// it uploads a file of the panel's own. A type Media.Accept refuses is a
// *MediaRefusal. It needs Panel.Media and checks no permission: it is for the
// host's own code.
//
// With a Key it is an upsert, so a host can link its whole catalogue again on
// every sync: the item under that Key is returned with Existed set, after its
// URL, Sizes, Mime, Size, Width and Height are set to the given ones. Name,
// Alt and FolderID change only when given, so what staff edited in the library
// stays. An item uploaded under the Key (AddMedia, or a replace in the
// library) is ErrMediaUploaded unless ReplaceUpload is set. A call that
// changes nothing writes nothing.
func (p *Panel) LinkMedia(ctx context.Context, in MediaLink) (MediaItem, error) {
	if p.Media == nil {
		return MediaItem{}, errors.New("admin: LinkMedia needs Panel.Media")
	}
	if len(in.Key) > mediaKeyMax {
		return MediaItem{}, fmt.Errorf("admin: LinkMedia Key is longer than %d bytes", mediaKeyMax)
	}
	file, err := p.linkFile(in)
	if err != nil {
		return MediaItem{}, err
	}
	row, found, err := mediaByKey(ctx, in.Key)
	if err != nil || found {
		return relink(ctx, row, in, file, err)
	}
	id, err := mediaQuery().InsertGetID(ctx, linkRow(in, file))
	if db.IsUniqueViolation(err) && in.Key != "" {
		// Another link added the same Key in the meantime.
		if winner, found, ferr := mediaByKey(ctx, in.Key); ferr != nil || found {
			return relink(ctx, winner, in, file, ferr)
		}
	}
	if err != nil {
		return MediaItem{}, err
	}
	if row, err = findMedia(ctx, id); err != nil {
		return MediaItem{}, err
	}

	return MediaItem{ID: row.ID, URL: mediaURL(ctx, row)}, nil
}

// linkFile is the columns that describe a link's file, its addresses checked
// and its type vetted.
func (p *Panel) linkFile(in MediaLink) (db.Values, error) {
	name, err := linkFileName(in.URL)
	if err != nil {
		return nil, err
	}
	mime := fallbackTo(in.Mime, stdmime.TypeByExtension(path.Ext(name)))
	if mime == "" || !allowsMime(mime, p.Media.accept()) {
		return nil, &MediaRefusal{Reason: reasonMimeNotAllowed}
	}
	sizes := map[string]mediaVariant{}
	for profile, size := range in.Sizes {
		file, err := linkFileName(size.URL)
		if err != nil {
			return nil, fmt.Errorf("admin: LinkMedia size %q: %w", profile, err)
		}
		sizes[profile] = mediaVariant{
			Path: size.URL, Width: size.Width, Height: size.Height,
			Mime: fallbackTo(size.Mime, stdmime.TypeByExtension(path.Ext(file))),
		}
	}
	text, err := jsonText(sizes)
	if err != nil {
		return nil, err
	}

	return db.Values{
		"disk": MediaLinkDisk, "path": in.URL, "mime": mime, "size": max(in.Size, 0),
		"width": positiveOrNil(in.Width), "height": positiveOrNil(in.Height), "sizes": text,
	}, nil
}

// linkRow is the whole row of a new link.
func linkRow(in MediaLink, file db.Values) db.Values {
	name, _ := linkFileName(in.URL)
	now := time.Now().UTC()
	values := linkDetails(in)
	maps.Copy(values, file)
	values["name"] = fallbackTo(in.Name, name)
	values["created_at"], values["updated_at"] = now, now
	if in.Key != "" {
		values[mediaKeyColumn] = in.Key
	}

	return values
}

// linkDetails are the library details a link sets only when given.
func linkDetails(in MediaLink) db.Values {
	values := db.Values{}
	if in.Name != "" {
		values["name"] = in.Name
	}
	if in.Alt != "" {
		values["alt"] = in.Alt
	}
	if in.FolderID != nil {
		values["folder_id"] = in.FolderID
	}

	return values
}

// relink brings the item found under a link's Key up to the link, deleting
// the files an uploaded item had once no row points at them.
func relink(ctx context.Context, row mediaRow, in MediaLink, file db.Values, err error) (MediaItem, error) {
	if err != nil {
		return MediaItem{}, err
	}
	if !row.linked() && !in.ReplaceUpload {
		return MediaItem{}, ErrMediaUploaded
	}
	values := linkDetails(in)
	maps.Copy(values, file)
	if !row.differs(values) {
		return MediaItem{ID: row.ID, URL: mediaURL(ctx, row), Existed: true}, nil
	}
	values["updated_at"] = time.Now().UTC()
	// The path read guards the update: a replace in the library meanwhile
	// keeps its new file instead of leaving it a stray.
	n, err := mediaQuery().WhereEq("id", row.ID).WhereEq("path", row.Path).Update(ctx, values)
	if err != nil {
		return MediaItem{}, err
	}
	if n == 0 {
		return MediaItem{}, fmt.Errorf("admin: LinkMedia: item %d changed meanwhile; link it again", row.ID)
	}
	if !row.linked() {
		dropFiles(ctx, row)
	}
	updated, err := findMedia(ctx, row.ID)
	if err != nil {
		return MediaItem{}, err
	}

	return MediaItem{ID: updated.ID, URL: mediaURL(ctx, updated), Existed: true}, nil
}

// dropFiles deletes the stored files of an upload that became a link; a file
// that will not delete is logged and left as a harmless stray, as deleteMedia
// does.
func dropFiles(ctx context.Context, row mediaRow) {
	d, err := disk(row.Disk)
	if err != nil {
		slog.WarnContext(ctx, "admin: linked media left its files on an unknown disk", "id", row.ID, "disk", row.Disk, "error", err)

		return
	}
	for _, file := range row.files() {
		if err := d.Delete(ctx, file); err != nil {
			slog.WarnContext(ctx, "admin: linked media file not deleted", "id", row.ID, "path", file, "error", err)
		}
	}
}

// mediaByKey is the row added under key; found is false for "" or no row.
func mediaByKey(ctx context.Context, key string) (row mediaRow, found bool, err error) {
	if key == "" {
		return mediaRow{}, false, nil
	}
	rows, err := mediaRows().WhereEq(mediaKeyColumn, key).Limit(1).Get[mediaRow](ctx)
	if err != nil {
		return mediaRow{}, false, fmt.Errorf("admin: find media by key (is MediaKeyMigration listed?): %w", err)
	}
	if len(rows) == 0 {
		return mediaRow{}, false, nil
	}

	return rows[0], true, nil
}

// differs: writing values would change the row.
func (row mediaRow) differs(values db.Values) bool {
	current := db.Values{
		"disk": row.Disk, "path": row.Path, "mime": row.Mime, "size": row.Size,
		"width": row.Width, "height": row.Height, "sizes": row.Sizes,
		"name": row.Name, "alt": row.Alt, "folder_id": row.FolderID,
	}
	for column, value := range values {
		if columnText(value) != columnText(current[column]) {
			return true
		}
	}

	return false
}

// linkFileName is the file name of an absolute http(s) URL.
func linkFileName(raw string) (string, error) {
	u, err := url.Parse(raw)
	if err != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Host == "" {
		return "", fmt.Errorf("admin: LinkMedia needs an absolute http(s) URL, got %q", raw)
	}
	name := path.Base(u.Path)
	if name == "/" || name == "." {
		return "", fmt.Errorf("admin: LinkMedia URL %q names no file", raw)
	}

	return name, nil
}

func positiveOrNil(n int) *int64 {
	if n <= 0 {
		return nil
	}
	v := int64(n)

	return &v
}

// linked: the row points at files stored elsewhere (LinkMedia).
func (row mediaRow) linked() bool { return row.Disk == MediaLinkDisk }

// columnText is a column value as text for comparing, nil and an empty
// pointer alike.
func columnText(v any) string {
	switch p := v.(type) {
	case *string:
		if p != nil {
			return *p
		}
	case *int64:
		if p != nil {
			return fmt.Sprint(*p)
		}
	default:
		return fmt.Sprint(p)
	}

	return ""
}
