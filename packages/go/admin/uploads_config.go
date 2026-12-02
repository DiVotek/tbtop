package admin

// ImageConverter converts an uploaded image for ConvertTo; nil keeps the original.
type ImageConverter func(data []byte, format string, quality int) (out []byte, mimeType, ext string, err error)

// Uploads configures the upload endpoint. Disks are the host's storage disks,
// named by Upload.Disk ("public" by default).
type Uploads struct {
	Images ImageConverter
	// SanitizeSVG cleans an SVG upload; without it SVG files are refused (active content).
	SanitizeSVG func(svg []byte) ([]byte, error)
}
