# Media library

The PHP package's media library: the `media-library` page, the `media` picker
field and the API under `{prefix}/api/media` that both talk to. The routes,
JSON and rules are PHP's, so the same React client runs on it unchanged.

```ts
import { createAdmin, mediaLibraryPage } from "@tbtop/admin";
import { createMediaTables, kyselyMedia } from "@tbtop/admin/kysely";
import { localDisk } from "@tbtop/admin/local-disk";
import { sharpMedia } from "@tbtop/admin/sharp";
import sharp from "sharp";

await createMediaTables(db); // tbtop_media + tbtop_media_folders, as PHP's migrations

createAdmin({
	prefix: "/admin",
	pages: [mediaLibraryPage(), ...pages],
	disks: { public: localDisk("storage/app/public", "/storage") },
	media: {
		store: kyselyMedia(db),
		images: sharpMedia(sharp), // variants; without it images get dimensions only
		gate: "media.manage", // optional: the ability every media call needs
	},
});
```

`media` takes what `config('tbtop-admin.media')` holds in PHP:

| Option | Default | |
|---|---|---|
| `store` | (required) | `kyselyMedia(db)` on Laravel's tables, `memoryMedia()` for tests. |
| `disk` | `public` | The `disks` entry new files go to; each row keeps its own disk. |
| `accept` | PHP's list | MIME globs; `[]` allows all. HTML and the XML family are always refused. |
| `maxSize` | 10 MiB | Bytes, for upload, replace and URL import alike. |
| `conversions` | `{ format: "webp" }` | The variant encoding a profile does not set. |
| `profiles` | thumb 320×320, sm 640, md 1024, lg 1600 | `[w, h?]` or `{ width, height?, format?, quality?, fit? }`. |
| `images` | none | `sharpMedia(sharp)`, or your own `MediaImages`. |
| `gate` | none | An ability (`defineAbility`, or the context's `can`). |
| `urlImport` | any public host, 30 s | `{ allowedHosts: ["*.example.com"], timeout }`. |
| `fetch` | `publicFetch` | Replaces the URL import's download. |

A profile with no height is a srcset width, skipped for an image no wider
than it. `fit: "cover"` fills the box and crops around the centre (it needs
a height). Variants are never upscaled. A bad profile throws at startup.

## What happens to a file

The type comes from the content, not the client: a PNG named `.svg` is
refused, and so is HTML whatever it claims. SVG is cleaned by the built-in
sanitizer (allowlisted elements, no scripts, handlers, external links or CSS
that loads anything); a file it cannot parse is refused. `sanitizeSvg` in
the admin config replaces it, for uploads and the library alike.

Raster images record their upright width and height (EXIF orientation read
from the header) and get one variant per profile, written beside the
original as `tbtop-media/<hash>-<profile>.<ext>`. A failure on the way
deletes everything written. Replacing a file stores the new one first and
deletes the old files only once the row points away from them. Deleting a
row deletes it first, then its files. A folder is deleted only when empty,
checked in the same transaction.

Rows on the `url` disk (`MEDIA_LINK_DISK`, written by Go's `LinkMedia`) are
shown and downloaded through their own URLs; they have no files to delete.

## URL import

`POST api/media/import-url` and an agent's `{url}` refuse anything but
http(s), private and reserved addresses, `localhost` and `.local` names. On
Bun and Node the default `publicFetch` checks every address the host
resolves to at connect time, so a DNS rebind cannot slip past. It never
follows a redirect. On Workers it falls back to the platform's `fetch`,
which cannot reach private networks. Pass `media.fetch` to own the policy.

## From your own code

`admin.media` is the panel's `MediaLibrary` (null without `media`). It
checks no permission, as PHP's `MediaIngest`:

```ts
const row = await admin.media?.add(file, { folderId: 3, alt: "Cover" });
await admin.media?.import("https://cdn.example.com/a.png", { name: "Hero" });
admin.media?.item(row); // the wire MediaItem, with URLs

// tbtop:media-regenerate: variants for rows uploaded before a profile changed
const result = await admin.media?.regenerate({ profiles: ["thumb"], force: true });
// { media, variants, failed: [{ id, path, error }] }
```

A refused file throws `MediaRefusal` with a `reason` keyed under
`media.errors.*` (`mime_not_allowed`, `file_too_large`, `svg_invalid`,
`blocked_url`, `download_failed`) or `store_failed`.

## Over MCP

With `media` set, an agent fills a media field with
`{url, alt?, name?}` (a list of them when `multiple()`). The file goes
through the URL import, then through the field's own `accept()`; the handler
receives the item's id. A user the gate keeps out sees media fields in
`excludedFields`.

## Not ported

Go's `AddMedia` with an idempotency `Key`, `LinkMedia` and the
`source_key` column are Go-only for now.
