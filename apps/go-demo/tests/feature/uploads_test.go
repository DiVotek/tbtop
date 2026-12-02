package feature_test

import (
	"testing"

	"go.laravel.com/laraveltest"
	"go.laravel.com/webtest"

	"app/tests"
)

func TestTheUploadEndpointStoresAnImage(t *testing.T) {
	client := tests.New(t, laraveltest.FakeDisk("public", "local"))
	client.Seed("database")
	admin := seededAdmin(t, client)
	client = client.ActingAs(&admin)

	client.Upload("/admin/upload-demo/uploads/gallery", nil, webtest.File{Field: "file", Name: "cat.png", Content: pixel}).
		AssertOK().AssertJSONMatches(func(j *webtest.JSON) {
		j.Where("data.path", func(path string) bool { return len(path) > len("gallery/") })
		j.Etc()
	})
	client.Upload("/admin/upload-demo/uploads/gallery", nil, webtest.File{Field: "file", Name: "fake.png", Content: []byte("hello world")}).
		AssertStatus(422)
}
