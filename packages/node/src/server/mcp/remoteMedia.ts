import { trans } from "../../i18n";
import { MediaRefusal } from "../media/ingest";
import { acceptList } from "../uploads/config";
import { allowsMime } from "../uploads/mime";
import { AgentError } from "./answer";
import type { Reference, Target } from "./remoteFiles";

/**
 * A media field's `{url}` (RemoteFiles::media()): imported into the library
 * like its URL import, then checked against the field's own accept list; a
 * refused item is removed again. Answers the item's id.
 */
export async function importMedia(at: Target, ref: Reference): Promise<number> {
	const library = at.env.media;
	if (library === null) {
		throw new AgentError(`${at.path}: the panel has no media library.`);
	}
	const refuse = (reason: string) =>
		new AgentError(`${at.path}: ${trans(`media.errors.${reason}`)}`);
	const row = await library
		.import(ref.url, { name: ref.name ?? null, alt: ref.alt ?? null })
		.catch((error: unknown) => {
			throw error instanceof MediaRefusal ? refuse(error.reason) : error;
		});
	const accept = acceptList(at.field.toNode().options.accept);
	if (
		!allowsMime(
			row.mime,
			accept.map((part) => part.trim()).filter((part) => part !== ""),
		)
	) {
		await library.remove(row);
		throw refuse("mime_not_allowed");
	}
	return row.id;
}
