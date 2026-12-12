package admin

import (
	"context"
	"errors"
	"fmt"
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
}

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
// it uploads a file of the panel's own. With a Key it first looks for the item
// added under that Key and returns it with Existed set. A type Media.Accept
// refuses is a *MediaRefusal. It needs Panel.Media and checks no permission:
// it is for the host's own code.
func (p *Panel) LinkMedia(ctx context.Context, in MediaLink) (MediaItem, error) {
	if p.Media == nil {
		return MediaItem{}, errors.New("admin: LinkMedia needs Panel.Media")
	}
	if len(in.Key) > mediaKeyMax {
		return MediaItem{}, fmt.Errorf("admin: LinkMedia Key is longer than %d bytes", mediaKeyMax)
	}
	if in.Key != "" {
		if item, found, err := p.FindMedia(ctx, in.Key); err != nil || found {
			return item, err
		}
	}
	values, err := p.linkValues(in)
	if err != nil {
		return MediaItem{}, err
	}
	id, err := mediaQuery().InsertGetID(ctx, values)
	if db.IsUniqueViolation(err) && in.Key != "" {
		// Another link added the same Key in the meantime.
		if item, found, ferr := p.FindMedia(ctx, in.Key); ferr != nil || found {
			return item, ferr
		}
	}
	if err != nil {
		return MediaItem{}, err
	}
	row, err := findMedia(ctx, id)
	if err != nil {
		return MediaItem{}, err
	}

	return MediaItem{ID: row.ID, URL: mediaURL(ctx, row)}, nil
}

// linkValues are the row of a link, its addresses checked and its type vetted.
func (p *Panel) linkValues(in MediaLink) (db.Values, error) {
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
	now := time.Now().UTC()
	values := db.Values{
		"disk": MediaLinkDisk, "path": in.URL, "mime": mime, "size": max(in.Size, 0),
		"width": positiveOrNil(in.Width), "height": positiveOrNil(in.Height), "sizes": text,
		"folder_id": in.FolderID, "name": fallbackTo(in.Name, name), "created_at": now, "updated_at": now,
	}
	if in.Alt != "" {
		values["alt"] = in.Alt
	}
	if in.Key != "" {
		values[mediaKeyColumn] = in.Key
	}

	return values, nil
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
