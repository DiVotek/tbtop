package feature_test

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"strings"
	"testing"

	"go.laravel.com/laraveltest"

	"app/models"
	"app/panel"
	"app/tests"
)

// A 1x1 PNG.
var pixel = []byte("\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\x00\x05\x00\x01\xff\x89\x99=\x1d\x00\x00\x00\x00IEND\xaeB`\x82")

// remoteAgent is an agent whose {url} downloads answer from files, by URL.
func remoteAgent(t *testing.T, files map[string][]byte) *laraveltest.Client {
	t.Helper()
	before := panel.FetchRemote
	t.Cleanup(func() { panel.FetchRemote = before })
	panel.FetchRemote = func(_ context.Context, url string) (*http.Response, error) {
		body, ok := files[url]
		if !ok {
			return nil, errors.New("unreachable")
		}

		return &http.Response{StatusCode: 200, Header: http.Header{}, Body: io.NopCloser(bytes.NewReader(body))}, nil
	}
	client := tests.New(t, laraveltest.FakeDisk("public", "local"))
	client.Seed("database")
	admin := seededAdmin(t, client)
	token, err := models.IssueToken(client.Context(), admin.ID, "test")
	if err != nil {
		t.Fatal(err)
	}

	return client.WithToken(token)
}

func TestMCPListsUploadFieldsWhenTheHostFetchesURLs(t *testing.T) {
	out, _ := call(t, remoteAgent(t, nil), "search", map[string]any{"page": "upload-demo"})
	body, _ := json.Marshal(out)
	for _, want := range []string{`"name":"doc"`, `"value":"{url}"`, `"accept":["image/*"]`} {
		if !strings.Contains(string(body), want) {
			t.Errorf("upload form lacks %s: %s", want, body)
		}
	}
}

func TestMCPStoresAnUploadFromAURL(t *testing.T) {
	client := remoteAgent(t, map[string][]byte{"https://example.com/cat.png": pixel})

	out, isError := call(t, client, "execute", map[string]any{"id": "upload-demo:upload", "form": map[string]any{
		"doc": map[string]any{"url": "https://example.com/cat.png"}, "secret": "private-docs/sample.webp",
	}})
	if isError {
		t.Fatalf("execute failed: %v", out)
	}
	files := []string{}
	for file, err := range client.Disk("public").Files(client.Context(), "docs") {
		if err != nil {
			t.Fatal(err)
		}
		files = append(files, file)
	}
	if len(files) != 1 || !strings.HasSuffix(files[0], ".png") {
		t.Fatalf("expected one stored png under docs, got %v", files)
	}
}

func TestMCPRefusesAnUnreachableURL(t *testing.T) {
	out, isError := call(t, remoteAgent(t, nil), "execute", map[string]any{"id": "upload-demo:upload", "form": map[string]any{
		"doc": map[string]any{"url": "https://example.com/missing.png"},
	}})
	if !isError || !strings.Contains(PHPText(out), "doc: Could not download the file") {
		t.Fatalf("expected a download error, got %v", out)
	}
}

func TestMCPRefusesANonHTTPURL(t *testing.T) {
	out, isError := call(t, remoteAgent(t, nil), "execute", map[string]any{"id": "upload-demo:upload", "form": map[string]any{
		"doc": map[string]any{"url": "file:///etc/passwd"},
	}})
	if !isError || !strings.Contains(PHPText(out), "blocked for security reasons") {
		t.Fatalf("expected a blocked URL, got %v", out)
	}
}

func TestMCPRefusesAMediaChangeWithoutURL(t *testing.T) {
	out, isError := call(t, remoteAgent(t, nil), "execute", map[string]any{"id": "upload-demo:upload", "form": map[string]any{
		"doc": "docs/someone-elses.webp",
	}})
	if !isError || !strings.Contains(PHPText(out), "Send a file field as {url}") {
		t.Fatalf("expected a refused change, got %v", out)
	}
}

// PHPText is the tool answer as one string.
func PHPText(out map[string]any) string {
	raw, _ := json.Marshal(out)

	return string(raw)
}
