import { trans } from "../../i18n";
import { invalid, json } from "../http";
import { validate } from "../validation/validator";
import { MediaRefusal } from "./ingest";
import type { MediaLibrary } from "./library";

/** A refusal answers 422 with its message; a failed store is a plain 500. */
export function refusalResponse(error: unknown): Response {
	if (!(error instanceof MediaRefusal)) {
		throw error;
	}
	if (error.reason === "store_failed") {
		return json({ message: "Upload failed." }, 500);
	}
	const message = trans(`media.errors.${error.reason}`);
	return json({ message, errors: { file: [message] } }, 422);
}

/** `exists:tbtop_media_folders,id` against the library's store. */
export async function checked(
	library: MediaLibrary,
	data: unknown,
	rules: Record<string, string[]>,
) {
	const exists = {
		message: "The selected :attribute is invalid.",
		check: async (value: unknown) => (await library.store.findFolder(Number(value))) !== null,
	};
	const result = await validate(data, rules, { hostRules: { exists } });
	if (!result.ok) {
		throw invalid(result.errors);
	}
	return result.validated;
}

export const FOLDER_ID = ["nullable", "integer", "exists:tbtop_media_folders,id"];
