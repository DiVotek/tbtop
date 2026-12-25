import type { AdminClient } from "../data/client";
import type { ModalSize } from "../ui/modal-shell";
import type { IconDef } from "../ui/node-icon";
import type { AsyncBlock } from "./asyncBlock";
import type { TableColumn } from "./tableColumnTypes";

export type {
	TableColumn,
	TableColumnBadgeOptions,
	TableColumnBooleanOptions,
	TableColumnIcon,
	TableColumnIconMapEntry,
	TableColumnLinkOptions,
	TableColumnSummary,
} from "./tableColumnTypes";

/** The panel guard's user as the model serializes it (`tbtop.user`); `$hidden` decides the rest. */
export type AuthUser = { id: string | number; email: string; name?: string } & Record<
	string,
	unknown
>;

export type NodeId = string;

export type ActionColor = "default" | "primary" | "danger" | "success" | "warning" | "gray";

export interface ConditionContext {
	record: Record<string, unknown> | undefined;
	data: Record<string, unknown>;
	user: unknown;
	/**
	 * Root scope for $root.-prefixed field resolution.
	 * Absent on root-level forms (treated as data). Present inside repeater
	 * rows where data = item and root = form-level data.
	 * Designed to support future $parent. multi-level nesting without wire changes.
	 */
	root?: Record<string, unknown>;
}

export type ConditionFn = (ctx: ConditionContext) => boolean;

export interface NodeMeta {
	id?: NodeId;
	/** Static boolean (server-side meta('hidden', true)) or a compiled hiddenIf condition. */
	hidden?: ConditionFn | boolean;
	/** Static boolean (server-side meta('disabled', true)) or a compiled disabledIf condition. */
	disabled?: ConditionFn | boolean;
	/** Compiled requiredIf condition — drives the live asterisk alongside options.required. */
	required?: ConditionFn | boolean;
}

export interface StructureNode<TKind extends string = string, TOptions = unknown> {
	kind: TKind;
	name?: string;
	options: TOptions;
	meta: NodeMeta;
}

export interface TabItem {
	name?: string;
	label: string;
	body: StructureNode;
	icon?: IconDef;
	badge?: string;
	active?: boolean;
}

export interface FormSubmission {
	prepare: (record: Record<string, unknown> | undefined) => void;
	commit: (saved: Record<string, unknown>) => void;
	finish: () => void;
}

export interface FormController {
	initial: Record<string, unknown>;
	data: Record<string, unknown>;
	isDirty: boolean;
	isValid: boolean;
	changedFields: string[];
	/** Active field-level errors, keyed by field name (dotted for nested paths). */
	fieldErrors: Record<string, string>;
	set: (field: string, value: unknown) => void;
	/** Reset to the current baseline, or replace it with saved values and mark the form clean. */
	reset: (values?: Record<string, unknown>) => void;
	/** @internal Track edits made after an Inertia submit captures its payload. */
	beginSubmit?: () => FormSubmission;
	/**
	 * @internal Waits for the form's running autosave (if any) and cancels a
	 * pending one, so a manual save never races it. Resolves with the values
	 * that save wrote back (merge them over `data`), `{}` without autosave.
	 */
	settleAutosave?: () => Promise<Record<string, unknown>>;
	/** @internal Ends the hold settleAutosave put on autosave; call when the manual save is over. */
	releaseAutosave?: () => void;
	/**
	 * Sets (or clears, with null) a field-level error — the action-endpoint
	 * field-errors channel (audit 5.20): a server action that throws a
	 * ValidationException surfaces per-field messages here instead of a
	 * single generic toast.
	 */
	setFieldError: (field: string, message: string | null) => void;
}

export interface ListQueryParams {
	page?: number;
	perPage?: number;
	sort?: string;
	search?: string;
	filters?: Record<string, unknown>;
	/** Per-column search input values, keyed by column name. */
	colSearch?: Record<string, string>;
	/** Active predefined tab name; the first declared tab when absent. */
	tab?: string;
}

/** Predefined table tab as declared on the wire (server Tab DSL). */
export interface TableTab {
	name: string;
	label: string;
	count: boolean;
	icon?: { name: string; position: string };
	tooltip?: string;
	/** Optional subtitle shown under the page title while this tab is active. */
	description?: string;
}

export interface TableController {
	/** The table's name; bulk actions send it so the server can resolve the selection against it. */
	name?: string;
	rows: unknown[];
	/** Total record count from paginated response; undefined for non-paginated. */
	total?: number;
	selectedIds: string[];
	queryParams: ListQueryParams;
	refresh: () => void;
	setQuery: (params: Partial<ListQueryParams>) => void;
	/** The user picked every row matching the table's state, not just `selectedIds`. */
	allMatching?: boolean;
	selectAll?: (ids: string[]) => void;
	/** Widen a selection of the whole page to every matching row. */
	selectAllMatching?: () => void;
	clearSelection?: () => void;
}

export interface NotificationConfig {
	kind?: "info" | "success" | "error" | "warning";
	message: string;
}

export interface ModalController {
	close: () => void;
	closeAll: () => void;
	/** Surface a message in the still-open modal (e.g. a haltModal effect). */
	halt?: (message: string, level?: NotificationConfig["kind"]) => void;
}

export interface ClientActionContext {
	client: AdminClient;
	user: AuthUser | null;
	params: Record<string, string>;
	navigate: (path: string | number) => void;
	notify: (msg: NotificationConfig) => void;
	t: (key: string) => string;
	form?: FormController;
	table?: TableController;
	row?: Record<string, unknown>;
	modal?: ModalController;
}

export interface ModalConfig<TBuilder = unknown> {
	title: string;
	description?: string;
	body?: (s: TBuilder) => StructureNode;
	size?: ModalSize;
	slideOver?: boolean;
	/** Backend data query: run on open, fed to the body via ModalDataProvider. */
	query?: (ctx: ClientActionContext) => Promise<unknown>;
}

interface ActionConfigBase {
	name: string;
	label?: string;
	color?: ActionColor;
	size?: "sm" | "md" | "lg";
	outlined?: boolean;
	as?: "link" | "button";
	keybinding?: string;
	/**
	 * Whether the handler reads the surrounding form. Explicit `false` skips
	 * the form's pre-flight schema parse (Cancel/close actions must run even
	 * when required fields are empty). Absent = pre-flight when inside a form.
	 */
	consumesForm?: boolean;
	/** Compiled hidden/disabled ConditionFns; evaluated per row (or user) at render. */
	meta?: NodeMeta;
}

interface ActionConfigHandler extends ActionConfigBase {
	handler: (ctx: ClientActionContext) => void | Promise<void>;
	url?: never;
	modal?: never;
}

interface ActionConfigUrl extends ActionConfigBase {
	url: string | ((ctx: ClientActionContext) => string);
	handler?: never;
	modal?: never;
}

interface ActionConfigModal<TBuilder = unknown> extends ActionConfigBase {
	modal: ModalConfig<TBuilder>;
	handler?: never;
	url?: never;
}

export type ActionConfig<TBuilder = unknown> =
	| ActionConfigHandler
	| ActionConfigUrl
	| ActionConfigModal<TBuilder>;

/** A field error on a field the form currently hides (hiddenIf). */
export interface HiddenFieldError {
	name: string;
	label: string;
	message: string;
}

/**
 * A form's client validator: zod-shaped parse (throws `{ issues }`). The
 * built-in schema also names errors that sit on hidden fields.
 */
export interface FormSchema {
	parse: (input: unknown) => unknown;
	hiddenErrors?: (input: unknown, errors: Record<string, string>) => HiddenFieldError[];
}

export interface FormOptions extends Partial<AsyncBlock> {
	query?: (ctx: ClientActionContext) => Promise<unknown>;
	schema?: FormSchema;
	/** Show a confirm dialog when navigating away with unsaved changes. Defaults to true. */
	guardUnsaved?: boolean;
}

export interface PaginatedResponse<TRow = unknown> {
	data: TRow[];
	/** Absent for a simple-paginated table, which sends hasMore instead. */
	total?: number;
	/** Simple pagination only: whether a next page exists. */
	hasMore?: boolean;
	page?: number;
	perPage?: number;
}

export interface TableOptions<TRow = unknown, TBuilder = unknown> extends AsyncBlock {
	query: (ctx: ClientActionContext) => Promise<TRow[] | PaginatedResponse<TRow>>;
	columns: TableColumn<TRow>[];
	rowActions?: (ActionConfig<TBuilder> | StructureNode)[];
	bulkActions?: ActionConfig<TBuilder>[];
	searchable?: string[];
	filters?: StructureNode[];
	filtersIn?: "modal" | "inline" | "aside";
	/** filtersIn === "aside": start with the panel hidden until the toolbar opens it. */
	filtersCollapsed?: boolean;
	/** Predefined filter tabs rendered above the toolbar. */
	tabs?: TableTab[];
	/** Server-provided pagination config. */
	pagination?: TablePaginationOptions;
	/** Server-assigned table name — used to namespace URL query state. */
	name?: string;
	/**
	 * Name of a row action to trigger when the user clicks a row.
	 * Clicks on interactive elements (a, button, input, etc.) are ignored.
	 */
	rowClick?: string;
}

export interface TablePaginationOptions {
	perPage?: number;
	options?: number[];
	/** No total from the server: the footer shows previous/next only. */
	simple?: boolean;
}
