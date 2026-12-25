import type { ActionHandler } from "./actionCtx";
import { currentContext } from "./context";
import { assertNoEmbedCollisions } from "./fields/collisions";
import { Field } from "./fields/field";
import { Daterange } from "./fields/temporal";
import { LiveRegion } from "./liveRegion";
import { HasWhen, mixin } from "./mixin";
import { includes, Node } from "./node";
import { applySecretInput, recordData, seedSecrets } from "./record";
import { collectAll, findIn, findPath } from "./walk";

type UnionToIntersection<U> = (U extends unknown ? (x: U) => void : never) extends (
	x: infer I,
) => void
	? I
	: never;

type Simplify<T> = { [K in keyof T]: T[K] } & {};

declare const translations: unique symbol;

/**
 * A translatable field's value: one entry per content locale. Structurally a
 * `Record<string, V>`; the phantom brand tells it apart from a plain record such
 * as a keyvalue field's, so `T extends Translations<infer V>` maps it back to `V`.
 */
export type Translations<V> = Record<string, V> & { readonly [translations]: V };

/** The same payload without the phantom brand, as plain data is written. */
type Unbranded<T> =
	T extends Translations<infer V>
		? Record<string, Unbranded<V>>
		: T extends readonly (infer E)[]
			? Unbranded<E>[]
			: T extends object
				? { [K in keyof T]: Unbranded<T[K]> }
				: T;

type Flagged<C, K extends string> = C extends { readonly __flags: { readonly [P in K]: true } }
	? true
	: false;

/** `translatable()` on a repeater cascades to its sub-fields instead of wrapping the rows. */
type Cascaded<R extends readonly unknown[]> = {
	[I in keyof R]: R[I] extends { readonly __field: unknown }
		? R[I] & { readonly __flags: { readonly translatable: true } }
		: R[I];
};

type Rows<C, R extends readonly unknown[]> =
	Flagged<C, "translatable"> extends true
		? FormValues<Cascaded<R>>[] | null
		: FormValues<R>[] | null;

/** One value per selection, then one per locale: `translatable()` keeps `nullable|array` on the key. */
type Shaped<C, V> = C extends { readonly __rows: infer R extends readonly unknown[] }
	? Rows<C, R>
	: Flagged<C, "translatable"> extends true
		? Translations<NonNullable<Listed<C, V>> | null> | null
		: Listed<C, V>;

type Listed<C, V> = Flagged<C, "multiple"> extends true ? NonNullable<V>[] | null : V;

type ValueOf<C, V> = Flagged<C, "required"> extends true ? NonNullable<Shaped<C, V>> : Shaped<C, V>;

type ValuesOf<C> = C extends { readonly __field: { name: infer N extends string; value: infer V } }
	? { [K in N]: ValueOf<C, V> }
	: C extends { readonly __children: infer CC extends readonly unknown[] }
		? ValuesOf<CC[number]>
		: never;

/** The submitted payload of a form, inferred from the fields it contains. */
export type FormValues<C extends readonly unknown[]> = Simplify<
	UnionToIntersection<ValuesOf<C[number]>>
>;

/** One locale picked: a translatable value becomes its field value, required keeps it non-null. */
type Picked<T> =
	T extends Translations<infer V>
		? NonNullable<Picked<V>>
		: T extends readonly (infer E)[]
			? Picked<E>[]
			: T extends object
				? { [K in keyof T]: Picked<T[K]> }
				: T;

/**
 * `FormValues` with each translatable field resolved to one locale's value, as a
 * reader that picks the visitor's language sees it; repeater sub-fields included.
 */
export type LocalizedFormValues<C extends readonly unknown[]> = Picked<FormValues<C>>;

/** A form: fields and layout, a record, an onSubmit handler (FormBuilder.php). */
export class FormBuilder<C extends readonly unknown[] = readonly unknown[]> {
	declare readonly __children: C;
	private recordValue: Record<string, unknown> = {};
	private submitFn?: ActionHandler;
	private guard: boolean | null = null;
	private autosaveSpec: { action: string; idle: number; max: number } | null = null;

	constructor(
		readonly name: string,
		readonly children: C,
	) {}

	/** Initial data (page props); explicit keys win over field defaults. */
	record(record: Partial<Unbranded<FormValues<C>>> & Record<string, unknown>): this {
		this.recordValue = record;
		return this;
	}

	/** Runs after validation: `(ctx) => effects | redirect url`. */
	onSubmit(handler: ActionHandler<FormValues<C>>): this {
		this.submitFn = handler as ActionHandler;
		return this;
	}

	/** Per-form override of the unsaved-changes navigation guard. */
	guardUnsaved(enabled: boolean): this {
		this.guard = enabled;
		return this;
	}

	/**
	 * Saves the form in the background by running the page action `action`
	 * (a server action that needs the form, usually `.withoutValidation()`):
	 * `idle` seconds after the last change, and at least every `max` seconds
	 * while the user keeps typing. Off by default; `null` leaves it off for
	 * this render (e.g. once the record is published).
	 *
	 * The run is quiet: no reload, no toast, the page keeps focus and what is
	 * typed meanwhile. Of the action's effects only setFormData on values no
	 * field renders (a lock version in the record) is applied. A lost
	 * connection is retried; a refusal (conflict, forbidden, validation,
	 * haltModal) stops autosave with one message. Submit and form actions
	 * wait for a running autosave.
	 */
	autosave(action: string | null, timing: { idle?: number; max?: number } = {}): this {
		if (action === null || action === "") {
			this.autosaveSpec = null;
			return this;
		}
		const idle = timing.idle ?? 10;
		const max = timing.max ?? 60;
		if (!Number.isInteger(idle) || idle < 1) {
			throw new Error("Form autosave idle must be at least 1 second.");
		}
		if (!Number.isInteger(max) || max < idle) {
			throw new Error("Form autosave max must be at least its idle seconds.");
		}
		this.autosaveSpec = { action, idle, max };
		return this;
	}

	submitHandler(): ActionHandler | undefined {
		return this.submitFn;
	}

	/** The record as it ships: defaults seeded, dates and locale maps normalized. */
	recordData(): Record<string, unknown> {
		return recordData(this.recordValue, this.includedChildren());
	}

	/** Submitted input as onSubmit sees it: a secret() password's `null` dropped unless clearable(). */
	applySecretInput(input: Record<string, unknown>): Record<string, unknown> {
		return applySecretInput(input, this.includedChildren());
	}

	/** A secret() password's state comes from the raw record, which recordData() strips of it. */
	seedSecrets(): void {
		seedSecrets(this.recordValue, this.includedChildren());
	}

	/** Every field the form submits, at any depth. */
	getFields(): Field[] {
		return collectAll(this.includedChildren(), (c) => c instanceof Field) as Field[];
	}

	includedChildren(): unknown[] {
		return [...this.children].filter(includes);
	}

	/** The first field (embeds included) the predicate accepts; when(false) subtrees are skipped. */
	findField<T extends Field>(matches: (field: Field) => field is T): T | null {
		return findIn([...this.children], (c) => c instanceof Field && matches(c)) as T | null;
	}

	/**
	 * The field a field endpoint names (FormBuilder.php searchNamed): a dotted
	 * path from a top-level field (`rows.product`, a repeater row's field, row
	 * index left out), or a bare name, the first field so named. A dotted name
	 * that is no path is looked up whole.
	 */
	findNamedField<T extends Field>(name: string, matches: (field: Field) => field is T): T | null {
		const byPath = name.includes(".") ? this.findFieldAt(name.split("."), matches) : null;
		return byPath ?? this.findField((f): f is T => f.name === name && matches(f));
	}

	private findFieldAt<T extends Field>(
		path: string[],
		matches: (field: Field) => field is T,
	): T | null {
		const match = {
			isField: (c: unknown): c is Field => c instanceof Field,
			matches: (c: unknown) => c instanceof Field && matches(c),
		};
		for (const child of this.children) {
			const found = findPath(child, path, match);
			if (found !== null) {
				return found as T;
			}
		}
		return null;
	}

	findLiveRegion(name: string): LiveRegion | null {
		return findIn(
			[...this.children],
			(c) => c instanceof LiveRegion && c.name === name,
		) as LiveRegion | null;
	}

	toNode(): Node {
		assertNoEmbedCollisions(this.includedChildren());
		this.seedSecrets();
		this.seedRecordDependents();
		const options: Record<string, unknown> = { name: this.name, children: [...this.children] };
		if (this.guard !== null) {
			options.guardUnsaved = this.guard;
		} else if (!currentContext().unsavedGuard) {
			options.guardUnsaved = false;
		}
		if (this.autosaveSpec !== null) {
			options.autosave = { ...this.autosaveSpec };
		}
		return new Node("form", options, this.name).when(this.isIncluded());
	}

	toJSON(): unknown {
		return this.toNode().toJSON();
	}

	private seedRecordDependents(): void {
		const children = this.includedChildren();
		const regions = collectAll(children, (c) => c instanceof LiveRegion) as LiveRegion[];
		const ranged = collectAll(
			children,
			(c) => c instanceof Daterange && c.disabledRangesClosure() !== undefined,
		) as Daterange[];
		if (regions.length === 0 && ranged.length === 0) {
			return;
		}
		const record = this.recordData();
		for (const target of [...regions, ...ranged]) {
			target.seedInitialDeps(record);
		}
	}
}
export interface FormBuilder<C extends readonly unknown[] = readonly unknown[]> extends HasWhen {}
mixin(FormBuilder, [HasWhen]);
