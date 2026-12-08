import "./lexicalCore";
import {
	DecoratorNode,
	type DOMExportOutput,
	type LexicalNode,
	type NodeKey,
	type SerializedLexicalNode,
	type Spread,
} from "lexical";
import type { ReactNode } from "react";
import { RichtextImage } from "./richtextImage";

/**
 * Stored in hosts' databases — the shape is frozen. `mediaId` is the media
 * library item the site renders (its current URL and variants); `src` is the
 * URL at insert time, only for the editor's own preview.
 */
export type SerializedImageNode = Spread<
	{ type: "image"; version: 1; mediaId: number; src: string; alt: string },
	SerializedLexicalNode
>;

type ImageContent = Pick<SerializedImageNode, "mediaId" | "src" | "alt">;

/**
 * A stored preview URL kept only as a site path or an http(s) URL: a crafted
 * document must not point the admin's preview at data: or script URLs.
 */
export function previewSrc(src: unknown): string {
	if (typeof src !== "string") {
		return "";
	}
	const trimmed = src.trim();
	// Browsers drop tabs and newlines inside a URL and read \ as /: "/\\host" is "//host".
	if (/[\t\r\n\\]/.test(trimmed)) {
		return "";
	}
	if (trimmed.startsWith("/") && !trimmed.startsWith("//")) {
		return trimmed;
	}
	return /^https?:\/\//i.test(trimmed) ? trimmed : "";
}

/**
 * A block-level picture from the media library. Registered on every richtext
 * editor and view, so a stored image loads even where inserting is off.
 */
export class ImageNode extends DecoratorNode<ReactNode> {
	__mediaId: number;
	__src: string;
	__alt: string;

	static override getType(): string {
		return "image";
	}

	static override clone(node: ImageNode): ImageNode {
		return new ImageNode(
			{ mediaId: node.__mediaId, src: node.__src, alt: node.__alt },
			node.__key,
		);
	}

	static override importJSON(serialized: SerializedImageNode): ImageNode {
		return new ImageNode({
			mediaId: Number(serialized.mediaId),
			src: typeof serialized.src === "string" ? serialized.src : "",
			alt: typeof serialized.alt === "string" ? serialized.alt : "",
		});
	}

	constructor({ mediaId, src, alt }: ImageContent, key?: NodeKey) {
		super(key);
		this.__mediaId = mediaId;
		// Every way in (a stored document, the picker, an upload) is filtered.
		this.__src = previewSrc(src);
		this.__alt = alt;
	}

	override exportJSON(): SerializedImageNode {
		return {
			type: "image",
			version: 1,
			mediaId: this.__mediaId,
			src: this.__src,
			alt: this.__alt,
		};
	}

	override exportDOM(): DOMExportOutput {
		const img = document.createElement("img");
		img.setAttribute("src", this.__src);
		img.setAttribute("alt", this.__alt);
		return { element: img };
	}

	override createDOM(): HTMLElement {
		const el = document.createElement("div");
		el.className = "tabletop-editor-image";
		return el;
	}

	override updateDOM(): false {
		return false;
	}

	override isInline(): false {
		return false;
	}

	getMediaId(): number {
		return this.getLatest().__mediaId;
	}

	getAlt(): string {
		return this.getLatest().__alt;
	}

	setAlt(alt: string): this {
		const writable = this.getWritable();
		writable.__alt = alt;
		return writable;
	}

	override decorate(): ReactNode {
		return <RichtextImage nodeKey={this.getKey()} src={this.__src} alt={this.__alt} />;
	}
}

export function $createImageNode(content: ImageContent): ImageNode {
	return new ImageNode(content);
}

export function $isImageNode(node: LexicalNode | null | undefined): node is ImageNode {
	return node instanceof ImageNode;
}
