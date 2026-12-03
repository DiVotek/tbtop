package admin

import (
	"errors"
	"strings"
	"testing"
)

func TestSanitizeSVGStripsActiveContent(t *testing.T) {
	dirty := `<?xml version="1.0"?>
<!-- comment -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10" onload="alert(1)">
  <script>alert(2)</script>
  <defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs>
  <rect width="10" height="10" fill="url(#g)" onclick="alert(3)" style="fill:red"/>
  <a xlink:href="javascript:alert(4)"><text>link</text></a>
  <a href="#g"><text>local</text></a>
  <use href="https://evil.example/x.svg#a"/>
  <image href="data:image/png;base64,iVBORw0KGgo=" width="1" height="1"/>
  <image href="data:text/html;base64,PHNjcmlwdD4=" width="1" height="1"/>
  <foreignObject><iframe src="https://evil.example"/></foreignObject>
  <set attributeName="href" to="javascript:alert(5)"/>
  <style>@import url(https://evil.example/x.css); rect{fill:blue}</style>
  <style>circle{fill:green}</style>
  <circle r="1" style="background:url(https://evil.example/t)"/>
</svg>`
	clean, err := SanitizeSVG([]byte(dirty))
	if err != nil {
		t.Fatal(err)
	}
	out := string(clean)
	for _, gone := range []string{"alert", "script", "onload", "onclick", "evil.example", "foreignObject", "iframe", "<set", "@import", "data:text", "comment"} {
		if strings.Contains(out, gone) {
			t.Errorf("%q survived: %s", gone, out)
		}
	}
	for _, kept := range []string{`viewBox="0 0 10 10"`, `<linearGradient id="g">`, `fill="url(#g)"`, `style="fill:red"`, `href="#g"`, `data:image/png;base64`, `circle{fill:green}`, `xmlns:xlink=`} {
		if !strings.Contains(out, kept) {
			t.Errorf("%q was lost: %s", kept, out)
		}
	}
}

func TestSanitizeSVGRefusesWhatItCannotTrust(t *testing.T) {
	for name, input := range map[string]string{
		"not xml":   `<svg><rect></svg>`,
		"no svg":    `<html><script>alert(1)</script></html>`,
		"entities":  `<!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg">&x;</svg>`,
		"two roots": `<svg xmlns="http://www.w3.org/2000/svg"/><script>alert(1)</script>`,
		"truncated": `<svg xmlns="http://www.w3.org/2000/svg"><g>`,
		"empty":     ``,
	} {
		if _, err := SanitizeSVG([]byte(input)); !errors.Is(err, ErrInvalidSVG) {
			t.Errorf("%s: err = %v, want ErrInvalidSVG", name, err)
		}
	}
}
