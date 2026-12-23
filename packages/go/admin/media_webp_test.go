package admin

import (
	"bytes"
	"image"
	"image/color"
	"image/jpeg"
	"os"
	"testing"

	"github.com/HugoSmits86/nativewebp"
)

// The fixtures are 32×32 lossy WebPs (cwebp -q 100) with white, black, red
// and blue quadrants; the wanted colours are what libwebp decodes them to.
var webpQuadrants = []struct {
	at   image.Point
	want color.NRGBA
}{
	{image.Pt(4, 4), color.NRGBA{255, 255, 255, 0}},
	{image.Pt(20, 4), color.NRGBA{0, 0, 0, 0}},
	{image.Pt(4, 20), color.NRGBA{221, 30, 31, 0}},
	{image.Pt(20, 20), color.NRGBA{39, 120, 200, 0}},
}

func TestLossyWebPDecodesToLibwebpColours(t *testing.T) {
	for file, alpha := range map[string]uint8{"quadrants-lossy.webp": 255, "quadrants-lossy-alpha.webp": 200} {
		data, err := os.ReadFile("testdata/" + file)
		if err != nil {
			t.Fatal(err)
		}
		img := decodeImage(data)
		if img == nil {
			t.Fatalf("%s: not decoded", file)
		}
		for _, q := range webpQuadrants {
			got := color.NRGBAModel.Convert(img.At(q.at.X, q.at.Y)).(color.NRGBA)
			want := q.want
			want.A = alpha
			if got != want {
				t.Errorf("%s at %v = %v, want %v", file, q.at, got, want)
			}
		}
	}
}

func TestLosslessWebPKeepsItsColours(t *testing.T) {
	src := image.NewNRGBA(image.Rect(0, 0, 4, 4))
	for i := range src.Pix {
		src.Pix[i] = 0xff
	}
	src.SetNRGBA(1, 1, color.NRGBA{0, 0, 0, 0xff})
	var buf bytes.Buffer
	if err := nativewebp.Encode(&buf, src, nil); err != nil {
		t.Fatal(err)
	}
	img := decodeImage(buf.Bytes())
	for _, p := range []image.Point{{0, 0}, {1, 1}} {
		if got, want := color.NRGBAModel.Convert(img.At(p.X, p.Y)), src.NRGBAAt(p.X, p.Y); got != want {
			t.Errorf("at %v = %v, want %v", p, got, want)
		}
	}
}

func TestJPEGStaysFullRange(t *testing.T) {
	src := image.NewNRGBA(image.Rect(0, 0, 8, 8))
	for i := range src.Pix {
		src.Pix[i] = 0xff
	}
	var buf bytes.Buffer
	if err := jpeg.Encode(&buf, src, &jpeg.Options{Quality: 95}); err != nil {
		t.Fatal(err)
	}
	img := decodeImage(buf.Bytes())
	if r, _, _, _ := img.At(2, 2).RGBA(); r>>8 < 254 {
		t.Errorf("JPEG white decoded as %d", r>>8)
	}
}
