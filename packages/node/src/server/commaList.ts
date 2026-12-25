/** `"a, b,,c"` → `["a", "b", "c"]`: comma-separated entries, trimmed, blanks dropped. */
export const commaList = (text: string): string[] =>
	text.split(",").flatMap((part) => (part.trim() === "" ? [] : [part.trim()]));
