package admin

import (
	"image"
	"image/color"
)

// webpToRGB turns a lossy WebP decoded by golang.org/x/image/webp into RGB the
// way libwebp does. VP8 stores BT.601 studio-range YUV (Y 16–235), but the
// decoder hands it back as an image.YCbCr, which Go reads as full-range JFIF:
// white comes out 235, black 16 and contrast drops. Lossless WebP decodes to
// NRGBA and is returned as is.
func webpToRGB(img image.Image) image.Image {
	switch m := img.(type) {
	case *image.YCbCr:
		return studioYCbCrToNRGBA(m, nil, 0)
	case *image.NYCbCrA:
		return studioYCbCrToNRGBA(&m.YCbCr, m.A, m.AStride)
	}

	return img
}

func studioYCbCrToNRGBA(m *image.YCbCr, alpha []byte, aStride int) *image.NRGBA {
	b := m.Rect
	dst := image.NewNRGBA(b)
	for y := b.Min.Y; y < b.Max.Y; y++ {
		for x := b.Min.X; x < b.Max.X; x++ {
			u, v := chromaAt(m, x, y)
			r, g, bl := vp8ToRGB(m.Y[m.YOffset(x, y)], u, v)
			a := uint8(0xff)
			if alpha != nil {
				a = alpha[(y-b.Min.Y)*aStride+(x-b.Min.X)]
			}
			dst.SetNRGBA(x, y, color.NRGBA{R: r, G: g, B: bl, A: a})
		}
	}

	return dst
}

// chromaAt is the pixel's chroma upsampled like libwebp's default "fancy"
// upsampler: 9:3:3:1 from the four nearest 4:2:0 samples, so colour edges
// stay smooth instead of turning blocky. Other ratios use the nearest sample.
func chromaAt(m *image.YCbCr, x, y int) (uint8, uint8) {
	if m.SubsampleRatio != image.YCbCrSubsampleRatio420 {
		ci := m.COffset(x, y)

		return m.Cb[ci], m.Cr[ci]
	}
	// Chroma indices as COffset counts them: absolute coordinates halved,
	// relative to the halved origin.
	r := m.Rect
	cw, ch := (r.Max.X+1)/2-r.Min.X/2, (r.Max.Y+1)/2-r.Min.Y/2
	cx, cy := x/2-r.Min.X/2, y/2-r.Min.Y/2
	nx, ny := min(max(cx+x&1*2-1, 0), cw-1), min(max(cy+y&1*2-1, 0), ch-1)
	at := func(p []byte, cx, cy int) int { return int(p[cy*m.CStride+cx]) }
	mix := func(p []byte) uint8 {
		return uint8((9*at(p, cx, cy) + 3*at(p, nx, cy) + 3*at(p, cx, ny) + at(p, nx, ny) + 8) >> 4)
	}

	return mix(m.Cb), mix(m.Cr)
}

// vp8ToRGB is libwebp's VP8YuvToRgb (src/dsp/yuv.h): 14-bit fixed point,
// BT.601 with Y scaled from 16–235 and chroma from 16–240.
func vp8ToRGB(y, u, v uint8) (uint8, uint8, uint8) {
	mult := func(v uint8, c int) int { return int(v) * c >> 8 }
	yy := mult(y, 19077)

	return clip8(yy + mult(v, 26149) - 14234),
		clip8(yy - mult(u, 6419) - mult(v, 13320) + 8708),
		clip8(yy + mult(u, 33050) - 17685)
}

func clip8(v int) uint8 {
	if v&^16383 == 0 {
		return uint8(v >> 6)
	}
	if v < 0 {
		return 0
	}

	return 255
}
