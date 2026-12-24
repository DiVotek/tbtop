/** A decimal as an integer and a power-of-ten scale: 19.99 is { digits: 1999n, scale: 2 }. */
interface Decimal {
	digits: bigint;
	scale: number;
}

const NUMBER = /^\s*([+-]?)(\d*)(?:\.(\d*))?(?:e([+-]?\d+))?\s*$/i;

function parseDecimal(value: unknown): Decimal | undefined {
	const match = NUMBER.exec(String(value ?? ""));
	const [, sign = "", whole = "", fraction = "", exponent = "0"] = match ?? [];
	if (!match || whole + fraction === "") {
		return undefined;
	}
	const scale = fraction.length - Number(exponent);
	const digits = BigInt(`${sign}${whole}${fraction}`);
	return scale < 0 ? { digits: digits * 10n ** BigInt(-scale), scale: 0 } : { digits, scale };
}

/**
 * Laravel's multiple_of in exact decimals (BigDecimal): 19.99 is a multiple
 * of 0.01, which a float remainder denies. A zero step fails.
 */
export function isMultipleOf(value: unknown, step: string | undefined): boolean {
	const x = parseDecimal(value);
	const y = parseDecimal(step);
	if (!x || !y || y.digits === 0n) {
		return false;
	}
	// x / y = (xd * 10^ys) / (yd * 10^xs): whole when nothing remains.
	const numerator = x.digits * 10n ** BigInt(y.scale);
	const denominator = y.digits * 10n ** BigInt(x.scale);
	return numerator % denominator === 0n;
}

const DECIMAL = /^[+-]?\d*\.?(\d*)$/;

/** Laravel's decimal:min[,max]: the digits after the point, counted as written. */
export function hasDecimalPlaces(value: unknown, params: string[]): boolean {
	const match = DECIMAL.exec(String(value ?? ""));
	if (!match || params[0] === undefined) {
		return false;
	}
	const places = (match[1] ?? "").length;
	const low = Number(params[0]);
	if (params[1] === undefined) {
		return places === low;
	}
	return places >= low && places <= Number(params[1]);
}
