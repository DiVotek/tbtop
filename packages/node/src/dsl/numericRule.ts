import { nullableUnlessDemanded } from "./staticOptionsRule";

/**
 * The `numeric` rule a number input implies (NumericRule.php), for a number
 * field and an inline number column alike. The client sends text it could not
 * read as a number as typed, so that text fails instead of being saved.
 * Rules that declare `numeric` themselves stay as they are.
 */
export function numericRule(entries: string[]): string[] {
	if (entries.some((entry) => entry.split(":", 1)[0] === "numeric")) {
		return entries;
	}
	return nullableUnlessDemanded([...entries, "numeric"]);
}
