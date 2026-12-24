import { type HTMLAttributes, type KeyboardEvent, useState } from "react";
import { Input } from "../ui/input";
import { nullableCell } from "./cellHelpers";
import { type FieldCellProps, type FieldFormProps, fieldId } from "./fieldProps";
import { type AffixOptions, InputGroup } from "./inputGroup";
import { canonicalNumber, isNumberDraft, parseNumber } from "./numberParse";

interface NumberOptions extends AffixOptions {
	placeholder?: string;
	step?: number | "any";
	/** Virtual keyboard hint; rendered as the `inputmode` attribute (default "decimal"). */
	inputMode?: HTMLAttributes<HTMLInputElement>["inputMode"];
}

export function NumberCell({ value }: FieldCellProps<number>) {
	return nullableCell(value, (v) => <span>{String(v)}</span>);
}

/**
 * Numeric display string for the raw value crossing the wire. Laravel decimal
 * casts arrive as numeric strings (e.g. "1234.50"), not JS numbers.
 */
function numberDisplay(value: number | string | null): string {
	if (typeof value === "number" && Number.isFinite(value)) {
		return String(value);
	}
	if (typeof value === "string" && value !== "" && Number.isFinite(Number(value))) {
		return value;
	}
	return "";
}

export function NumberForm({
	id,
	name,
	value,
	onChange,
	onBlur,
	disabled,
	invalid,
	describedBy,
	required,
	options,
}: FieldFormProps<number, NumberOptions>) {
	const display = numberDisplay(value as number | string | null);
	// Local draft survives a re-render that echoes back the number it holds
	// (e.g. "1," or "1,5" while typing) but yields to a genuine external
	// change — notably the rollback after a rejected save reconciling `value`.
	const [draft, setDraft] = useState(display);
	const [lastValue, setLastValue] = useState(value);
	if (value !== lastValue) {
		setLastValue(value);
		if (parseNumber(draft) !== parseNumber(display)) {
			setDraft(display);
		}
	}

	const commit = (text: string) => {
		setDraft(text);
		onChange(parseNumber(text));
	};

	return (
		<InputGroup options={options} disabled={disabled} invalid={invalid}>
			<Input
				id={fieldId({ id, name })}
				name={name}
				// A text input, not type="number": the native one drops a decimal
				// comma in an English-locale Chrome ("12,5" → 125) and steps the
				// value on the mouse wheel. numberParse reads either separator.
				type="text"
				autoComplete="off"
				value={draft}
				onChange={(e) => {
					if (isNumberDraft(e.target.value)) {
						commit(e.target.value);
					}
				}}
				onKeyDown={(e) => {
					const next = stepOnArrow(e, draft, options?.step);
					if (next !== null) {
						commit(next);
					}
				}}
				onBlur={() => {
					const canonical = canonicalNumber(draft);
					if (canonical !== null && canonical !== draft) {
						setDraft(canonical);
					}
					onBlur?.();
				}}
				disabled={disabled}
				aria-invalid={invalid || undefined}
				aria-required={required || undefined}
				aria-describedby={describedBy}
				placeholder={options?.placeholder}
				inputMode={options?.inputMode ?? "decimal"}
			/>
		</InputGroup>
	);
}

/** ArrowUp / ArrowDown add or take one step, as the native number input did. */
function stepOnArrow(
	e: KeyboardEvent<HTMLInputElement>,
	draft: string,
	step: number | "any" | undefined,
): string | null {
	if (e.key !== "ArrowUp" && e.key !== "ArrowDown") {
		return null;
	}
	e.preventDefault();
	const size = typeof step === "number" && step > 0 ? step : 1;
	const current = parseNumber(draft) ?? 0;
	const next = current + (e.key === "ArrowUp" ? size : -size);
	return String(Number(next.toFixed(decimals(size, current))));
}

function decimals(...values: number[]): number {
	return Math.max(...values.map((v) => (String(v).split(".")[1] ?? "").length));
}
