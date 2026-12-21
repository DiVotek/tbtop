import { ActionBuilder } from "./action";
import type { ChartBuilder } from "./chart";
import { Select } from "./fields/choices";
import type { Field } from "./fields/field";
import { Upload } from "./fields/files";
import { Relation } from "./fields/nested";
import { type Embed, Richtext } from "./fields/richtext";
import { Daterange } from "./fields/temporal";
import type { FormBuilder } from "./form";
import { isConditionMet } from "./inclusion";
import type { LiveRegion } from "./liveRegion";
import type { Stat } from "./stat";
import type { TableBuilder } from "./table/table";

interface Collected {
	forms: FormBuilder;
	actions: ActionBuilder;
	tables: TableBuilder;
	charts: ChartBuilder;
	stats: Stat;
}

type Kind = keyof Collected;

/** The kind as the duplicate-name error spells it. */
const KIND_LABEL: Record<Kind, string> = {
	forms: "form",
	actions: "action",
	tables: "table",
	charts: "chart",
	stats: "stat",
};

/**
 * The request-scoped registries of S: builders register by name before any
 * serialization, so a when(false) entity is found here but never reachable.
 * Every registration is kept, in order: of same-named entries the included
 * one is resolved, and assertUniqueNames() rejects two included ones (PageNames.php).
 */
export class Registry {
	private readonly collected: { [K in Kind]: Map<string, Collected[K][]> } = {
		forms: new Map(),
		actions: new Map(),
		tables: new Map(),
		charts: new Map(),
		stats: new Map(),
	};

	protected register<K extends Kind, T extends Collected[K]>(
		kind: K,
		name: string,
		builder: T,
	): T {
		const list = this.collected[kind].get(name);
		if (list === undefined) {
			this.collected[kind].set(name, [builder]);
		} else {
			list.push(builder);
		}
		return builder;
	}

	collectedForms(): Map<string, FormBuilder> {
		return this.resolved("forms");
	}

	collectedActions(): Map<string, ActionBuilder> {
		return this.resolved("actions");
	}

	collectedTables(): Map<string, TableBuilder> {
		return this.resolved("tables");
	}

	collectedCharts(): Map<string, ChartBuilder> {
		return this.resolved("charts");
	}

	collectedStats(): Map<string, Stat> {
		return this.resolved("stats");
	}

	/**
	 * Endpoints resolve every kind by name alone (the client posts /actions/{name}),
	 * so two included same-named entries would let one run the other's handler: two
	 * tables with deleteAction() would both delete through one, with the other's ids.
	 * An action no endpoint answers (no handle(), no query()) may repeat; a
	 * when(false) entry never clashes.
	 */
	assertUniqueNames(): void {
		for (const kind of Object.keys(this.collected) as Kind[]) {
			const clash = [...this.collected[kind]].find(([, builders]) => clashes(builders));
			if (clash !== undefined) {
				const label = KIND_LABEL[kind];
				throw new Error(
					`Duplicate ${label} name "${clash[0]}" on one page: endpoints resolve ${label}s by name, ` +
						"so one would run the other's handler. Give each a distinct name.",
				);
			}
		}
	}

	private resolved<K extends Kind>(kind: K): Map<string, Collected[K]> {
		const out = new Map<string, Collected[K]>();
		for (const [name, builders] of this.collected[kind]) {
			out.set(name, builders.find(isConditionMet) ?? (builders.at(-1) as Collected[K]));
		}
		return out;
	}

	private reachableOf<K extends Kind>(kind: K, name: string): Collected[K] | null {
		return this.collected[kind].get(name)?.find(isConditionMet) ?? null;
	}

	reachableTable(name: string): TableBuilder | null {
		return this.reachableOf("tables", name);
	}

	reachableForm(name: string): FormBuilder | null {
		return this.reachableOf("forms", name);
	}

	reachableChart(name: string): ChartBuilder | null {
		return this.reachableOf("charts", name);
	}

	reachableStat(name: string): Stat | null {
		return this.reachableOf("stats", name);
	}

	/** Actions also re-check authorize() against the gate. */
	reachableAction(name: string): ActionBuilder | null {
		const action = this.reachableOf("actions", name);
		return action?.isAuthorized() === true ? action : null;
	}

	findCreatableSelect(name: string): Select | null {
		return this.findNamed(
			name,
			(f): f is Select => f instanceof Select && f.creatableClosure() !== undefined,
		);
	}

	findQueryableSelect(name: string): Select | null {
		return this.findNamed(
			name,
			(f): f is Select => f instanceof Select && f.queryClosure() !== undefined,
		);
	}

	findDaterangeField(name: string): Daterange | null {
		return this.findNamed(
			name,
			(f): f is Daterange =>
				f instanceof Daterange && f.disabledRangesClosure() !== undefined,
		);
	}

	findRelationField(name: string): Relation | null {
		return this.findNamed(
			name,
			(f): f is Relation => f instanceof Relation && f.queryClosure() !== undefined,
		);
	}

	findUploadField(name: string): Upload | null {
		return this.findNamed(name, (f): f is Upload => f instanceof Upload);
	}

	findEmbed(fieldName: string, kind: string): Embed | null {
		const field = this.findField(
			(f): f is Richtext =>
				f instanceof Richtext && f.name === fieldName && f.findEmbed(kind) !== null,
		);
		return field?.findEmbed(kind) ?? null;
	}

	findLiveRegion(name: string): LiveRegion | null {
		return this.searchForms((form) => form.findLiveRegion(name));
	}

	/** A field endpoint's field: by its dotted repeater path, or the first so named. */
	private findNamed<T extends Field>(
		name: string,
		matches: (field: Field) => field is T,
	): T | null {
		return this.searchForms((form) => form.findNamedField(name, matches));
	}

	private findField<T extends Field>(matches: (field: Field) => field is T): T | null {
		return this.searchForms((form) => form.findField(matches));
	}

	/** First hit across the forms that exist; a when(false) form is skipped whole. */
	private searchForms<T>(search: (form: FormBuilder) => T | null): T | null {
		for (const form of this.collectedForms().values()) {
			if (!form.isIncluded()) {
				continue;
			}
			const found = search(form);
			if (found !== null) {
				return found;
			}
		}
		return null;
	}
}

function clashes(builders: readonly unknown[]): boolean {
	const serverBound = builders.filter(
		(builder) =>
			isConditionMet(builder) &&
			!(builder instanceof ActionBuilder && builder.isClientOnly()),
	);
	return serverBound.length > 1;
}
