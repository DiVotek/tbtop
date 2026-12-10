package admin

import (
	"encoding/binary"
	"image"
	"image/draw"
)

// exifOrientation is a JPEG's EXIF orientation (tag 0x0112): 1 (upright)
// unless the data is a JPEG whose EXIF says otherwise. Phones store a portrait
// photo as landscape pixels plus this tag; browsers honour it, image.Decode
// does not, so a variant made from the raw pixels would come out on its side.
func exifOrientation(data []byte) int {
	if len(data) < 4 || data[0] != 0xFF || data[1] != 0xD8 {
		return 1
	}
	for at := 2; at+4 <= len(data) && data[at] == 0xFF; {
		marker, size := data[at+1], int(binary.BigEndian.Uint16(data[at+2:]))
		if marker == 0xDA || size < 2 {
			return 1
		}
		if marker == 0xE1 && size >= 8 && at+10 <= len(data) && string(data[at+4:at+10]) == "Exif\x00\x00" {
			return tiffOrientation(data[at+10 : min(len(data), at+2+size)])
		}
		at += 2 + size
	}

	return 1
}

// tiffOrientation reads the orientation tag from IFD0 of an EXIF TIFF block.
func tiffOrientation(tiff []byte) int {
	if len(tiff) < 8 {
		return 1
	}
	var order binary.ByteOrder
	switch string(tiff[:2]) {
	case "II":
		order = binary.LittleEndian
	case "MM":
		order = binary.BigEndian
	default:
		return 1
	}
	ifd := int(order.Uint32(tiff[4:]))
	if ifd < 0 || ifd+2 > len(tiff) {
		return 1
	}
	count := int(order.Uint16(tiff[ifd:]))
	for i := range count {
		entry := ifd + 2 + i*12
		if entry+12 > len(tiff) {
			return 1
		}
		if order.Uint16(tiff[entry:]) == 0x0112 {
			if v := int(order.Uint16(tiff[entry+8:])); v >= 1 && v <= 8 {
				return v
			}

			return 1
		}
	}

	return 1
}

// swapsSides is true for the orientations that turn the image a quarter (5–8).
func swapsSides(orientation int) bool { return orientation >= 5 && orientation <= 8 }

// orient turns img upright for an EXIF orientation; img itself for 1 or an
// unknown value.
func orient(img image.Image, orientation int) image.Image {
	if orientation < 2 || orientation > 8 {
		return img
	}
	b := img.Bounds()
	w, h := b.Dx(), b.Dy()
	src := image.NewNRGBA(image.Rect(0, 0, w, h))
	draw.Draw(src, src.Rect, img, b.Min, draw.Src)
	outW, outH := w, h
	if swapsSides(orientation) {
		outW, outH = h, w
	}
	dst := image.NewNRGBA(image.Rect(0, 0, outW, outH))
	for y := range h {
		for x := range w {
			dx, dy := orientedPoint(orientation, x, y, w, h)
			copy(dst.Pix[dst.PixOffset(dx, dy):][:4], src.Pix[src.PixOffset(x, y):][:4])
		}
	}

	return dst
}

// orientedPoint is where the stored pixel (x, y) of a w×h image lands once
// the image is upright.
func orientedPoint(orientation, x, y, w, h int) (int, int) {
	switch orientation {
	case 2:
		return w - 1 - x, y
	case 3:
		return w - 1 - x, h - 1 - y
	case 4:
		return x, h - 1 - y
	case 5:
		return y, x
	case 6:
		return h - 1 - y, x
	case 7:
		return h - 1 - y, w - 1 - x
	default: // 8
		return y, w - 1 - x
	}
}
