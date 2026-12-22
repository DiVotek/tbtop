import { Effects } from "../../dsl";
import { HttpError } from "../http";

/** A ValidationException out of onSubmit is the form's errors bag, as Laravel answers it. */
export function thrownErrors(error: unknown): { errors: Record<string, string[]> } {
	const errors =
		error instanceof HttpError && error.status === 422 ? error.body.errors : undefined;
	if (errors === undefined || errors === null || typeof errors !== "object") {
		throw error;
	}
	return { errors: errors as Record<string, string[]> };
}

export const isErrors = (value: unknown): value is { errors: Record<string, string[]> } =>
	value !== null && typeof value === "object" && !(value instanceof Effects) && "errors" in value;
