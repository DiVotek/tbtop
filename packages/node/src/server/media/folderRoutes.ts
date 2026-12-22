import { trans } from "../../i18n";
import { HttpError, invalid, json, readBody } from "../http";
import type { MediaLibrary } from "./library";
import { folderItem } from "./resource";
import { checked, FOLDER_ID } from "./validation";

type Handler = () => Promise<Response>;

/** api/media/folders (MediaFolderController): a flat list, create, rename or move, delete when empty. */
export function folderRoute(
	{ library, request, method }: { library: MediaLibrary; request: Request; method: string },
	idText: string,
): Handler | null {
	const store = library.store;
	if (idText === "") {
		const list = async () => json((await store.folders()).map(folderItem));
		const routes: Record<string, Handler> = { GET: list, POST: () => create(library, request) };
		return routes[method] ?? null;
	}
	if (!/^\d+$/.test(idText)) {
		return null;
	}
	const id = Number(idText);
	const routes: Record<string, Handler> = {
		PATCH: () => update(library, request, id),
		DELETE: () => destroy(library, id),
	};
	return routes[method] ?? null;
}

const missing = () => new HttpError(404, "Folder not found.");

async function create(library: MediaLibrary, request: Request): Promise<Response> {
	const data = await checked(library, await readBody(request), {
		name: ["required", "string", "max:255"],
		parentId: FOLDER_ID,
	});
	const parentId = data.parentId == null ? null : Number(data.parentId);
	const folder = await library.store.insertFolder({ name: String(data.name), parentId });
	return json(folderItem(folder), 201);
}

async function update(library: MediaLibrary, request: Request, id: number): Promise<Response> {
	if ((await library.store.findFolder(id)) === null) {
		throw missing();
	}
	const data = await checked(library, await readBody(request), {
		name: ["sometimes", "string", "max:255"],
		parentId: ["sometimes", ...FOLDER_ID],
	});
	const values: { name?: string; parentId?: number | null } = {};
	if ("name" in data) {
		values.name = String(data.name);
	}
	if ("parentId" in data) {
		values.parentId = data.parentId == null ? null : Number(data.parentId);
		if (await ownAncestor(library, id, values.parentId)) {
			throw invalid({ parentId: [trans("media.errors.folder_cycle")] });
		}
	}
	const folder = await library.store.updateFolder(id, values);
	if (folder === null) {
		throw missing();
	}
	return json(folderItem(folder));
}

/** Whether `parent` is the folder itself or one of its descendants: the move would make a cycle. */
async function ownAncestor(library: MediaLibrary, id: number, parent: number | null) {
	const seen = new Set<number>();
	for (let at = parent; at !== null && !seen.has(at); ) {
		if (at === id) {
			return true;
		}
		seen.add(at);
		at = (await library.store.findFolder(at))?.parentId ?? null;
	}
	return false;
}

async function destroy(library: MediaLibrary, id: number): Promise<Response> {
	const outcome = await library.store.deleteFolder(id);
	if (outcome === "missing") {
		throw missing();
	}
	if (outcome === "not_empty") {
		return json({ message: trans("media.errors.folder_not_empty") }, 409);
	}
	return new Response(null, { status: 204 });
}
