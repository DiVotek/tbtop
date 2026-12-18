/**
 * mediaPickerField tests.
 *
 * Contract mocked:
 *   GET /media/:id  → MediaItem
 *   GET /media?...  → MediaListResponse
 *   GET /media/folders → MediaFolder[]
 */
import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { act, render, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { type ReactNode, useState } from "react";
import { ClientProvider, createAdminClient } from "../data/client";
import { clearBlockRegistry } from "../render/blockRegistry";
import { ensureBuiltinsRegistered } from "../render/registerBuiltins";
import type { FetchHandler } from "../testFixtures";
import { makeTestFetch } from "../testFixtures";
import { MediaPickerForm, type MediaPickerValue } from "./mediaPickerField";
import type { MediaItem } from "./types";

// ─── Fixtures ─────────────────────────────────────────────────────────────────

const ITEM_IMG: MediaItem = {
	id: "img1",
	name: "photo.jpg",
	folderId: null,
	mime: "image/jpeg",
	size: 204800,
	width: null,
	height: null,
	url: "/storage/photo.jpg",
	sizes: {
		profile: { url: "/storage/photo-thumb.jpg", width: 128, height: 85, mime: "image/jpeg" },
	},
	alt: "A photo",
	description: null,
	tags: [],
	createdAt: "2024-01-15T10:00:00Z",
};

const ITEM_PDF: MediaItem = {
	id: "pdf1",
	name: "document.pdf",
	folderId: null,
	mime: "application/pdf",
	size: 102400,
	width: null,
	height: null,
	url: "/storage/document.pdf",
	sizes: {},
	alt: null,
	description: null,
	tags: [],
	createdAt: "2024-01-16T10:00:00Z",
};

function mediaListResponse(items: MediaItem[]) {
	return new Response(
		JSON.stringify({ data: items, total: items.length, page: 1, perPage: 24 }),
		{ status: 200, headers: { "Content-Type": "application/json" } },
	);
}

const resolvedItemsHandler: FetchHandler = (req) => {
	if (req.url.includes("/media/img1")) {
		return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
	}
	if (req.url.includes("/media/pdf1")) {
		return new Response(JSON.stringify(ITEM_PDF), { status: 200 });
	}
	return new Response("[]");
};

/** Holds the response for `/media/:id` until the test calls `respond()`. */
function deferredItemHandler(id: string, item: MediaItem) {
	let release: () => void = () => {};
	const pending = new Promise<void>((resolve) => {
		release = resolve;
	});
	let requested = false;
	const handler: FetchHandler = async (req) => {
		if (!req.url.includes(`/media/${id}`)) {
			return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
		}
		requested = true;
		await pending;
		return new Response(JSON.stringify(item), { status: 200 });
	};
	return { handler, respond: release, wasRequested: () => requested };
}

async function flushResponses() {
	await act(async () => {
		await new Promise((resolve) => setTimeout(resolve, 0));
	});
}

function wrap(handler: FetchHandler) {
	const client = createAdminClient({ baseUrl: "http://test", fetch: makeTestFetch(handler) });
	return function Wrapper({ children }: { children: ReactNode }) {
		return <ClientProvider client={client}>{children}</ClientProvider>;
	};
}

beforeEach(() => {
	clearBlockRegistry();
	ensureBuiltinsRegistered();
});

afterEach(() => {
	clearBlockRegistry();
});

// ─── Form: inline (default) — Choose button + filename display ────────────────

describe("MediaPickerForm: inline filename display", () => {
	test("display field shows the resolved file name (variant omitted = inline)", async () => {
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/img1")) {
				return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { getByTestId, queryByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value="img1"
					onChange={() => {}}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		await waitFor(() =>
			expect(getByTestId("media-picker-name-cover").textContent).toBe(ITEM_IMG.name),
		);
		// Inline is the default: no clickable preview block.
		expect(queryByTestId("media-picker-preview-cover")).toBeNull();
	});

	test("display field is empty when value is null", () => {
		const Wrap = wrap(() => new Response("[]"));
		const { getByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value={null}
					onChange={() => {}}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		getByTestId("media-picker-empty-cover");
	});
});

// ─── Form: variant="preview" — clickable preview block ────────────────────────

describe("MediaPickerForm: variant preview", () => {
	test("empty placeholder block is clickable and opens the picker", async () => {
		const user = userEvent.setup({ delay: null });
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/folders")) {
				return new Response("[]");
			}
			return mediaListResponse([]);
		};
		const Wrap = wrap(handler);
		const { getByTestId, findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value={null}
					onChange={() => {}}
					options={{ multiple: false, variant: "preview" }}
				/>
			</Wrap>,
		);
		await act(async () => {
			await user.click(getByTestId("media-picker-preview-cover"));
		});
		await findByTestId("media-picker-modal");
	});

	test("renders the selected image inside the still-clickable block", async () => {
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/img1")) {
				return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId, getByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value="img1"
					onChange={() => {}}
					options={{ multiple: false, variant: "preview" }}
				/>
			</Wrap>,
		);
		const img = await findByTestId("media-preview-img-img1");
		expect(img.getAttribute("src")).toBe(ITEM_IMG.sizes.profile?.url ?? ITEM_IMG.url);
		// The block stays clickable for re-selection.
		expect(getByTestId("media-picker-preview-cover").tagName).toBe("BUTTON");
	});

	test("preview hydrates when the API returns a numeric id for a string form value", async () => {
		// The PHP MediaResource serialises ids as integers; form values arrive
		// as strings. Hydration must not depend on the id's runtime type — and
		// must not refetch in a loop when the types differ.
		let fetches = 0;
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/1")) {
				fetches += 1;
				return new Response(JSON.stringify({ ...ITEM_IMG, id: 1 }), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value="1"
					onChange={() => {}}
					options={{ multiple: false, variant: "preview" }}
				/>
			</Wrap>,
		);
		const img = await findByTestId("media-preview-img-1");
		expect(img.getAttribute("src")).toBe(ITEM_IMG.sizes.profile?.url ?? ITEM_IMG.url);
		expect(fetches).toBe(1);
	});

	test("preview hydrates when the form value itself is a number", async () => {
		// Settings-backed forms can deliver the stored media id as a JSON
		// number; id handling must not depend on the value's runtime type.
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/1")) {
				return new Response(JSON.stringify({ ...ITEM_IMG, id: 1 }), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="logo"
					value={1 as unknown as string}
					onChange={() => {}}
					options={{ multiple: false, variant: "preview" }}
				/>
			</Wrap>,
		);
		const img = await findByTestId("media-preview-img-1");
		expect(img.getAttribute("src")).toBe(ITEM_IMG.sizes.profile?.url ?? ITEM_IMG.url);
	});

	test("corner clear button fires onChange(null)", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/img1")) {
				return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value="img1"
					onChange={(v) => changes.push(v)}
					options={{ multiple: false, variant: "preview" }}
				/>
			</Wrap>,
		);
		await findByTestId("media-preview-img-img1");
		const clearBtn = await findByTestId("media-picker-clear-cover");
		await act(async () => {
			await user.click(clearBtn);
		});
		await waitFor(() => expect(changes).toHaveLength(1));
		expect(changes[0]).toBeNull();
	});

	test("renders a typed file card for non-image items", async () => {
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/pdf1")) {
				return new Response(JSON.stringify(ITEM_PDF), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId, queryByTestId, getByText } = render(
			<Wrap>
				<MediaPickerForm
					name="doc"
					value="pdf1"
					onChange={() => {}}
					options={{ multiple: false, variant: "preview" }}
				/>
			</Wrap>,
		);
		await findByTestId("media-preview-icon-pdf1");
		expect(queryByTestId("media-preview-img-pdf1")).toBeNull();
		getByText(ITEM_PDF.name);
	});

	test("multiple mode keeps preview chips regardless of variant", async () => {
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/img1")) {
				return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId, queryByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1"]}
					onChange={() => {}}
					options={{ multiple: true, variant: "preview" }}
				/>
			</Wrap>,
		);
		await findByTestId("media-preview-img1");
		expect(queryByTestId("media-picker-preview-gallery")).toBeNull();
	});
});

// ─── Form: closed picker performs zero network requests ───────────────────────

describe("MediaPickerForm: closed picker fetch gating", () => {
	test("rendering with the picker closed fires no /media requests", () => {
		const requestedUrls: string[] = [];
		const handler: FetchHandler = (req) => {
			requestedUrls.push(req.url);
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value={null}
					onChange={() => {}}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		const mediaRequests = requestedUrls.filter((url) => url.includes("/media"));
		expect(mediaRequests).toEqual([]);
	});

	test("opening the picker fetches folders and items via the apiBase-prefixed client", async () => {
		const user = userEvent.setup({ delay: null });
		const requestedUrls: string[] = [];
		const handler: FetchHandler = (req) => {
			requestedUrls.push(req.url);
			if (req.url.includes("/media/folders")) {
				return new Response("[]");
			}
			return mediaListResponse([]);
		};
		const client = createAdminClient({ baseUrl: "http://test", fetch: makeTestFetch(handler) });
		function Wrap({ children }: { children: ReactNode }) {
			return (
				<ClientProvider client={client} apiBase="/admin/api">
					{children}
				</ClientProvider>
			);
		}
		const { getByTestId, findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value={null}
					onChange={() => {}}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		await act(async () => {
			await user.click(getByTestId("media-picker-choose-cover"));
		});
		await findByTestId("media-picker-modal");

		await waitFor(() => expect(requestedUrls.some((url) => url.includes("/media"))).toBe(true));
		const mediaRequests = requestedUrls.filter((url) => url.includes("/media"));
		for (const url of mediaRequests) {
			expect(url).toContain("/admin/api/media");
		}
	});
});

// ─── Form: choose button opens picker ─────────────────────────────────────────

describe("MediaPickerForm: picker modal opens", () => {
	test("clicking Choose opens the picker modal", async () => {
		const user = userEvent.setup({ delay: null });
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/folders")) {
				return new Response("[]");
			}
			return mediaListResponse([]);
		};
		const Wrap = wrap(handler);
		const { getByTestId, findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value={null}
					onChange={() => {}}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		await act(async () => {
			await user.click(getByTestId("media-picker-choose-cover"));
		});
		await findByTestId("media-picker-modal");
	});
});

// ─── Form: single select closes picker and fires onChange ─────────────────────

describe("MediaPickerForm: single select", () => {
	test("clicking a card in single mode fires onChange and closes modal", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/folders")) {
				return new Response("[]");
			}
			return mediaListResponse([ITEM_IMG]);
		};
		const Wrap = wrap(handler);
		const { getByTestId, findByTestId, queryByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value={null}
					onChange={(v) => changes.push(v)}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		// Open picker
		await act(async () => {
			await user.click(getByTestId("media-picker-choose-cover"));
		});
		await findByTestId("media-picker-modal");

		// Wait for grid to load and click the card
		const card = await findByTestId("media-card-img1");
		await act(async () => {
			await user.click(card);
		});

		await waitFor(() => expect(changes).toHaveLength(1));
		expect(changes[0]).toBe("img1");

		// Modal should close
		await waitFor(() => expect(queryByTestId("media-picker-modal")).toBeNull());

		// The inline display field shows the selected file name
		expect(getByTestId("media-picker-name-cover").textContent).toBe(ITEM_IMG.name);
	});
});

// ─── Form: multiple select with confirm ───────────────────────────────────────

describe("MediaPickerForm: multiple select", () => {
	test("reorderable renders a drag handle for every selected item", async () => {
		const Wrap = wrap(resolvedItemsHandler);
		const { findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1", "pdf1"]}
					onChange={() => {}}
					options={{ multiple: true, reorderable: true }}
				/>
			</Wrap>,
		);

		expect(await findByTestId("media-preview-drag-handle-img1")).toBeTruthy();
		expect(await findByTestId("media-preview-drag-handle-pdf1")).toBeTruthy();
	});

	test("multiple without reorderable does not render drag handles", async () => {
		const Wrap = wrap(resolvedItemsHandler);
		const { findByTestId, queryByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1", "pdf1"]}
					options={{ multiple: true }}
					onChange={() => {}}
				/>
			</Wrap>,
		);

		await findByTestId("media-preview-img1");
		expect(queryByTestId("media-preview-drag-handle-img1")).toBeNull();
	});

	test("external value reordering updates the preview order", async () => {
		const Wrap = wrap(resolvedItemsHandler);
		const { container, findByTestId, rerender } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1", "pdf1"]}
					onChange={() => {}}
					options={{ multiple: true, reorderable: true }}
				/>
			</Wrap>,
		);

		await findByTestId("media-preview-pdf1");
		rerender(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["pdf1", "img1"]}
					onChange={() => {}}
					options={{ multiple: true, reorderable: true }}
				/>
			</Wrap>,
		);

		await waitFor(() => {
			const chips = container.querySelectorAll("[data-testid^='media-preview-']:not(button)");
			expect(chips[0]?.getAttribute("data-testid")).toBe("media-preview-pdf1");
		});
	});

	test("preserves existing values when confirming an additional selection", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/img1")) {
				return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
			}
			if (req.url.includes("/media/folders")) {
				return new Response("[]");
			}
			return mediaListResponse([ITEM_IMG, ITEM_PDF]);
		};
		const Wrap = wrap(handler);
		const { getByTestId, findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1"]}
					onChange={(v) => changes.push(v)}
					options={{ multiple: true }}
				/>
			</Wrap>,
		);

		await findByTestId("media-preview-img1");
		await act(async () => {
			await user.click(getByTestId("media-picker-choose-gallery"));
		});
		expect((await findByTestId("media-card-img1")).getAttribute("aria-pressed")).toBe("true");

		await act(async () => {
			await user.click(await findByTestId("media-card-pdf1"));
			await user.click(getByTestId("media-picker-confirm"));
		});

		await waitFor(() => expect(changes).toHaveLength(1));
		expect(changes[0]).toEqual(["img1", "pdf1"]);
	});

	test("selecting two items and clicking Confirm fires onChange with array", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/folders")) {
				return new Response("[]");
			}
			return mediaListResponse([ITEM_IMG, ITEM_PDF]);
		};
		const Wrap = wrap(handler);
		const { getByTestId, findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={null}
					onChange={(v) => changes.push(v)}
					options={{ multiple: true }}
				/>
			</Wrap>,
		);
		// Open picker
		await act(async () => {
			await user.click(getByTestId("media-picker-choose-gallery"));
		});
		await findByTestId("media-picker-modal");

		// Select both cards
		const cardImg = await findByTestId("media-card-img1");
		const cardPdf = await findByTestId("media-card-pdf1");
		await act(async () => {
			await user.click(cardImg);
			await user.click(cardPdf);
		});

		// Confirm
		await act(async () => {
			await user.click(getByTestId("media-picker-confirm"));
		});

		await waitFor(() => expect(changes).toHaveLength(1));
		const result = changes[0] as string[];
		expect(result).toContain("img1");
		expect(result).toContain("pdf1");
	});
});

// ─── Form: clear button removes single value ──────────────────────────────────

describe("MediaPickerForm: clear single value", () => {
	test("clear button fires onChange(null)", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const handler: FetchHandler = (req) => {
			if (req.url.includes("/media/img1")) {
				return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
			}
			return new Response("[]");
		};
		const Wrap = wrap(handler);
		const { findByTestId, getByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="cover"
					value="img1"
					onChange={(v) => changes.push(v)}
					options={{ multiple: false }}
				/>
			</Wrap>,
		);
		// Wait for the display field to resolve the file name
		await waitFor(() =>
			expect(getByTestId("media-picker-name-cover").textContent).toBe(ITEM_IMG.name),
		);
		const clearBtn = await findByTestId("media-picker-clear-cover");
		await act(async () => {
			await user.click(clearBtn);
		});
		await waitFor(() => expect(changes).toHaveLength(1));
		expect(changes[0]).toBeNull();
	});
});

// ─── Form: a value change supersedes an in-flight id resolution ───────────────

describe("MediaPickerForm: stale id resolution", () => {
	test("clearing while the id is still resolving keeps the field empty", async () => {
		const user = userEvent.setup({ delay: null });
		const media = deferredItemHandler("img1", ITEM_IMG);
		const Wrap = wrap(media.handler);
		function Harness() {
			const [value, setValue] = useState<MediaPickerValue | null>("img1");
			return (
				<MediaPickerForm
					name="cover"
					value={value}
					onChange={setValue}
					options={{ multiple: false }}
				/>
			);
		}
		const { getByTestId, queryByTestId } = render(
			<Wrap>
				<Harness />
			</Wrap>,
		);
		await waitFor(() => expect(media.wasRequested()).toBe(true));
		await act(async () => {
			await user.click(getByTestId("media-picker-clear-cover"));
		});

		media.respond();
		await flushResponses();

		getByTestId("media-picker-empty-cover");
		expect(queryByTestId("media-picker-clear-cover")).toBeNull();
	});

	test("dropping a still-resolving id keeps it out of the chips", async () => {
		const media = deferredItemHandler("pdf1", ITEM_PDF);
		const Wrap = wrap(media.handler);
		const gallery = (value: string[]) => (
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={value}
					onChange={() => {}}
					options={{ multiple: true }}
				/>
			</Wrap>
		);
		const { findByTestId, queryByTestId, rerender } = render(gallery(["img1"]));
		await findByTestId("media-preview-img1");

		rerender(gallery(["img1", "pdf1"]));
		await waitFor(() => expect(media.wasRequested()).toBe(true));
		rerender(gallery(["img1"]));

		media.respond();
		await flushResponses();

		expect(queryByTestId("media-preview-pdf1")).toBeNull();
		expect(queryByTestId("media-preview-img1")).not.toBeNull();
	});
});

// ─── Form: multiple list — replace a row, collapse ────────────────────────────

describe("MediaPickerForm: multiple list", () => {
	const libraryHandler: FetchHandler = (req) => {
		if (req.url.includes("/media/folders")) {
			return new Response("[]");
		}
		if (req.url.includes("/media/img1")) {
			return new Response(JSON.stringify(ITEM_IMG), { status: 200 });
		}
		if (req.url.includes("/media/pdf1")) {
			return new Response(JSON.stringify(ITEM_PDF), { status: 200 });
		}
		return mediaListResponse([ITEM_PDF]);
	};

	test("a row's Replace swaps that id in place", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const Wrap = wrap(libraryHandler);
		const { findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1"]}
					onChange={(v) => changes.push(v)}
					options={{ multiple: true }}
				/>
			</Wrap>,
		);
		const replace = await findByTestId("media-preview-replace-img1");
		await act(async () => {
			await user.click(replace);
		});
		const card = await findByTestId("media-card-pdf1");
		await act(async () => {
			await user.click(card);
		});
		await waitFor(() => expect(changes).toEqual([["pdf1"]]));
	});

	test("replacing a row with a file already in the list drops that row", async () => {
		const user = userEvent.setup({ delay: null });
		const changes: Array<unknown> = [];
		const Wrap = wrap(libraryHandler);
		const { findByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1", "pdf1"]}
					onChange={(v) => changes.push(v)}
					options={{ multiple: true }}
				/>
			</Wrap>,
		);
		const replace = await findByTestId("media-preview-replace-img1");
		await act(async () => {
			await user.click(replace);
		});
		const card = await findByTestId("media-card-pdf1");
		await act(async () => {
			await user.click(card);
		});
		await waitFor(() => expect(changes).toEqual([["pdf1"]]));
	});

	test("collapsed shows the count header and hides the rows until toggled", async () => {
		const user = userEvent.setup({ delay: null });
		const Wrap = wrap(libraryHandler);
		const { findByTestId, getByTestId, queryByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1", "pdf1"]}
					onChange={() => {}}
					options={{ multiple: true, collapsed: true }}
				/>
			</Wrap>,
		);
		const toggle = await findByTestId("media-picker-toggle-gallery");
		await waitFor(() => expect(toggle.textContent).toContain("Files: 2"));
		expect(queryByTestId("media-preview-img1")).toBeNull();
		getByTestId("media-picker-choose-gallery");
		await act(async () => {
			await user.click(toggle);
		});
		getByTestId("media-preview-img1");
		getByTestId("media-preview-pdf1");
		expect(toggle.getAttribute("aria-expanded")).toBe("true");
	});

	test("without collapsible there is no header", async () => {
		const Wrap = wrap(libraryHandler);
		const { findByTestId, queryByTestId } = render(
			<Wrap>
				<MediaPickerForm
					name="gallery"
					value={["img1"]}
					onChange={() => {}}
					options={{ multiple: true }}
				/>
			</Wrap>,
		);
		await findByTestId("media-preview-img1");
		expect(queryByTestId("media-picker-toggle-gallery")).toBeNull();
	});
});
