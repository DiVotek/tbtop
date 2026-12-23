package admin

import (
	"bytes"
	"embed"
	"encoding/json"
	"io"
	"io/fs"
	"maps"
	"slices"
	"time"

	laravel "go.laravel.com"
)

// langPrefix namespaces the panel's catalog keys in the app's translations,
// like a Laravel package's translations: "tbtop-admin::action.save" in lang/uk.json
// overrides the panel's "action.save" and can't collide with the host's keys.
const langPrefix = "tbtop-admin::"

//go:embed lang/laravel/*.json
var laravelLangFiles embed.FS

// registerTranslations adds to the application's translations, in this order,
// the panel's catalog under langPrefix and its translations of Laravel's own
// messages (lang/laravel/*.json: validation templates, auth and mail texts,
// keyed by their English text as `laravel lang:publish` writes them). A host
// overrides any of them in its own lang/<locale>.json and adds a language
// with a new file. The Laravel messages apply app-wide, outside the panel too.
func registerTranslations(app *laravel.Registrar) error {
	catalog, err := prefixedCatalog()
	if err != nil {
		return err
	}
	laravelMessages, err := fs.Sub(laravelLangFiles, "lang/laravel")
	if err != nil {
		return err
	}
	app.Translations(catalog)
	app.Translations(laravelMessages)

	return nil
}

// prefixedCatalog is the embedded catalog with every key under langPrefix,
// one <locale>.json per bundled locale.
func prefixedCatalog() (fs.FS, error) {
	catalogsOnce.Do(loadCatalogs)
	files := memFS{}
	for locale, lines := range catalogs {
		prefixed := make(map[string]string, len(lines))
		for key, text := range lines {
			prefixed[langPrefix+key] = text
		}
		raw, err := json.Marshal(prefixed)
		if err != nil {
			return nil, err
		}
		files[locale+".json"] = raw
	}

	return files, nil
}

// memFS is a flat, read-only directory of files held in memory.
type memFS map[string][]byte

func (m memFS) Open(name string) (fs.File, error) {
	if name == "." {
		return &memDir{fs: m}, nil
	}
	data, ok := m[name]
	if !ok {
		return nil, &fs.PathError{Op: "open", Path: name, Err: fs.ErrNotExist}
	}

	return &memFile{info: memInfo{name: name, size: int64(len(data))}, Reader: bytes.NewReader(data)}, nil
}

func (m memFS) ReadDir(name string) ([]fs.DirEntry, error) {
	if name != "." {
		return nil, &fs.PathError{Op: "readdir", Path: name, Err: fs.ErrNotExist}
	}
	entries := make([]fs.DirEntry, 0, len(m))
	for _, file := range slices.Sorted(maps.Keys(m)) {
		entries = append(entries, fs.FileInfoToDirEntry(memInfo{name: file, size: int64(len(m[file]))}))
	}

	return entries, nil
}

func (m memFS) ReadFile(name string) ([]byte, error) {
	data, ok := m[name]
	if !ok {
		return nil, &fs.PathError{Op: "read", Path: name, Err: fs.ErrNotExist}
	}

	return bytes.Clone(data), nil
}

type memFile struct {
	*bytes.Reader
	info memInfo
}

func (f *memFile) Stat() (fs.FileInfo, error) { return f.info, nil }
func (f *memFile) Close() error               { return nil }

// memDir is the open root; ReadDir pages through its entries like an
// os.File: n > 0 returns at most n and io.EOF at the end.
type memDir struct {
	fs   memFS
	read int
}

func (d *memDir) Stat() (fs.FileInfo, error) { return memInfo{name: ".", dir: true}, nil }
func (d *memDir) Read([]byte) (int, error)   { return 0, io.EOF }
func (d *memDir) Close() error               { return nil }
func (d *memDir) ReadDir(n int) ([]fs.DirEntry, error) {
	entries, _ := d.fs.ReadDir(".")
	rest := entries[d.read:]
	if n <= 0 {
		d.read = len(entries)

		return rest, nil
	}
	if len(rest) == 0 {
		return nil, io.EOF
	}
	rest = rest[:min(n, len(rest))]
	d.read += len(rest)

	return rest, nil
}

type memInfo struct {
	name string
	size int64
	dir  bool
}

func (i memInfo) Name() string       { return i.name }
func (i memInfo) Size() int64        { return i.size }
func (i memInfo) ModTime() time.Time { return time.Time{} }
func (i memInfo) IsDir() bool        { return i.dir }
func (i memInfo) Sys() any           { return nil }
func (i memInfo) Mode() fs.FileMode {
	if i.dir {
		return fs.ModeDir | 0o555
	}

	return 0o444
}
