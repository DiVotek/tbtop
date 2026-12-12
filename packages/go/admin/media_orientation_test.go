package admin

import (
	"bytes"
	"encoding/binary"
	"image"
	"image/color"
	"image/jpeg"
	"testing"
)

// jpegWithOrientation is a w×h JPEG with an EXIF APP1 segment carrying just
// the orientation tag.
func jpegWithOrientation(t *testing.T, img image.Image, orientation uint16, order interface {
	binary.ByteOrder
	binary.AppendByteOrder
}) []byte {
	t.Helper()
	var buf bytes.Buffer
	if err := jpeg.Encode(&buf, img, &jpeg.Options{Quality: 95}); err != nil {
		t.Fatal(err)
	}
	tiff := []byte("II")
	if order == binary.BigEndian {
		tiff = []byte("MM")
	}
	tiff = order.AppendUint16(tiff, 42)
	tiff = order.AppendUint32(tiff, 8)
	tiff = order.AppendUint16(tiff, 1)
	tiff = order.AppendUint16(tiff, 0x0112)
	tiff = order.AppendUint16(tiff, 3)
	tiff = order.AppendUint32(tiff, 1)
	tiff = order.AppendUint16(tiff, orientation)
	tiff = order.AppendUint16(tiff, 0)
	tiff = order.AppendUint32(tiff, 0)
	app1 := append([]byte("Exif\x00\x00"), tiff...)
	out := []byte{0xFF, 0xD8, 0xFF, 0xE1}
	out = binary.BigEndian.AppendUint16(out, uint16(len(app1)+2))
	out = append(out, app1...)

	return append(out, buf.Bytes()[2:]...)
}

func TestExifOrientationReadsEitherByteOrderAndIgnoresTheRest(t *testing.T) {
	img := image.NewNRGBA(image.Rect(0, 0, 4, 2))
	cases := map[string]struct {
		data []byte
		want int
	}{
		"little endian": {jpegWithOrientation(t, img, 6, binary.LittleEndian), 6},
		"big endian":    {jpegWithOrientation(t, img, 3, binary.BigEndian), 3},
		"out of range":  {jpegWithOrientation(t, img, 42, binary.LittleEndian), 1},
		"png":           {[]byte("\x89PNG\r\n\x1a\n"), 1},
		"truncated":     {[]byte{0xFF, 0xD8, 0xFF, 0xE1, 0x00}, 1},
		"short app1":    {[]byte("\xFF\xD8\xFF\xE1\x00\x04Exif\x00\x00II*\x00"), 1},
	}
	for name, c := range cases {
		if got := exifOrientation(c.data); got != c.want {
			t.Errorf("%s: orientation = %d, want %d", name, got, c.want)
		}
	}
}

// Each orientation stores an upright 2×3 image transformed; orient must bring
// the red top-left pixel back to the top left.
func TestOrientTurnsEachOrientationUpright(t *testing.T) {
	red := color.NRGBA{R: 255, A: 255}
	// Stored size and where the upright top-left pixel sits in the stored image.
	cases := map[int][4]int{
		1: {2, 3, 0, 0}, 2: {2, 3, 1, 0}, 3: {2, 3, 1, 2}, 4: {2, 3, 0, 2},
		5: {3, 2, 0, 0}, 6: {3, 2, 0, 1}, 7: {3, 2, 2, 1}, 8: {3, 2, 2, 0},
	}
	for o, c := range cases {
		stored := image.NewNRGBA(image.Rect(0, 0, c[0], c[1]))
		stored.Set(c[2], c[3], red)
		out := orient(stored, o)
		if b := out.Bounds(); b.Dx() != 2 || b.Dy() != 3 {
			t.Errorf("orientation %d: size %v, want 2×3", o, b.Size())
		}
		if r, _, _, _ := out.At(0, 0).RGBA(); r != 0xffff {
			t.Errorf("orientation %d: top-left = %v, want red", o, out.At(0, 0))
		}
	}
}

func TestImageSizeAndDecodeFollowTheOrientation(t *testing.T) {
	// Stored sideways (orientation 6, turn 90° clockwise): left half red, right half blue.
	img := image.NewNRGBA(image.Rect(0, 0, 40, 20))
	for x := range 40 {
		c := color.NRGBA{R: 255, A: 255}
		if x >= 20 {
			c = color.NRGBA{B: 255, A: 255}
		}
		for y := range 20 {
			img.Set(x, y, c)
		}
	}
	data := jpegWithOrientation(t, img, 6, binary.LittleEndian)

	if w, h, ok := imageSize(data); !ok || w != 20 || h != 40 {
		t.Fatalf("imageSize = %d×%d %v, want 20×40", w, h, ok)
	}
	upright := decodeImage(data)
	if b := upright.Bounds(); b.Dx() != 20 || b.Dy() != 40 {
		t.Fatalf("decoded %v, want 20×40", b.Size())
	}
	if r, _, b, _ := upright.At(10, 5).RGBA(); r < 0xc000 || b > 0x4000 {
		t.Errorf("top = %v, want red", upright.At(10, 5))
	}
	if r, _, b, _ := upright.At(10, 34).RGBA(); b < 0xc000 || r > 0x4000 {
		t.Errorf("bottom = %v, want blue", upright.At(10, 34))
	}
}
