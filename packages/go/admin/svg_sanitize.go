package admin

import (
	"bytes"
	"encoding/xml"
	"errors"
	"io"
	"regexp"
	"strings"
)

// ErrInvalidSVG is SanitizeSVG's refusal: not well-formed XML, a DOCTYPE or
// entity declaration, or no svg root.
var ErrInvalidSVG = errors.New("admin: not a valid SVG")

// svgElements are the elements SanitizeSVG keeps (enshrined/svg-sanitize's SVG
// allowlist, which PHP uses); anything else goes with its whole subtree:
// script, foreignObject, iframe, animate/set (they can rewrite href)…
var svgElements = map[string]bool{}

func init() {
	for _, name := range strings.Fields(`a circle clippath defs desc ellipse feblend fecolormatrix
		fecomponenttransfer fecomposite feconvolvematrix fediffuselighting fedisplacementmap
		fedistantlight fedropshadow feflood fefunca fefuncb fefuncg fefuncr fegaussianblur feimage
		femerge femergenode femorphology feoffset fepointlight fespecularlighting fespotlight fetile
		feturbulence filter font g glyph glyphref hkern image line lineargradient marker mask metadata
		mpath path pattern polygon polyline radialgradient rect stop style svg switch symbol text
		textpath title tref tspan use view vkern`) {
		svgElements[name] = true
	}
}

var (
	// cssDanger is CSS that loads or runs something: scripts, imports, behaviours.
	cssDanger = regexp.MustCompile(`(?i)javascript:|vbscript:|expression\s*\(|@import|behavior\s*:|-moz-binding`)
	// cssRemote is a url() that is not a same-document #reference.
	cssRemote = regexp.MustCompile(`(?i)url\s*\(\s*['"]?\s*[^#'"\s)]`)
	// rasterData is the one data: URI an image may embed.
	rasterData = regexp.MustCompile(`(?i)^data:image/(png|jpe?g|gif|webp);base64,[a-z0-9+/=\s]*$`)
	squash     = strings.NewReplacer(" ", "", "\t", "", "\n", "", "\r", "", "\x00", "")
)

// SanitizeSVG is the built-in SVG cleaner, PHP's SvgSanitizer counterpart: it
// re-serializes the document keeping only allowlisted SVG elements, and drops
// event handlers, scripts in attribute values, CSS that loads or runs
// something, and links other than #fragments (an <image> may also embed a
// raster data: URI). Comments and processing instructions go; a DOCTYPE or
// entity declaration refuses the file. Panel.Uploads.SanitizeSVG replaces it.
func SanitizeSVG(svg []byte) ([]byte, error) {
	d := xml.NewDecoder(bytes.NewReader(svg))
	d.Strict = true
	var out bytes.Buffer
	stack := []string{}
	skipping := 0
	root := false
	for {
		token, err := d.RawToken()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			return nil, ErrInvalidSVG
		}
		switch t := token.(type) {
		case xml.StartElement:
			name := qualified(t.Name)
			stack = append(stack, name)
			if len(stack) == 1 {
				if strings.ToLower(t.Name.Local) != "svg" {
					return nil, ErrInvalidSVG
				}
				root = true
			}
			if skipping > 0 || !svgElements[strings.ToLower(t.Name.Local)] || (t.Name.Space != "" && t.Name.Space != "svg") {
				skipping++

				continue
			}
			writeStart(&out, name, t.Attr, strings.ToLower(t.Name.Local))
		case xml.EndElement:
			if len(stack) == 0 || stack[len(stack)-1] != qualified(t.Name) {
				return nil, ErrInvalidSVG
			}
			stack = stack[:len(stack)-1]
			if skipping > 0 {
				skipping--

				continue
			}
			out.WriteString("</" + qualified(t.Name) + ">")
		case xml.CharData:
			if skipping > 0 || len(stack) == 0 {
				continue
			}
			inStyle := strings.EqualFold(localOf(stack[len(stack)-1]), "style")
			if inStyle && (cssDanger.MatchString(string(t)) || cssRemote.MatchString(string(t))) {
				continue
			}
			_ = xml.EscapeText(&out, t)
		case xml.Directive:
			return nil, ErrInvalidSVG
		}
	}
	if !root || len(stack) != 0 {
		return nil, ErrInvalidSVG
	}

	return out.Bytes(), nil
}

func qualified(n xml.Name) string {
	if n.Space == "" {
		return n.Local
	}

	return n.Space + ":" + n.Local
}

func localOf(name string) string {
	if i := strings.LastIndex(name, ":"); i >= 0 {
		return name[i+1:]
	}

	return name
}

func writeStart(out *bytes.Buffer, name string, attrs []xml.Attr, element string) {
	out.WriteString("<" + name)
	for _, a := range attrs {
		if !safeAttr(a, element) {
			continue
		}
		out.WriteString(" " + qualified(a.Name) + `="`)
		_ = xml.EscapeText(out, []byte(a.Value))
		out.WriteString(`"`)
	}
	out.WriteString(">")
}

// safeAttr keeps namespace declarations, plain and xlink/xml attributes whose
// values carry nothing active.
func safeAttr(a xml.Attr, element string) bool {
	local := strings.ToLower(a.Name.Local)
	space := strings.ToLower(a.Name.Space)
	switch {
	case space == "xmlns" || (space == "" && local == "xmlns"):
		return true
	case space != "" && space != "xlink" && space != "xml":
		return false
	case strings.HasPrefix(local, "on"):
		return false
	}
	value := strings.ToLower(squash.Replace(a.Value))
	if local == "href" || local == "src" {
		return strings.HasPrefix(value, "#") || (element == "image" && rasterData.MatchString(strings.TrimSpace(a.Value)))
	}
	if cssDanger.MatchString(value) || cssRemote.MatchString(a.Value) {
		return false
	}

	return !strings.Contains(value, "javascript:") && !strings.Contains(value, "vbscript:") && !strings.Contains(value, "data:")
}
