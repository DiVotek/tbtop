import {
	createContext,
	createElement,
	type ReactNode,
	useCallback,
	useContext,
	useEffect,
	useRef,
	useState,
} from "react";
import { useClientActionContext } from "../structure/actionContext";
import type { ClientActionContext, StructureNode } from "../structure/types";
import { type AsyncOptionsBase, buildLabelMap, type OptionMap } from "./asyncOptions";
import { readDeps } from "./fieldDependencies";
import { isAsync, valuesNeedingLookup } from "./summaryLabel";

type Bag = Record<string, unknown>;
type Deps = Record<string, string>;

/** Hands the labels an option field already knows to whoever titles a summary with them. */
type LabelReport = (fieldName: string, labels: OptionMap) => void;

const LabelSinkContext = createContext<LabelReport | null>(null);

export function OptionLabelSink({
	report,
	children,
}: {
	report: LabelReport;
	children: ReactNode;
}): ReactNode {
	return createElement(LabelSinkContext.Provider, { value: report }, children);
}

/**
 * Lets an async option field share the labels its dropdown listed or resolved,
 * so a collapsed row titles a fresh pick without a request. A no-op outside a
 * summary-titled container. The report only fills a cache: it is safe in render.
 */
export function useReportOptionLabels(): LabelReport {
	return useContext(LabelSinkContext) ?? noReport;
}

function noReport(): void {}

export interface SummaryEntry {
	value: unknown;
	/** The values the field's dependsOn names resolve against (a repeater row, an embed's data). */
	scope: Bag;
}

interface AsyncLabelBag extends AsyncOptionsBase {
	/** The field's kind: only a select's onLoad takes a list when multiple. */
	kind?: string;
	multiple?: boolean;
	dependsOn?: string[];
	onLoad?: (ctx: ClientActionContext, value: never, deps?: Deps) => Promise<unknown>;
	/** Select only: resolves a list of values in one request. */
	onLoadMany?: (ctx: ClientActionContext, values: string[], deps?: Deps) => Promise<unknown[]>;
}

interface LookupGroup {
	deps: Deps;
	values: string[];
}

/**
 * Labels for the summary values of an async option field (a select with
 * query(), a relation), keyed by option value. Summaries render without the
 * field, so its own lookup never runs: every value the cache lacks is resolved
 * by `loader` (render it next to the summaries), in one request per distinct
 * set of dependsOn values. Labels reported through `report` (wrap the editors
 * in OptionLabelSink) land first, so picking a listed option titles the row
 * at once.
 */
export function useSummaryLabels(
	node: StructureNode | undefined,
	entries: SummaryEntry[],
): { labels: OptionMap; report: LabelReport; loader: ReactNode } {
	const cacheRef = useRef<OptionMap>({});
	const askedRef = useRef(new Set<string>());
	const failuresRef = useRef(0);
	// Failures since the last lookup that labelled anything: the retry budget.
	const streakRef = useRef(0);
	const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
	useEffect(() => () => clearRetry(timerRef), []);
	const [, setVersion] = useState(0);
	const async = node !== undefined && isAsync(node);
	const isKnown = (value: string) =>
		cacheRef.current[value] !== undefined || askedRef.current.has(value);
	const groups = async ? pendingGroups({ node, entries, isKnown }) : [];
	const fieldName = node?.name;
	const report = useCallback<LabelReport>(
		(name, labels) => {
			if (name === fieldName) {
				cacheRef.current = { ...cacheRef.current, ...labels };
			}
		},
		[fieldName],
	);
	const onAsked = useCallback((values: string[], asked: boolean) => {
		for (const value of values) {
			if (asked) {
				askedRef.current.add(value);
			} else {
				askedRef.current.delete(value);
			}
		}
		if (!asked) {
			// The same values would rebuild the same key and never ask again.
			failuresRef.current += 1;
			streakRef.current += 1;
			if (streakRef.current <= MAX_RETRIES) {
				clearRetry(timerRef);
				timerRef.current = setTimeout(
					() => setVersion((v) => v + 1),
					RETRY_BASE_MS * 2 ** (streakRef.current - 1),
				);
			}
		}
	}, []);
	const onLabels = useCallback((labels: OptionMap) => {
		if (Object.keys(labels).length > 0) {
			streakRef.current = 0;
		}
		// A label the field reported meanwhile came from a newer listing.
		cacheRef.current = { ...labels, ...cacheRef.current };
		setVersion((v) => v + 1);
	}, []);
	const loader =
		node && async
			? createElement(SummaryLabelLoader, {
					opts: { ...(node.options as AsyncLabelBag), kind: node.kind },
					groupsKey: JSON.stringify({ attempt: failuresRef.current, groups }),
					onAsked,
					onLabels,
				})
			: null;
	return { labels: cacheRef.current, report, loader };
}

interface LoaderProps {
	opts: AsyncLabelBag;
	groupsKey: string;
	/** Marks values as on their way (true), or free to ask again after a failed lookup (false). */
	onAsked: (values: string[], asked: boolean) => void;
	onLabels: (labels: OptionMap) => void;
}

/** Mounted only for an async field: its endpoints need the page's client, which a static one never touches. */
function SummaryLabelLoader({ opts, groupsKey, onAsked, onLabels }: LoaderProps): null {
	const ctx = useClientActionContext();
	const ctxRef = useRef(ctx);
	ctxRef.current = ctx;
	const optsRef = useRef(opts);
	optsRef.current = opts;
	const mountedRef = useMountedRef();

	useEffect(() => {
		// The key only changes while a value awaits its label; no groups asks for nothing.
		const { groups } = JSON.parse(groupsKey) as { groups: LookupGroup[] };
		for (const group of groups) {
			onAsked(group.values, true);
			void fetchLabels(ctxRef.current, optsRef.current, group).then(
				(labels) => {
					if (!mountedRef.current) {
						return;
					}
					onLabels(labels);
					// A relation looks values up one by one: one that failed is asked again.
					const unlabelled = group.values.filter((v) => labels[v] === undefined);
					if (unlabelled.length > 0) {
						onAsked(unlabelled, false);
					}
				},
				() => onAsked(group.values, false),
			);
		}
	}, [groupsKey, onAsked, onLabels, mountedRef]);
	return null;
}

interface PendingInput {
	node: StructureNode;
	entries: SummaryEntry[];
	/** True when a value already has a label or a lookup on its way. */
	isKnown: (value: string) => boolean;
}

function pendingGroups({ node, entries, isKnown }: PendingInput): LookupGroup[] {
	const parents = (node.options as AsyncLabelBag | undefined)?.dependsOn ?? [];
	const groups = new Map<string, LookupGroup>();
	for (const entry of entries) {
		const missing = valuesNeedingLookup(node, entry.value).filter((v) => !isKnown(v));
		const { deps, ready } = readDeps(parents, entry.scope);
		// The field itself lists nothing until its parents are filled.
		if (missing.length > 0 && ready) {
			addToGroup(groups, deps, missing);
		}
	}
	return [...groups.values()];
}

function addToGroup(groups: Map<string, LookupGroup>, deps: Deps, values: string[]): void {
	const key = JSON.stringify(deps);
	const group = groups.get(key) ?? { deps, values: [] };
	group.values = [...new Set([...group.values, ...values])];
	groups.set(key, group);
}

/** One request for a select's whole list; a relation's endpoint answers one value at a time. */
async function fetchLabels(
	ctx: ClientActionContext,
	opts: AsyncLabelBag,
	{ deps, values }: LookupGroup,
): Promise<OptionMap> {
	const passDeps = Object.keys(deps).length > 0 ? deps : undefined;
	let rows: unknown[];
	if (opts.onLoadMany) {
		rows = await opts.onLoadMany(ctx, values, passDeps);
	} else if (opts.kind === "select" && opts.multiple === true && opts.onLoad) {
		const loaded = await opts.onLoad(ctx, values as never, passDeps);
		rows = Array.isArray(loaded) ? loaded : [];
	} else if (opts.onLoad) {
		const load = opts.onLoad;
		rows = await Promise.all(
			values.map((v) => load(ctx, v as never, passDeps).catch(() => null)),
		);
	} else {
		rows = [];
	}
	return buildLabelMap(
		rows.filter((row) => row !== null && row !== undefined),
		opts,
	);
}

function useMountedRef(): { current: boolean } {
	const ref = useRef(true);
	useEffect(() => {
		ref.current = true;
		return () => {
			ref.current = false;
		};
	}, []);
	return ref;
}

/** A failed lookup asks again by itself a few times in a row, backing off: 1 s, 2 s, 4 s. */
const MAX_RETRIES = 3;
const RETRY_BASE_MS = 1000;

function clearRetry(timer: { current: ReturnType<typeof setTimeout> | null }): void {
	if (timer.current !== null) {
		clearTimeout(timer.current);
	}
}
