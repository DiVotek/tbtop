import { describe, expect, it, spyOn } from "bun:test";
import "./lexicalCore";
import { DRAG_DROP_PASTE } from "@lexical/rich-text";
import { act, render, waitFor } from "@testing-library/react";
import type { LexicalEditor, SerializedEditorState } from "lexical";
import { toast } from "sonner";
import { type AdminClient, ClientProvider } from "../../data/client";
import { previewSrc } from "./imageNode";
import { RichtextForm, type RichtextValue } from "./richtextField";

const EMPTY_PARAGRAPH = {
	children: [],
	direction: null,
	format: "",
	indent: 0,
	type: "paragraph",
	version: 1,
	textFormat: 0,
	textStyle: "",
};

const STORED_IMAGE = {
	type: "image",
	version: 1,
	mediaId: 12,
	src: "/media/cat.webp",
	alt: "A cat",
};

function documentOf(children: unknown[]): SerializedEditorState {
	const doc = {
		root: { children, direction: null, format: "", indent: 0, type: "root", version: 1 },
	};
	// The fixture is hand-built JSON; Lexical types only the root's generic node shape.
	return doc as unknown as SerializedEditorState;
}

async function mountedEditor(container: HTMLElement): Promise<LexicalEditor> {
	let editor: LexicalEditor | undefined;
	await waitFor(() => {
		const root = container.querySelector<HTMLElement>("[contenteditable]");
		const attached = root as (HTMLElement & { __lexicalEditor?: LexicalEditor }) | null;
		editor = attached?.__lexicalEditor;
		expect(editor).toBeDefined();
	});
	if (!editor) {
		throw new Error("editor did not mount");
	}
	return editor;
}

function fakeClient(
	uploads: Array<{ path: string; body: FormData }>,
	id: unknown = 7,
): AdminClient {
	const client = {
		upload: async (path: string, body: FormData) => {
			uploads.push({ path, body });
			return {
				id,
				name: "dog.png",
				folderId: null,
				mime: "image/png",
				size: 10,
				width: 800,
				height: 600,
				url: "/media/dog.png",
				sizes: {},
				alt: "A dog",
				description: null,
				tags: [],
				createdAt: "2026-12-08T10:00:00Z",
			};
		},
	};
	// Only upload is reached by a drop.
	return client as unknown as AdminClient;
}

describe("richtext images", () => {
	it("keeps a stored image and shows it on a field without images", async () => {
		const { container } = render(
			<RichtextForm
				name="body"
				value={documentOf([STORED_IMAGE, EMPTY_PARAGRAPH])}
				onChange={() => {}}
			/>,
		);
		const editor = await mountedEditor(container);

		expect(editor.getEditorState().toJSON().root.children[0]).toEqual(STORED_IMAGE);
		await waitFor(() => {
			const img = container.querySelector("img");
			expect(img?.getAttribute("src")).toBe("/media/cat.webp");
			expect(img?.getAttribute("alt")).toBe("A cat");
		});
		expect(container.querySelector('[aria-label="Image"]')).toBeNull();
	});

	it("uploads a dropped picture to the media library and inserts it", async () => {
		const uploads: Array<{ path: string; body: FormData }> = [];
		const emitted: Array<RichtextValue | null> = [];
		const { container } = render(
			<ClientProvider client={fakeClient(uploads)} apiBase="/admin/api">
				<RichtextForm
					name="body"
					value={documentOf([EMPTY_PARAGRAPH])}
					options={{ images: true }}
					onChange={(next) => emitted.push(next)}
				/>
			</ClientProvider>,
		);
		const editor = await mountedEditor(container);
		expect(container.querySelector('[aria-label="Image"]')).not.toBeNull();

		const file = new File(["png"], "dog.png", { type: "image/png" });
		const text = new File(["x"], "notes.txt", { type: "text/plain" });
		act(() => {
			editor.update(() => {
				editor.dispatchCommand(DRAG_DROP_PASTE, [file, text]);
			});
		});

		await waitFor(() => expect(JSON.stringify(emitted.at(-1))).toContain('"type":"image"'));
		expect(uploads).toHaveLength(1);
		// Under the admin API base, as the library's own uploads.
		expect(uploads[0]?.path).toBe("/admin/api/media/upload");
		expect(uploads[0]?.body.get("file")).toBeInstanceOf(File);
		const children = editor.getEditorState().toJSON().root.children;
		// No caret (the editor was never focused), so the picture is appended.
		const picture: unknown = children.find((node) => node.type === "image");
		expect(picture).toEqual({
			type: "image",
			version: 1,
			mediaId: 7,
			src: "/media/dog.png",
			alt: "A dog",
		});
	});
});

describe("an upload with no usable media id", () => {
	it.each([["abc"], ["0x7"], [true]])("inserts nothing and says so for id %p", async (id) => {
		const failed = spyOn(toast, "error").mockImplementation(() => "id");
		const uploads: Array<{ path: string; body: FormData }> = [];
		const { container } = render(
			<ClientProvider client={fakeClient(uploads, id)} apiBase="/admin/api">
				<RichtextForm
					name="body"
					value={documentOf([EMPTY_PARAGRAPH])}
					options={{ images: true }}
					onChange={() => {}}
				/>
			</ClientProvider>,
		);
		const editor = await mountedEditor(container);
		const file = new File(["png"], "dog.png", { type: "image/png" });
		act(() => {
			editor.update(() => {
				editor.dispatchCommand(DRAG_DROP_PASTE, [file]);
			});
		});

		await waitFor(() => expect(uploads).toHaveLength(1));
		await waitFor(() =>
			expect(container.querySelector('[data-testid="richtext-image-uploading"]')).toBeNull(),
		);
		const types = editor
			.getEditorState()
			.toJSON()
			.root.children.map((node) => node.type);
		expect(types).not.toContain("image");
		expect(failed).toHaveBeenCalledTimes(1);
		failed.mockRestore();
	});
});

describe("picture preview URL", () => {
	it("keeps a site path or an http(s) URL and nothing else", () => {
		expect(previewSrc("/storage/cat.webp")).toBe("/storage/cat.webp");
		expect(previewSrc("https://cdn.example.com/cat.webp")).toBe(
			"https://cdn.example.com/cat.webp",
		);
		for (const bad of [
			"//evil.example/x.png",
			"/\t/evil.example/x.png",
			"/\\evil.example/x.png",
			"javascript:alert(1)",
			"data:image/png;base64,AA",
			12,
		]) {
			expect(previewSrc(bad)).toBe("");
		}
	});
});
