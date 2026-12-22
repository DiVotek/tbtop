import { describe, expect, test } from "bun:test";
import { InvalidSvgError, sanitizeSvg, svgNamed } from "../src/server/media/svg";

describe("built-in SVG sanitizer", () => {
	test("strips active content and keeps the drawing", () => {
		const dirty = `<?xml version="1.0"?>
<!-- comment -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10" onload="alert(1)">
  <script>alert(2)</script>
  <defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs>
  <rect width="10" height="10" fill="url(#g)" onclick="alert(3)" style="fill:red"/>
  <a xlink:href="javascript:alert(4)"><text>link</text></a>
  <a href="#g"><text>local</text></a>
  <a href="&#106;avascript:alert(6)"><text>encoded</text></a>
  <use href="https://evil.example/x.svg#a"/>
  <image href="data:image/png;base64,iVBORw0KGgo=" width="1" height="1"/>
  <image href="data:text/html;base64,PHNjcmlwdD4=" width="1" height="1"/>
  <foreignObject><iframe src="https://evil.example"/></foreignObject>
  <set attributeName="href" to="javascript:alert(5)"/>
  <style>@import url(https://evil.example/x.css); rect{fill:blue}</style>
  <style>circle{fill:green}</style>
  <circle r="1" style="background:url(https://evil.example/t)"/>
</svg>`;
		const out = sanitizeSvg(dirty);
		for (const gone of [
			"alert",
			"script",
			"onload",
			"onclick",
			"evil.example",
			"foreignObject",
			"iframe",
			"<set",
			"@import",
			"data:text",
			"comment",
		]) {
			expect(out).not.toContain(gone);
		}
		for (const kept of [
			'viewBox="0 0 10 10"',
			'<linearGradient id="g">',
			'fill="url(#g)"',
			'style="fill:red"',
			'href="#g"',
			"data:image/png;base64",
			"circle{fill:green}",
			"xmlns:xlink=",
		]) {
			expect(out).toContain(kept);
		}
	});

	test.each([
		["not xml", "<svg><rect></svg>"],
		["no svg", "<html><script>alert(1)</script></html>"],
		[
			"entities",
			'<!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg">&x;</svg>',
		],
		["two roots", '<svg xmlns="http://www.w3.org/2000/svg"/><script>alert(1)</script>'],
		["truncated", '<svg xmlns="http://www.w3.org/2000/svg"><g>'],
		["empty", ""],
	])("refuses what it cannot trust: %s", (_, input) => {
		expect(() => sanitizeSvg(input)).toThrow(InvalidSvgError);
	});

	test.each([
		["hex escape url", "rect{background:u\\72l(https://evil.example/x)}"],
		["escaped import", '@\\69mport "https://evil.example/x.css";'],
		["comment in url", "rect{background:ur/**/l(https://evil.example/x)}"],
		["escaped js", "rect{background:url(\\6a avascript:alert(1))}"],
		["split by comment", "@im<!-- -->port url(https://evil.example/x.css);"],
		["split by cdata", '@im<![CDATA[port]]> "https://evil.example/x.css";'],
	])("sees through CSS tricks: %s", (_, style) => {
		const rect = style.includes("<") ? "" : `<rect style="${style.replaceAll('"', "'")}"/>`;
		const out = sanitizeSvg(
			`<svg xmlns="http://www.w3.org/2000/svg"><style>${style}</style>${rect}</svg>`,
		);
		expect(out).not.toContain("evil");
		expect(out).not.toContain("alert");
	});

	test("a safe style split by a comment survives whole", () => {
		const out = sanitizeSvg(
			'<svg xmlns="http://www.w3.org/2000/svg"><style>a<!-- x -->b{fill:red}</style></svg>',
		);
		expect(out).toContain("ab{fill:red}");
	});

	test("svgNamed reads extensions", () => {
		expect([svgNamed("logo.SVG"), svgNamed("a.svgz"), svgNamed("a.png")]).toEqual([
			true,
			true,
			false,
		]);
	});
});
