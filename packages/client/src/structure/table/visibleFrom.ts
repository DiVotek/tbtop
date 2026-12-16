/**
 * Column `visibleFrom`: a column hidden by default while the table itself is
 * narrower than a breakpoint. The width is the table's own, not the window's,
 * so a table beside the sidebar, in a modal or a relation manager hides the
 * same columns at the same width. The breakpoints are Tailwind's container
 * sizes (`@sm` … `@xl`), in rem.
 */
import { type RefCallback, useCallback, useLayoutEffect, useState } from "react";
import type { TableColumn } from "../types";

export const VISIBLE_FROM_REM = { sm: 24, md: 28, lg: 32, xl: 36 } as const;

export type Breakpoint = keyof typeof VISIBLE_FROM_REM;

function remPx(): number {
	if (typeof document === "undefined") {
		return 16;
	}
	return Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
}

/**
 * True when the column's default is to hide at this table width. An unknown
 * width (not measured yet, or no layout as in tests) hides nothing.
 */
export function belowVisibleFrom(col: TableColumn, width: number | undefined): boolean {
	const rem = col.visibleFrom ? VISIBLE_FROM_REM[col.visibleFrom] : undefined;
	if (rem === undefined || width === undefined || width <= 0) {
		return false;
	}
	return width < rem * remPx();
}

/** The live layout width of an element, measured before paint and on every resize. */
export function useElementWidth<T extends HTMLElement>(): [RefCallback<T>, number | undefined] {
	const [node, setNode] = useState<T | null>(null);
	const [width, setWidth] = useState<number | undefined>();
	const ref = useCallback((el: T | null) => setNode(el), []);

	useLayoutEffect(() => {
		if (!node) {
			return;
		}
		// Layout width, not getBoundingClientRect: a dialog's zoom-in scales the
		// box while it opens, and ResizeObserver never reports a transform.
		const measure = () => setWidth(node.offsetWidth);
		measure();
		if (typeof ResizeObserver === "undefined") {
			return;
		}
		const observer = new ResizeObserver(measure);
		observer.observe(node);
		return () => observer.disconnect();
	}, [node]);

	return [ref, width];
}
