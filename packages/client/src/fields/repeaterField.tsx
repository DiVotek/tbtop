import { useEffect, useRef } from "react";
import { useTranslation } from "../i18n/i18n";
import { safeUuid } from "../lib/safeUuid";
import { useRevalidatePath } from "../structure/revalidateField";
import type { StructureNode } from "../structure/structure";
import { Button } from "../ui/button";
import { groupLabelledBy } from "./fieldChrome";
import { type FieldCellProps, type FieldFormProps, fieldId } from "./fieldProps";
import { addItem, moveItem, removeAt, removeItem, swapAt } from "./repeaterItems";
import { RepeaterRow } from "./repeaterRow";
import { findSummaryNode } from "./summaryLabel";
import { OptionLabelSink, useSummaryLabels } from "./summaryLabels";

type Item = Record<string, unknown>;

interface RepeaterOptions {
	label?: string;
	fields?: StructureNode[];
	minItems?: number;
	maxItems?: number;
	defaultItems?: number;
	collapsible?: boolean;
	summary?: string;
}

export function RepeaterCell({ value }: FieldCellProps<Item[]>) {
	const t = useTranslation();
	if (!value || value.length === 0) {
		return null;
	}
	const label =
		value.length === 1
			? t("field.repeater.item_singular")
			: t("field.repeater.items").replace("{count}", String(value.length));
	return <span className="text-xs text-muted-foreground">{label}</span>;
}

export function RepeaterForm({
	id,
	name,
	value,
	onChange,
	disabled,
	describedBy,
	options,
}: FieldFormProps<Item[], RepeaterOptions>) {
	const t = useTranslation();
	const subFields = options?.fields ?? [];
	const minItems = options?.minItems ?? 0;
	const maxItems = options?.maxItems;
	const defaultItems = options?.defaultItems ?? 0;
	const collapsible = options?.collapsible === true;
	const summaryField = options?.summary;
	const seeded: Item[] =
		defaultItems > 0 && !disabled ? Array.from({ length: defaultItems }, () => ({})) : [];
	const items: Item[] = value !== undefined && value !== null ? value : seeded;
	const { keys, initialIndexOf } = useStableItemKeys(items);
	const markRowsChanged = useRevalidateOwnOnRowChange(name, items.length);
	const summaryNode = collapsible ? findSummaryNode(subFields, summaryField) : undefined;
	const summary = useSummaryLabels(
		summaryNode,
		items.map((item) => ({
			value: summaryField ? item[summaryField] : undefined,
			scope: item,
		})),
	);

	function emit(next: Item[], keyMutation: (k: string[]) => string[]): void {
		keys.current = keyMutation(keys.current);
		onChange(next);
	}

	function emitRows(next: Item[], keyMutation: (k: string[]) => string[]): void {
		markRowsChanged();
		emit(next, keyMutation);
	}

	return (
		<div
			role="group"
			aria-labelledby={groupLabelledBy(fieldId({ id, name }), options?.label)}
			aria-describedby={describedBy}
			data-field={name}
			className="flex flex-col gap-2"
		>
			<OptionLabelSink report={summary.report}>
				{items.map((item, index) => (
					<RepeaterRow
						key={keys.current[index]}
						repeaterName={name}
						item={item}
						index={index}
						initialIndex={initialIndexOf(keys.current[index])}
						itemCount={items.length}
						subFields={subFields}
						minItems={minItems}
						disabled={disabled}
						collapsible={collapsible}
						summaryField={summaryField}
						summaryNode={summaryNode}
						summaryLabels={summary.labels}
						onSubFieldChange={(subName, next) => {
							const nextItems = items.map((it, i) =>
								i === index ? { ...it, [subName]: next } : it,
							);
							emit(nextItems, (k) => k);
						}}
						onRemove={() =>
							emitRows(removeItem(items, index), (k) => removeAt(k, index))
						}
						onMoveUp={() =>
							emit(moveItem(items, index, "up"), (k) => swapAt(k, index, index - 1))
						}
						onMoveDown={() =>
							emit(moveItem(items, index, "down"), (k) => swapAt(k, index, index + 1))
						}
					/>
				))}
			</OptionLabelSink>
			{summary.loader}
			<Button
				type="button"
				variant="outline"
				size="sm"
				disabled={disabled || (maxItems !== undefined && items.length >= maxItems)}
				onClick={() => emitRows(addItem(items, subFields), (k) => [...k, safeUuid()])}
				className="self-start"
			>
				{t("field.repeater.add_item")}
			</Button>
		</div>
	);
}

/**
 * Re-checks the repeater's own error (min/max/required) once an add or
 * remove has committed — the form's data only holds the new rows on the
 * render after the change, so the check runs from an effect, not the click.
 * Rows' errors are left to their own blurs.
 */
function useRevalidateOwnOnRowChange(name: string, rowCount: number): () => void {
	const revalidate = useRevalidatePath();
	const pending = useRef(false);
	useEffect(() => {
		if (!pending.current) {
			return;
		}
		pending.current = false;
		revalidate(name, "own");
	}, [name, rowCount, revalidate]);
	return () => {
		pending.current = true;
	};
}

/**
 * Assigns each row a stable UUID key that follows it through reorders
 * (moveUp/moveDown swap the key alongside the item), and records the index
 * each key had when first assigned. That original index is how a row's
 * `initial` value is found after a reorder: `initial` is captured once at
 * mount and stays keyed by position, so only a row's own original position —
 * not its current one — can look it up correctly. A row added afterward
 * (via "Add item") gets no entry: it has no `initial` counterpart at all.
 */
function useStableItemKeys(items: Item[]): {
	keys: { current: string[] };
	initialIndexOf: (key: string | undefined) => number | undefined;
} {
	const keysRef = useRef<string[]>([]);
	const originalIndexRef = useRef<Map<string, number>>(new Map());
	if (keysRef.current.length !== items.length) {
		const next = keysRef.current.slice(0, items.length);
		while (next.length < items.length) {
			const key = safeUuid();
			originalIndexRef.current.set(key, next.length);
			next.push(key);
		}
		keysRef.current = next;
	}
	return {
		keys: keysRef,
		initialIndexOf: (key) =>
			key !== undefined ? originalIndexRef.current.get(key) : undefined,
	};
}
