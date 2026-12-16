/**
 * Column-visibility state for a table: which columns are shown, persisted to
 * localStorage under a table-name-derived key. Extracted from tableBlock.tsx.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import type { TableColumn } from "../types";
import { tableStateKey } from "./useColumnLayout";
import { belowVisibleFrom } from "./visibleFrom";

export interface ColumnVisibility {
	visibleColumns: Set<string>;
	toggleColumn: (name: string) => void;
}

/**
 * Resolves the visible set from the current columns plus explicit user
 * overrides. A column's default is hidden when it is hiddenByDefault or the
 * table is narrower than its visibleFrom; an explicit choice beats both.
 */
function resolveVisible(
	columns: TableColumn[],
	overrides: Record<string, boolean>,
	width: number | undefined,
): Set<string> {
	const visible = new Set<string>();
	for (const col of columns) {
		const shown = Object.hasOwn(overrides, col.name)
			? overrides[col.name]
			: col.hiddenByDefault !== true && !belowVisibleFrom(col, width);
		if (shown) {
			visible.add(col.name);
		}
	}
	return visible;
}

function isOverridesShape(value: unknown): value is Record<string, boolean> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readOverrides(key: string): Record<string, boolean> {
	try {
		const stored = localStorage.getItem(key);
		if (!stored) {
			return {};
		}
		const parsed: unknown = JSON.parse(stored);
		return isOverridesShape(parsed) ? parsed : {};
	} catch {
		return {};
	}
}

/**
 * `tableWidth` is the table's measured width, for visibleFrom defaults; leave
 * it out where the screen doesn't matter (the export dialog).
 */
export function useColumnVisibility(
	columns: TableColumn[],
	tableName: string,
	tableWidth?: number,
): ColumnVisibility {
	// `v2` marks the switch from a flat visible-names array to a map of
	// explicit deviations from default; old-format entries are inert dead
	// bytes, not migrated.
	const key = tableStateKey(columns, tableName, "columns", "v2");

	const [overrides, setOverrides] = useState<Record<string, boolean>>(() => readOverrides(key));

	useEffect(() => {
		setOverrides(readOverrides(key));
	}, [key]);

	const visibleColumns = useMemo(
		() => resolveVisible(columns, overrides, tableWidth),
		[columns, overrides, tableWidth],
	);

	const toggleColumn = useCallback(
		(name: string) => {
			setOverrides((prev) => {
				// Toggle what the user sees now, so a column hidden by the narrow
				// table turns on with one click and stays on at every width.
				const shown = resolveVisible(columns, prev, tableWidth).has(name);
				const next = { ...prev, [name]: !shown };
				try {
					localStorage.setItem(key, JSON.stringify(next));
				} catch {
					// ignore storage errors
				}
				return next;
			});
		},
		[key, columns, tableWidth],
	);

	return { visibleColumns, toggleColumn };
}

/** Counts filter values that are meaningfully set (non-empty). */
export function countActiveFilters(filterValues: Record<string, unknown>): number {
	return Object.values(filterValues).filter(isActiveFilterValue).length;
}

/** A filter value that narrows the query: not empty, not an empty list, a range with a bound. */
export function isActiveFilterValue(v: unknown): boolean {
	if (v === null || v === undefined || v === "") {
		return false;
	}
	if (Array.isArray(v)) {
		return v.length > 0;
	}
	if (typeof v === "object") {
		const obj = v as Record<string, unknown>;
		return Boolean(obj.from) || Boolean(obj.to);
	}
	return true;
}
