import { Parser } from "htmlparser2";

/** The elements kept (enshrined/svg-sanitize's allowlist, which PHP uses); anything else goes with its subtree. */
const ELEMENTS = new Set(
	`a circle clippath defs desc ellipse feblend fecolormatrix fecomponenttransfer fecomposite
	feconvolvematrix fediffuselighting fedisplacementmap fedistantlight fedropshadow feflood fefunca
	fefuncb fefuncg fefuncr fegaussianblur feimage femerge femergenode femorphology feoffset
	fepointlight fespecularlighting fespotlight fetile feturbulence filter font g glyph glyphref hkern
	image line lineargradient marker mask metadata mpath path pattern polygon polyline radialgradient
	rect stop style svg switch symbol text textpath title tref tspan use view vkern`.split(/\s+/),
);

/** CSS that loads or runs something, matched on normalized CSS: no comments, escapes decoded, no spaces. */
const CSS_DANGER =
	/javascript:|vbscript:|expression\(|@import|behavior:|-moz-binding|url\(['"]?[^#'"]/;
const RASTER_DATA = /^data:image\/(png|jpe?g|gif|webp);base64,[a-z0-9+/=\s]*$/i;

const squash = (value: string) =>
	value
		.replaceAll(/[ \t\n\r]/g, "")
		.replaceAll("\u0000", "")
		.toLowerCase();
const escapeText = (value: string) =>
	value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const escapeAttr = (value: string) => escapeText(value).replaceAll('"', "&quot;");
const local = (name: string) => (name.split(":").at(-1) ?? name).toLowerCase();
const prefix = (name: string) => (name.includes(":") ? (name.split(":")[0] ?? "") : "");

export class InvalidSvgError extends Error {
	constructor() {
		super("Not a valid SVG.");
	}
}

/**
 * The built-in SVG cleaner (PHP's SvgSanitizer, Go's SanitizeSVG): keeps
 * allowlisted elements only, drops event handlers, scripts in values, CSS
 * that loads something and links other than #fragments. A DOCTYPE, an
 * unclosed or mismatched tag, or no single svg root throws InvalidSvgError.
 */
export function sanitizeSvg(svg: string): string {
	const state = new Walk();
	const parser = new Parser(state.handlers(), { xmlMode: true, recognizeCDATA: true });
	// A self-closing tag closes as "implied" too; only `<x/>` right after its own opening counts.
	state.selfClosed = () => svg.slice(parser.endIndex - 1, parser.endIndex + 1) === "/>";
	parser.write(svg);
	parser.end();
	if (state.failed || !state.root || state.stack.length > 0) {
		throw new InvalidSvgError();
	}
	return state.out;
}

class Walk {
	out = "";
	stack: string[] = [];
	root = false;
	failed = false;
	selfClosed = () => false;
	private opened: string | null = null;
	private skipping = 0;
	private style: string | null = null;

	handlers() {
		return {
			onopentag: (name: string, attrs: Record<string, string>) => this.open(name, attrs),
			onclosetag: (name: string, implied: boolean) => {
				const own = !implied || (this.opened === name && this.selfClosed());
				this.opened = null;
				this.close(name, own);
			},
			ontext: (text: string) => {
				this.opened = null;
				this.text(text);
			},
			onprocessinginstruction: (name: string) => {
				this.failed ||= name.startsWith("!");
			},
		};
	}

	private open(name: string, attrs: Record<string, string>) {
		if (this.stack.length === 0) {
			this.failed ||= this.root || local(name) !== "svg";
			this.root = true;
		}
		this.stack.push(name);
		this.opened = name;
		const space = prefix(name);
		if (this.skipping > 0 || !ELEMENTS.has(local(name)) || (space !== "" && space !== "svg")) {
			this.skipping++;
			return;
		}
		const kept = Object.entries(attrs).filter(([key, value]) =>
			safeAttr(key, value, local(name)),
		);
		this.out += `<${name}${kept.map(([key, value]) => ` ${key}="${escapeAttr(value)}"`).join("")}>`;
	}

	private close(name: string, own: boolean) {
		if (!own || this.stack.pop() !== name) {
			this.failed = true;
			return;
		}
		if (this.skipping > 0) {
			this.skipping--;
			return;
		}
		if (this.style !== null && !unsafeCss(this.style)) {
			this.out += escapeText(this.style);
		}
		this.style = null;
		this.out += `</${name}>`;
	}

	private text(text: string) {
		const current = this.stack.at(-1);
		if (this.skipping > 0 || current === undefined) {
			return;
		}
		if (local(current) === "style") {
			this.style = (this.style ?? "") + text;
			return;
		}
		this.out += escapeText(text);
	}
}

/** Namespace declarations, plain and xlink/xml attributes whose values carry nothing active. */
function safeAttr(name: string, value: string, element: string): boolean {
	const space = prefix(name).toLowerCase();
	const key = local(name);
	if (space === "xmlns" || (space === "" && key === "xmlns")) {
		return true;
	}
	return (
		["", "xlink", "xml"].includes(space) &&
		!key.startsWith("on") &&
		safeValue(key, value, element)
	);
}

function safeValue(key: string, value: string, element: string): boolean {
	const plain = squash(value);
	if (key === "href" || key === "src") {
		return plain.startsWith("#") || (element === "image" && RASTER_DATA.test(value.trim()));
	}
	return !unsafeCss(value) && !/javascript:|vbscript:|data:/.test(plain);
}

/** CSS read as a browser would before matching: comments removed, backslash escapes decoded. */
function unsafeCss(css: string): boolean {
	return CSS_DANGER.test(squash(cssUnescape(css.replaceAll(/\/\*[\s\S]*?(\*\/|$)/g, ""))));
}

function cssUnescape(css: string): string {
	return css.replaceAll(/\\(?:([0-9a-f]{1,6})[ \t\n]?|([\s\S]))/gi, (_, hex, char) => {
		if (hex === undefined) {
			return char === "\n" ? "" : char;
		}
		const code = Number.parseInt(hex, 16);
		return String.fromCodePoint(code === 0 || code > 0x10ffff ? 0xfffd : code);
	});
}

/** A file named .svg or .svgz: content that does not sniff as SVG under such a name is refused. */
export const svgNamed = (name: string) => /\.svgz?$/i.test(name);
