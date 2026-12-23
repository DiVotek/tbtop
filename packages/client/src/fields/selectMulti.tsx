import { useRef, useState } from "react";
import { useClientActionContext } from "../structure/actionContext";
import { FieldSkeleton } from "../structure/defaults";
import { renderAsyncError } from "../structure/renderAsyncError";
import { useMultiResolvedLabels } from "./asyncMultiOptions";
import { bindDeps, type OptionMap } from "./asyncOptions";
import { useAsyncSearch } from "./asyncSearch";
import { useFieldDependencies } from "./fieldDependencies";
import type { FieldFormProps } from "./fieldProps";
import { ComboboxOption, matchesQuery } from "./selectMultiOption";
import { MultiComboboxShell } from "./selectMultiShell";
import type {
	SelectCreateConfig,
	SelectMultiOptionsBag,
	SelectOptionsBag,
	SelectValueType,
	StaticOption,
} from "./selectShared";
import { useReportOptionLabels } from "./summaryLabels";

export function SelectMultiForm(props: FieldFormProps<SelectValueType, SelectOptionsBag>) {
	const opts = props.options ?? {};
	if (opts.query) {
		return <AsyncMultiCombobox {...props} />;
	}
	return <StaticMultiCombobox {...props} />;
}

function StaticMultiCombobox(props: FieldFormProps<SelectValueType, SelectOptionsBag>) {
	const { id, name, value, onChange, onBlur, disabled, invalid, describedBy, required, options } =
		props;
	const choices = options?.options ?? [];
	const current = Array.isArray(value) ? value : [];
	const create = options?.create as SelectCreateConfig | undefined;
	// Created options aren't in `choices`; stash them so chips show names, not ids.
	const resolvedLabels = useRef<OptionMap>({}).current;

	function staticGetOption(v: string): StaticOption {
		return choices.find((o) => o.value === v) ?? resolvedLabels[v] ?? { value: v, label: v };
	}

	return (
		<MultiComboboxShell
			id={id}
			name={name}
			value={current}
			onChange={onChange}
			onBlur={onBlur}
			disabled={disabled}
			invalid={invalid}
			describedBy={describedBy}
			required={required}
			create={create}
			getOption={staticGetOption}
			resolvedLabels={resolvedLabels}
		>
			{(query) => {
				const filtered = choices.filter((o) => matchesQuery(o.label, query));
				return {
					exactMatch: filtered.some(
						(o) => o.label.toLowerCase() === query.trim().toLowerCase(),
					),
					nodes: filtered.map((opt) => <ComboboxOption key={opt.value} option={opt} />),
				};
			}}
		</MultiComboboxShell>
	);
}

function AsyncMultiCombobox(props: FieldFormProps<SelectValueType, SelectOptionsBag>) {
	const raw = (props.options ?? {}) as SelectMultiOptionsBag;
	const dep = useFieldDependencies({ config: raw });
	// Parents are declared but not all filled: list nothing, resolve nothing.
	const isGated = dep.hasDeps && !dep.ready;
	const opts = dep.hasDeps ? bindDeps(raw, dep.deps) : raw;
	const ctx = useClientActionContext();
	const reportLabels = useReportOptionLabels();
	const current = Array.isArray(props.value) ? props.value : [];
	const resolved = useMultiResolvedLabels({
		ctx,
		fieldName: props.name,
		value: isGated ? null : current,
		opts,
		refetchKey: dep.depsKey,
	});
	// A kept value keeps its chips while a parent is empty and nothing resolves.
	const lastLabels = useRef<OptionMap>({});
	if (resolved.kind === "ready" && !isGated) {
		lastLabels.current = resolved.labels;
	}
	const [query, setQuery] = useState("");
	const [refetchKey, setRefetchKey] = useState(0);
	const search = useAsyncSearch({
		ctx,
		query: isGated ? undefined : opts.query,
		search: query,
		refetchKey: `${refetchKey}:${dep.depsKey}`,
	});
	/** Options this dropdown has listed under these deps, so a selection keeps its label. */
	const seenRows = useRef<{ depsKey: string; rows: OptionMap }>({ depsKey: "", rows: {} });
	if (seenRows.current.depsKey !== dep.depsKey) {
		seenRows.current = { depsKey: dep.depsKey, rows: {} };
	}
	// Track whether the shell has rendered at least once with ready search results.
	// After initial render, query-driven refetches keep the shell mounted.
	const hasRenderedRef = useRef(false);

	// Initial load: both resolved labels AND search results must be ready.
	const isInitialLoad =
		!hasRenderedRef.current && (resolved.kind === "loading" || search.kind === "loading");

	if (isInitialLoad) {
		return <>{opts.loading ?? <FieldSkeleton />}</>;
	}
	// A host's own error slot replaces the control. Without one the control stays
	// and the list says the lookup failed: a skeleton would read as still loading.
	if (search.kind === "error" && opts.error !== undefined) {
		return <>{renderAsyncError(opts.error, search.message, null)}</>;
	}

	// Shell is now rendering — mark it.
	hasRenderedRef.current = true;

	const create = opts.create as SelectCreateConfig | undefined;

	// During a query-driven refetch, show an empty list inside the popup.
	const searchRows: StaticOption[] =
		search.kind === "ready" && !isGated
			? search.rows.map((row) => {
					const value = String(opts.optionValue?.(row) ?? "");
					return (
						opts.optionRow?.(row) ?? { value, label: opts.optionLabel?.(row) ?? value }
					);
				})
			: [];
	// A listed row carries its own label, so picking it needs no re-resolve.
	// Without this a fresh pick is missing from onLoad's map and its chip vanishes.
	for (const row of searchRows) {
		seenRows.current.rows[row.value] = row;
	}
	const resolvedLabels = {
		...seenRows.current.rows,
		...lastLabels.current,
	};
	reportLabels(props.name, resolvedLabels);

	// A value with no label from either source stays hidden:
	// a chip showing a raw id is worse than no chip.
	const visibleValues =
		opts.onLoad !== undefined ? current.filter((v) => v in resolvedLabels) : current;

	return (
		<MultiComboboxShell
			id={props.id}
			name={props.name}
			value={current}
			visibleValues={visibleValues}
			onChange={props.onChange}
			onBlur={props.onBlur}
			disabled={props.disabled || dep.disabledByParent}
			invalid={props.invalid}
			describedBy={props.describedBy}
			required={props.required}
			create={create}
			getOption={(v) => resolvedLabels[v] ?? { value: v, label: v }}
			resolvedLabels={resolvedLabels}
			onCreated={() => setRefetchKey((k) => k + 1)}
			onQueryChange={setQuery}
			failed={search.kind === "error"}
		>
			{() => ({
				exactMatch: searchRows.some(
					(r) => r.label.toLowerCase() === query.trim().toLowerCase(),
				),
				nodes: searchRows.map((r) => <ComboboxOption key={r.value} option={r} />),
			})}
		</MultiComboboxShell>
	);
}

export type { StaticOption };
