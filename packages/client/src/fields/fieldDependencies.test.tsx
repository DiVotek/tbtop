import { describe, expect, mock, test } from "bun:test";
import { act, render, waitFor } from "@testing-library/react";
import { ensureBuiltinsRegistered } from "../render/registerBuiltins";
import { FormControllerProvider } from "../structure/formContext";
import { useFormController } from "../structure/formController";
import { wrapForStructure as wrap } from "../structure/testFixtures";
import type { FormController } from "../structure/types";
import type { DependencyConfig, DependencyState, DepsBag } from "./fieldDependencies";
import { readDeps, useFieldDependencies } from "./fieldDependencies";
import { RelationForm, type RelationOptionsBag } from "./relationField";
import { SelectForm } from "./selectField";
import type { SelectMultiOptionsBag } from "./selectShared";

ensureBuiltinsRegistered();

interface Row {
	value: string;
	label: string;
}
const ROWS: Row[] = [
	{ value: "1", label: "Kyiv" },
	{ value: "2", label: "Lviv" },
];

const Wrap = wrap(() => new Response("{}"));

function optionLabel(row: unknown): string {
	const r = row as Row;
	return r.label;
}
function optionValue(row: unknown): string {
	const r = row as Row;
	return r.value;
}
async function onLoad(_ctx: unknown, value: string): Promise<Row> {
	const found = ROWS.find((r) => r.value === value);
	if (!found) {
		throw new Error("not found");
	}
	return found;
}

// ── Hook unit tests ───────────────────────────────────────────────────────────
// Reset-on-parent-change behavior lives at the form level now (see
// useDependentResets.ts / dependentResets.test.tsx) — this hook only resolves
// deps/ready/disabled, so these tests cover that surface alone.

interface HookCapture {
	states: DependencyState[];
	ctrls: FormController[];
}

function mountHook(config: DependencyConfig, initial: Record<string, unknown>): HookCapture {
	const cap: HookCapture = { states: [], ctrls: [] };
	function Outer() {
		const ctrl = useFormController({ initial });
		cap.ctrls.push(ctrl);
		return (
			<FormControllerProvider value={ctrl}>
				<Inner />
			</FormControllerProvider>
		);
	}
	function Inner() {
		cap.states.push(useFieldDependencies({ config }));
		return null;
	}
	render(<Outer />);
	return cap;
}

describe("useFieldDependencies", () => {
	test("parent unfilled → not ready and disabled by default", () => {
		const { states } = mountHook(
			{ dependsOn: ["country_id"] },
			{ country_id: null, city_id: null },
		);
		const s = states.at(-1) as DependencyState;
		expect(s.hasDeps).toBe(true);
		expect(s.ready).toBe(false);
		expect(s.disabledByParent).toBe(true);
		expect(s.deps).toEqual({});
	});

	test("parent filled → ready, deps carry the parent value, not disabled", () => {
		const cap = mountHook({ dependsOn: ["country_id"] }, { country_id: null, city_id: null });
		act(() => (cap.ctrls.at(-1) as FormController).set("country_id", "5"));
		const s = cap.states.at(-1) as DependencyState;
		expect(s.ready).toBe(true);
		expect(s.deps).toEqual({ country_id: "5" });
		expect(s.disabledByParent).toBe(false);
	});

	test("boolean parents use the same non-empty spelling for true and false", () => {
		const cap = mountHook({ dependsOn: ["enabled"] }, { enabled: true, child: null });
		expect((cap.states.at(-1) as DependencyState).deps).toEqual({ enabled: "1" });

		act(() => (cap.ctrls.at(-1) as FormController).set("enabled", false));

		const state = cap.states.at(-1) as DependencyState;
		expect(state.deps).toEqual({ enabled: "0" });
		expect(state.ready).toBe(true);
	});

	test("a dotted dependency reads a translatable parent's locale entry", () => {
		const cap = mountHook(
			{ dependsOn: ["title.en"] },
			{ title: { en: "", uk: "" }, preview: null },
		);
		expect((cap.states.at(-1) as DependencyState).ready).toBe(false);

		act(() => (cap.ctrls.at(-1) as FormController).set("title", { en: "Hello", uk: "" }));

		const s = cap.states.at(-1) as DependencyState;
		expect(s.ready).toBe(true);
		expect(s.deps).toEqual({ "title.en": "Hello" });
	});

	test("locale entries of the same parent are independent dependencies", () => {
		const cap = mountHook(
			{ dependsOn: ["title.uk"] },
			{ title: { en: "Hello", uk: "" }, preview: null },
		);
		// The en entry being filled must not satisfy a uk dependency.
		expect((cap.states.at(-1) as DependencyState).deps).toEqual({});

		act(() => (cap.ctrls.at(-1) as FormController).set("title", { en: "Hello", uk: "Привіт" }));

		expect((cap.states.at(-1) as DependencyState).deps).toEqual({ "title.uk": "Привіт" });
	});

	test("a literal dotted field name still wins over locale-map lookup", () => {
		const cap = mountHook(
			{ dependsOn: ["a.b"] },
			{ "a.b": "literal", a: { b: "nested" }, preview: null },
		);
		expect((cap.states.at(-1) as DependencyState).deps).toEqual({ "a.b": "literal" });
	});

	test("whenParentEmpty 'empty' → enabled even when parent unfilled", () => {
		const { states } = mountHook(
			{ dependsOn: ["country_id"], whenParentEmpty: "empty" },
			{ country_id: null, city_id: null },
		);
		const s = states.at(-1) as DependencyState;
		expect(s.ready).toBe(false);
		expect(s.disabledByParent).toBe(false);
	});
});

// ── Integration with RelationForm ──────────────────────────────────────────────

interface RelCapture {
	ctrls: FormController[];
	deps?: DepsBag;
}

function renderRelation(opts: RelationOptionsBag, initial: Record<string, unknown>) {
	const cap: RelCapture = { ctrls: [] };
	function Harness() {
		const ctrl = useFormController({ initial });
		cap.ctrls.push(ctrl);
		const raw = ctrl.data.city_id;
		return (
			<FormControllerProvider value={ctrl}>
				<RelationForm
					name="city_id"
					value={typeof raw === "string" ? raw : null}
					onChange={(v) => ctrl.set("city_id", v)}
					options={opts}
				/>
			</FormControllerProvider>
		);
	}
	const result = render(
		<Wrap>
			<Harness />
		</Wrap>,
	);
	return { cap, container: result.container };
}

describe("RelationForm dependencies", () => {
	test("disabled and never queries while the parent is empty", async () => {
		const query = mock(async () => ROWS);
		const opts: RelationOptionsBag = {
			query,
			onLoad,
			optionLabel,
			optionValue,
			dependsOn: ["country_id"],
		};
		const { container } = renderRelation(opts, { country_id: null, city_id: null });

		await waitFor(() =>
			expect(container.querySelector('[data-testid="select-search-city_id"]')).not.toBeNull(),
		);
		const input = container.querySelector(
			'[data-testid="select-search-city_id"]',
		) as HTMLInputElement;
		expect(input.disabled).toBe(true);
		expect(query).not.toHaveBeenCalled();
	});

	test("queries with the parent value once the parent is set", async () => {
		let capturedDeps: DepsBag | undefined;
		const query = mock(async (_ctx: unknown, _search: string, deps?: DepsBag) => {
			capturedDeps = deps;
			return ROWS;
		});
		const opts: RelationOptionsBag = {
			query,
			onLoad,
			optionLabel,
			optionValue,
			dependsOn: ["country_id"],
			whenParentEmpty: "empty",
		};
		const { cap } = renderRelation(opts, { country_id: null, city_id: null });

		act(() => (cap.ctrls.at(-1) as FormController).set("country_id", "5"));
		await waitFor(() => expect(query).toHaveBeenCalled());
		expect(capturedDeps).toEqual({ country_id: "5" });
	});

	test("clearing the parent leaves the field disabled instead of stuck loading", async () => {
		let resolveRows = (_rows: Row[]): void => {};
		const query = mock(
			() =>
				new Promise<Row[]>((resolve) => {
					resolveRows = resolve;
				}),
		);
		const opts: RelationOptionsBag = {
			query,
			onLoad,
			optionLabel,
			optionValue,
			dependsOn: ["country_id"],
		};
		const { cap, container } = renderRelation(opts, { country_id: "5", city_id: null });

		await waitFor(() => expect(query).toHaveBeenCalled());
		act(() => (cap.ctrls.at(-1) as FormController).set("country_id", null));
		await waitFor(() =>
			expect(container.querySelector('[data-testid="select-search-city_id"]')).not.toBeNull(),
		);
		const input = container.querySelector(
			'[data-testid="select-search-city_id"]',
		) as HTMLInputElement;
		expect(input.disabled).toBe(true);
		act(() => resolveRows(ROWS));
	});

	test("keepValue refetches the selected label when deps change", async () => {
		const loadedDeps: Array<DepsBag | undefined> = [];
		const load = mock(async (_ctx: unknown, value: string, deps?: DepsBag): Promise<Row> => {
			loadedDeps.push(deps);
			return onLoad(_ctx, value);
		});
		const opts: RelationOptionsBag = {
			query: mock(async () => ROWS),
			onLoad: load,
			optionLabel,
			optionValue,
			dependsOn: ["country_id"],
			keepValue: true,
		};
		const { cap } = renderRelation(opts, { country_id: "5", city_id: "2" });

		await waitFor(() => expect(loadedDeps.at(-1)).toEqual({ country_id: "5" }));
		act(() => (cap.ctrls.at(-1) as FormController).set("country_id", "9"));
		await waitFor(() => expect(loadedDeps.at(-1)).toEqual({ country_id: "9" }));
		expect((cap.ctrls.at(-1) as FormController).data.city_id).toBe("2");
	});

	test("keepValue keeps the control mounted while the new label resolves", async () => {
		const gate = Promise.withResolvers<Row>();
		let loads = 0;
		const opts: RelationOptionsBag = {
			query: mock(async () => ROWS),
			onLoad: mock(async (ctx: unknown, value: string) => {
				loads += 1;
				return loads === 1 ? onLoad(ctx, value) : gate.promise;
			}),
			optionLabel,
			optionValue,
			dependsOn: ["country_id"],
			keepValue: true,
		};
		const { cap, container } = renderRelation(opts, { country_id: "5", city_id: "2" });

		await waitFor(() => expect(container.textContent).toContain("Lviv"));
		act(() => (cap.ctrls.at(-1) as FormController).set("country_id", "9"));

		await waitFor(() => expect(loads).toBe(2));
		expect(container.querySelector('[data-testid="select-search-city_id"]')).not.toBeNull();
		act(() => gate.resolve(ROWS[1] as Row));
	});
});

describe("multiple select dependencies", () => {
	test("keepValue resolves the chips again under the new parent and keeps them without one", async () => {
		const asked: Array<DepsBag | undefined> = [];
		const listed: Array<DepsBag | undefined> = [];
		const options: SelectMultiOptionsBag = {
			multiple: true,
			query: async (_ctx, _search, deps) => {
				listed.push(deps);
				return ROWS;
			},
			onLoad: async (_ctx, values, deps) => {
				asked.push(deps);
				return ROWS.filter((row) => values.includes(optionValue(row)));
			},
			optionLabel,
			optionValue,
			dependsOn: ["country_id"],
			keepValue: true,
		};
		const ctrls: FormController[] = [];
		function Harness() {
			const ctrl = useFormController({ initial: { country_id: "5", cities: ["2"] } });
			ctrls.push(ctrl);
			return (
				<FormControllerProvider value={ctrl}>
					<SelectForm
						name="cities"
						value={ctrl.data.cities as string[]}
						onChange={(v) => ctrl.set("cities", v)}
						options={options}
					/>
				</FormControllerProvider>
			);
		}
		const { container } = render(
			<Wrap>
				<Harness />
			</Wrap>,
		);
		const setParent = (value: string | null) =>
			act(() => (ctrls.at(-1) as FormController).set("country_id", value));

		await waitFor(() => expect(container.textContent).toContain("Lviv"));
		setParent("9");
		await waitFor(() => expect(asked.at(-1)).toEqual({ country_id: "9" }));
		await waitFor(() => expect(listed.at(-1)).toEqual({ country_id: "9" }));

		const before = listed.length;
		setParent(null);
		await waitFor(() =>
			expect(
				container.querySelector<HTMLInputElement>('[data-testid="select-cities"] input')
					?.disabled,
			).toBe(true),
		);
		expect(container.querySelector('[data-testid="chip-2"]')).not.toBeNull();
		expect(listed.length).toBe(before);
	});
});

describe("readDeps with a multi-value parent", () => {
	test("a multiple select, checkbox list or tags parent sends its list", () => {
		expect(readDeps(["tags"], { tags: ["a", 2, ""] })).toEqual({
			deps: { tags: ["a", "2"] },
			ready: true,
		});
	});

	test("an empty list leaves the dependent waiting", () => {
		expect(readDeps(["tags"], { tags: [] })).toEqual({ deps: {}, ready: false });
	});

	test("a daterange parent sends its filled ends", () => {
		expect(readDeps(["period"], { period: { from: "2026-12-01", to: null } })).toEqual({
			deps: { period: { from: "2026-12-01" } },
			ready: true,
		});
		expect(readDeps(["period"], { period: { from: null, to: null } }).ready).toBe(false);
	});
});
