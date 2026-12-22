import { trans } from "../../i18n";
import { HttpError, invalid, json, readBody } from "../http";
import { folderRoute } from "./folderRoutes";
import type { MediaLibrary } from "./library";
import type { MediaListQuery, MediaRow } from "./store";
import { checked, FOLDER_ID, refusalResponse } from "./validation";

type Handler = () => Promise<Response>;

/** The library's API under {prefix}/api/media (MediaController and friends); null is a 404. */
export function mediaHandler(
	library: MediaLibrary,
	request: Request,
	rest: string[],
): Handler | null {
	const method = request.method === "HEAD" ? "GET" : request.method;
	const [first = "", second] = rest;
	if (rest.length > 2) {
		return null;
	}
	if (first === "folders") {
		return folderRoute({ library, request, method }, second ?? "");
	}
	const call = new MediaCall(library, request);
	const routes = /^\d+$/.test(first) ? byId(call, Number(first)) : fixed(call);
	const key = /^\d+$/.test(first) ? `${method} ${second ?? ""}` : `${method} ${rest.join("/")}`;
	return routes[key] ?? null;
}

function fixed(call: MediaCall): Record<string, Handler> {
	return {
		"GET ": () => call.index(),
		"POST upload": () => call.upload(),
		"POST import-url": () => call.importUrl(),
	};
}

function byId(call: MediaCall, id: number): Record<string, Handler> {
	return {
		"GET ": () => call.show(id),
		"PATCH ": () => call.update(id),
		"DELETE ": () => call.destroy(id),
		"GET download": () => call.download(id),
		"POST replace": () => call.replace(id),
	};
}

const SORTS = ["name", "size", "created_at"];

const toId = (value: unknown) =>
	value === null || value === undefined || value === "" ? null : Number(value);

class MediaCall {
	constructor(
		private readonly library: MediaLibrary,
		private readonly request: Request,
	) {}

	private async find(id: number): Promise<MediaRow> {
		const row = await this.library.store.find(id);
		if (row === null) {
			throw new HttpError(404, "Media not found.");
		}
		return row;
	}

	async index(): Promise<Response> {
		const q = new URL(this.request.url).searchParams;
		const number = (key: string, fallback: number) => {
			const n = Number.parseInt(q.get(key) ?? "", 10);
			return Number.isNaN(n) ? fallback : n;
		};
		const perPage = Math.max(1, Math.min(200, number("perPage", 24)));
		const page = Math.max(1, number("page", 1));
		const folder = q.get("folder") ?? "";
		// A non-numeric folder matches nothing, as (int) "x" in PHP.
		const folderId = folder === "" ? null : Number(/^\d+$/.test(folder) ? folder : 0);
		const sort = q.get("sort") ?? "";
		const query: MediaListQuery = {
			folderId,
			search: q.get("search") ?? "",
			sort: (SORTS.includes(sort) ? sort : "created_at") as MediaListQuery["sort"],
			dir: (q.get("dir") ?? "").toLowerCase() === "asc" ? "asc" : "desc",
			offset: (page - 1) * perPage,
			limit: perPage,
		};
		const { rows, total } = await this.library.store.list(query);
		const folders = await this.library.store.folders(folderId);
		const data = rows.map((row) => this.library.item(row));
		return json({ data, folders: folders.map(folderJson), total, page, perPage });
	}

	async show(id: number): Promise<Response> {
		return json(this.library.item(await this.find(id)));
	}

	async update(id: number): Promise<Response> {
		const row = await this.find(id);
		const data = await checked(this.library, await readBody(this.request), {
			name: ["sometimes", "string", "max:255"],
			alt: ["sometimes", "nullable", "string", "max:500"],
			description: ["sometimes", "nullable", "string", "max:2000"],
			tags: ["sometimes", "nullable", "array", "max:30"],
			"tags.*": ["string", "max:50"],
			folderId: ["sometimes", ...FOLDER_ID],
		});
		const values: Partial<MediaRow> = { ...pick(data, ["name", "alt", "description"]) };
		if ("tags" in data) {
			values.tags = Array.isArray(data.tags) ? data.tags.map(String) : [];
		}
		if ("folderId" in data) {
			values.folderId = toId(data.folderId);
		}
		const updated = await this.library.store.update(row.id, values);
		return json(this.library.item(updated ?? row));
	}

	async destroy(id: number): Promise<Response> {
		await this.library.remove(await this.find(id));
		return new Response(null, { status: 204 });
	}

	async download(id: number): Promise<Response> {
		const row = await this.find(id);
		return downloadResponse(this.library, row);
	}

	async upload(): Promise<Response> {
		const form = await this.multipart();
		const data = await checked(this.library, form.fields, { folderId: FOLDER_ID });
		const row = await this.library
			.add(form.file, { folderId: toId(data.folderId) })
			.catch(refusalResponse);
		return row instanceof Response ? row : json(this.library.item(row), 201);
	}

	async replace(id: number): Promise<Response> {
		const row = await this.find(id);
		const form = await this.multipart();
		const replaced = await this.library.replace(row, form.file).catch(refusalResponse);
		return replaced instanceof Response ? replaced : json(this.library.item(replaced));
	}

	async importUrl(): Promise<Response> {
		const data = await checked(this.library, await readBody(this.request), {
			url: ["required", "string"],
			name: ["nullable", "string", "max:255"],
			folderId: FOLDER_ID,
		});
		const options = {
			folderId: toId(data.folderId),
			name: (data.name as string | null) ?? null,
		};
		const row = await this.library.import(String(data.url), options).catch(refusalResponse);
		return row instanceof Response ? row : json(this.library.item(row), 201);
	}

	/** The multipart `file` (required, at most maxSize) and the form's folderId. */
	private async multipart(): Promise<{ file: File; fields: Record<string, unknown> }> {
		const form = await this.request.formData().catch(() => null);
		const file = form?.get("file");
		if (!(file instanceof File)) {
			throw invalid({ file: ["The file field is required."] });
		}
		if (file.size > this.library.config.maxSize) {
			throw new HttpError(422, trans("media.errors.file_too_large"), {
				errors: { file: [trans("media.errors.file_too_large")] },
			});
		}
		const folder = form?.get("folderId");
		const fields =
			typeof folder === "string" && folder !== "" && folder !== "null"
				? { folderId: folder }
				: {};
		return { file, fields };
	}
}

const folderJson = (f: { id: number; name: string; parentId: number | null }) => ({
	id: f.id,
	name: f.name,
	parentId: f.parentId,
});

function pick(data: Record<string, unknown>, keys: string[]): Record<string, unknown> {
	return Object.fromEntries(keys.filter((key) => key in data).map((key) => [key, data[key]]));
}

/** The original as an attachment; a linked row redirects to its http(s) URL. */
async function downloadResponse(library: MediaLibrary, row: MediaRow): Promise<Response> {
	const url = library.item(row).url;
	if (row.disk === "url") {
		return url === "" ? json({ message: "File not found." }, 404) : Response.redirect(url, 302);
	}
	const disk = library.disk(row.disk);
	const blob = disk === null ? null : await disk.get(row.path).catch(() => null);
	if (blob === null) {
		return json({ message: "File not found." }, 404);
	}
	const name = row.name.replaceAll(/["\\\r\n]/g, "_");
	return new Response(blob, {
		headers: {
			"content-type": row.mime,
			"content-disposition": `attachment; filename="${name}"; filename*=UTF-8''${encodeURIComponent(row.name)}`,
			"x-content-type-options": "nosniff",
		},
	});
}
