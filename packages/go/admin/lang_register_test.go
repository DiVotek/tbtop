package admin

import (
	"testing"
	"testing/fstest"
)

// The in-memory catalog behaves as an fs.FS: fstest walks it, reads every
// file and pages its root with ReadDir(n).
func TestThePrefixedCatalogIsAValidFS(t *testing.T) {
	files, err := prefixedCatalog()
	if err != nil {
		t.Fatal(err)
	}
	if err := fstest.TestFS(files, "en.json", "uk.json"); err != nil {
		t.Fatal(err)
	}
}
