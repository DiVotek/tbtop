import { useAppTimeZone } from "../app/appTimeZone";
import { useLocale } from "../i18n/i18n";
import { Input } from "../ui/input";
import { nullableCell } from "./cellHelpers";
import { parseDay } from "./daterangeDisabled";
import { toIsoDay } from "./daterangeValue";
import { formatDateTime, formatDayNumeric } from "./dateValue";
import { type FieldCellProps, type FieldFormProps, fieldId } from "./fieldProps";
import { instantOfWallClock, wallClockIn } from "./zonedTime";

export { DateForm } from "./dateForm";

export function DateCell({ value }: FieldCellProps<string>) {
	const { locale } = useLocale();
	const timeZone = useAppTimeZone();
	return nullableCell(value, (v) => {
		// new Date("2026-03-05") is UTC midnight — the day before west of UTC.
		const day = parseDay(String(v));
		if (day) {
			return <time dateTime={toIsoDay(day)}>{formatDayNumeric(day, locale)}</time>;
		}
		const date = new Date(String(v));
		if (Number.isNaN(date.getTime())) {
			return <span>{String(v)}</span>;
		}
		return (
			<time dateTime={date.toISOString()}>{formatDayNumeric(date, locale, timeZone)}</time>
		);
	});
}

export function DateTimeCell({ value }: FieldCellProps<string>) {
	const { locale } = useLocale();
	const timeZone = useAppTimeZone();
	return nullableCell(value, (v) => {
		const date = new Date(String(v));
		if (Number.isNaN(date.getTime())) {
			return <span>{String(v)}</span>;
		}
		// "05:15 PM" stays on one line in a narrow column.
		return (
			<time dateTime={date.toISOString()} className="whitespace-nowrap">
				{formatDateTime(date, locale, timeZone)}
			</time>
		);
	});
}

export function DateTimeForm({
	id,
	name,
	value,
	onChange,
	disabled,
	describedBy,
	required,
}: FieldFormProps<string>) {
	// The input shows and reads the app zone's wall clock, the same clock the
	// tables show, whatever zone the browser is in.
	const timeZone = useAppTimeZone();
	const date = parseDate(value);
	const local = date ? wallClockIn(date, timeZone) : "";
	return (
		<Input
			id={fieldId({ id, name })}
			name={name}
			type="datetime-local"
			value={local}
			onChange={(e) => onChange(toInstant(e.target.value, timeZone))}
			disabled={disabled}
			aria-required={required || undefined}
			aria-describedby={describedBy}
		/>
	);
}

function toInstant(local: string, timeZone: string | undefined): string | null {
	if (local === "") {
		return null;
	}
	return instantOfWallClock(local, timeZone)?.toISOString() ?? null;
}

function parseDate(value: unknown): Date | null {
	if (value instanceof Date && !Number.isNaN(value.getTime())) {
		return value;
	}
	if (typeof value !== "string" || value === "") {
		return null;
	}
	const date = new Date(value);
	return Number.isNaN(date.getTime()) ? null : date;
}
