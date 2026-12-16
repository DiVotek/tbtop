import type { StructureNode } from "../structure/types";
import type { OptionMap } from "./asyncOptions";
import type { LabeledOption } from "./optionLabel";

type Bag = Record<string, unknown>;

/** Kinds whose stored value is one or more option values, never display text. */
const OPTION_KINDS = new Set(["select", "radio", "checkboxlist", "togglebuttons", "relation"]);

export interface SummaryLocales {
	activeLocale: string;
	defaultLocale: string;
}

export interface SummaryLabelInput {
	/** The summary field's own node; undefined when the name matches no sibling field. */
	node: StructureNode | undefined;
	value: unknown;
	locales: SummaryLocales;
	/** Labels resolved for async options (a select with query(), a relation). */
	resolved?: OptionMap;
}

/**
 * The one-line text a summary field's value reads as: a collapsed repeater
 * row's title, an embed card's subtitle. An option-valued field (select,
 * radio, checkbox list, toggle buttons, relation) shows the picked options'
 * labels, joined with ", " for a list; a value with no known label keeps its
 * raw id. Text shows as is, a translatable map in the active locale, then the
 * default, then the first non-empty one. Anything else is "".
 */
export function summaryLabel({ node, value, locales, resolved }: SummaryLabelInput): string {
	if (node && OPTION_KINDS.has(node.kind)) {
		const options = staticOptions(node);
		return (optionValues(value) ?? []).map((v) => labelOf(v, options, resolved)).join(", ");
	}
	if (typeof value === "string") {
		return value;
	}
	if (typeof value === "number") {
		return String(value);
	}
	if (isLocaleMap(value)) {
		return localized(value, locales);
	}
	return "";
}

/**
 * The option values a summary field holds that only an endpoint can label:
 * none for a field whose options all ship in the schema.
 */
export function valuesNeedingLookup(node: StructureNode | undefined, value: unknown): string[] {
	if (!node || !OPTION_KINDS.has(node.kind) || !isAsync(node)) {
		return [];
	}
	const options = staticOptions(node);
	return (optionValues(value) ?? []).filter(
		(v) => v !== "" && !options?.some((o) => o.value === v),
	);
}

/** A field named `name` among `fields`; summary names a direct sibling field. */
export function findSummaryNode(
	fields: StructureNode[],
	name: string | null | undefined,
): StructureNode | undefined {
	return name ? fields.find((field) => field.name === name) : undefined;
}

export function isAsync(node: StructureNode): boolean {
	return typeof (node.options as Bag | undefined)?.onLoad === "function";
}

/** Records carry int ids (2) while wire options are string-cast ("2"). */
function optionValues(value: unknown): string[] | undefined {
	if (Array.isArray(value)) {
		return value.filter(isScalar).map(String);
	}
	if (isScalar(value)) {
		return [String(value)];
	}
	return undefined;
}

function isScalar(value: unknown): value is string | number {
	return typeof value === "string" || typeof value === "number";
}

function staticOptions(node: StructureNode): LabeledOption[] | undefined {
	const options = (node.options as Bag | undefined)?.options;
	return Array.isArray(options) ? (options as LabeledOption[]) : undefined;
}

function labelOf(
	value: string,
	options: LabeledOption[] | undefined,
	resolved: OptionMap | undefined,
): string {
	return options?.find((o) => o.value === value)?.label ?? resolved?.[value]?.label ?? value;
}

function isLocaleMap(value: unknown): value is Bag {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function localized(map: Bag, locales: SummaryLocales): string {
	return (
		nonEmpty(map[locales.activeLocale]) ??
		nonEmpty(map[locales.defaultLocale]) ??
		Object.values(map)
			.map(nonEmpty)
			.find((s) => s !== undefined) ??
		""
	);
}

function nonEmpty(value: unknown): string | undefined {
	return typeof value === "string" && value !== "" ? value : undefined;
}
