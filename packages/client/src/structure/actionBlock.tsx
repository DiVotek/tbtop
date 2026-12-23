import { Link } from "@inertiajs/react";
import { Loader2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { isTabletopError } from "../data/envelope";
import { fieldErrorsFromZodIssues, liftNestedErrors } from "../inertia/fieldErrors";
import { isExternalUrl } from "../lib/externalUrl";
import { Button } from "../ui/button";
import {
	ActionLabel,
	type ActionOptionsBag,
	type ActionRenderProps,
	actionButtonSize,
	actionKey,
	actionTriggerClass,
	actionVariant,
	MaybeTooltip,
} from "./actionBlock.shared";
import { useClientActionContext } from "./actionContext";
import { useNearestFormHandle } from "./formContext";
import type { FormControllerInternal } from "./formController";
import { lookupForm } from "./formRegistry";
import { parseKeybinding, registerKeybinding } from "./keybinding";
import { ModalActionBlock } from "./modalActionBlock";
import { useNearestRow } from "./rowContext";
import { useNearestTriggerVariant } from "./triggerVariantContext";
import type { ClientActionContext } from "./types";
import { validationToastMessage } from "./validationToast";

type ActionOptions = ActionOptionsBag;

export function ActionBlock(props: ActionRenderProps) {
	const opts = props.options;
	if (opts.modal) {
		return <ModalActionBlock options={opts} disabled={props.disabled} />;
	}
	return <PlainActionBlock options={opts} disabled={props.disabled} />;
}

function PlainActionBlock({
	options: opts,
	disabled = false,
}: {
	options: ActionOptionsBag;
	disabled?: boolean;
}) {
	const ctx = useClientActionContext();
	const formHandle = useNearestFormHandle();
	const row = useNearestRow();
	const [pending, setPending] = useState(false);
	const plain = useNearestTriggerVariant() === "plain";
	const variant = plain ? "plain" : actionVariant(opts);
	const buttonSize = plain ? "full" : actionButtonSize(opts);
	const triggerClass = actionTriggerClass(opts, plain);
	const buttonRef = useRef<HTMLButtonElement | null>(null);

	useEffect(() => {
		if (!opts.keybinding) {
			return;
		}
		const spec = parseKeybinding(opts.keybinding);
		if (!spec) {
			return;
		}
		return registerKeybinding(spec, () => buttonRef.current?.click());
	}, [opts.keybinding]);

	if (opts.url !== undefined && opts.handler === undefined) {
		const rawHref = typeof opts.url === "function" ? opts.url(ctx) : opts.url;
		const interpolated = interpolateTemplate(rawHref, row, actionKey(opts));
		if (interpolated === null) {
			return null;
		}
		if (disabled) {
			return (
				<MaybeTooltip tooltip={opts.tooltip} disabled>
					<Button
						type="button"
						ref={buttonRef}
						variant={variant}
						size={buttonSize}
						className={triggerClass}
						disabled
						data-testid={`action-${actionKey(opts)}`}
					>
						<ActionLabel opts={opts} />
					</Button>
				</MaybeTooltip>
			);
		}
		return (
			<MaybeTooltip tooltip={opts.tooltip}>
				<Button
					asChild
					ref={buttonRef}
					variant={variant}
					size={buttonSize}
					className={triggerClass}
					data-testid={`action-${actionKey(opts)}`}
				>
					{isExternalUrl(interpolated) || opts.newTab ? (
						<a
							href={interpolated}
							{...(opts.newTab
								? { target: "_blank", rel: "noopener noreferrer" }
								: {})}
						>
							<ActionLabel opts={opts} />
						</a>
					) : (
						<Link href={interpolated}>
							<ActionLabel opts={opts} />
						</Link>
					)}
				</Button>
			</MaybeTooltip>
		);
	}

	const onClick = async () => {
		if (!opts.handler) {
			return;
		}
		setPending(true);
		// submit(name) outside that form: gate on, read from and show errors in the target.
		const target = opts.targetForm ? (lookupForm(opts.targetForm)?.handle ?? null) : formHandle;
		try {
			await runHandlerWithValidation({
				handler: opts.handler,
				ctx: opts.targetForm && target ? { ...ctx, form: target } : ctx,
				formHandle: target,
				// Explicit false = the handler never reads the form (Cancel, close,
				// row actions) — it must run even when required fields are empty.
				preflight: opts.consumesForm !== false,
			});
		} finally {
			setPending(false);
		}
	};

	return (
		<MaybeTooltip tooltip={opts.tooltip} disabled={pending || disabled}>
			<Button
				type={opts.isSubmit ? "submit" : "button"}
				ref={buttonRef}
				variant={variant}
				size={buttonSize}
				className={triggerClass}
				disabled={pending || disabled}
				onClick={onClick}
				data-testid={`action-${actionKey(opts)}`}
			>
				{pending && opts.pendingIndicator && (
					<Loader2 className="animate-spin" aria-hidden />
				)}
				<ActionLabel opts={opts} />
			</Button>
		</MaybeTooltip>
	);
}

interface RunInput {
	handler: NonNullable<ActionOptions["handler"]>;
	ctx: ClientActionContext;
	formHandle: FormControllerInternal | null;
	/** Run the form's pre-flight schema parse before the handler. */
	preflight: boolean;
}

async function runHandlerWithValidation(input: RunInput): Promise<void> {
	try {
		if (
			input.preflight &&
			input.formHandle &&
			!preFlightSchemaParse(input.formHandle, input.ctx)
		) {
			input.formHandle.notifyErrorsApplied();
			return;
		}
		await input.handler(input.ctx);
	} catch (err) {
		if (input.formHandle && tryApplyServerFieldErrors(err, input.formHandle, input.ctx)) {
			input.formHandle.notifyErrorsApplied();
			return;
		}
		reportActionError(err, input.ctx);
	}
}

function reportActionError(err: unknown, ctx: ClientActionContext): void {
	console.error("[action] handler error", err);
	ctx.notify({ kind: "error", message: extractMessage(err, ctx.t("state.error")) });
}

function extractMessage(err: unknown, fallback: string): string {
	// A refusal the data client threw (403, 409…) carries the server's message.
	if (isTabletopError(err) && err.message) {
		return err.message;
	}
	if (err instanceof Error && err.message) {
		return err.message;
	}
	if (typeof err === "string" && err.length > 0) {
		return err;
	}
	return fallback;
}

function preFlightSchemaParse(handle: FormControllerInternal, ctx: ClientActionContext): boolean {
	if (!handle.schema) {
		return true;
	}
	try {
		handle.schema.parse(handle.data);
		return true;
	} catch (err) {
		const fields = fieldErrorsFromZodIssues(err, ctx.t);
		if (!fields || Object.keys(fields).length === 0) {
			throw err;
		}
		applyFieldErrors(fields, handle);
		notifyBlockedSubmit(fields, handle, ctx);
		return false;
	}
}

function tryApplyServerFieldErrors(
	err: unknown,
	handle: FormControllerInternal,
	ctx: ClientActionContext,
): boolean {
	const fields = readFieldErrors(err);
	if (!fields) {
		return false;
	}
	applyFieldErrors(liftNestedErrors(fields), handle);
	notifyBlockedSubmit(fields, handle, ctx);
	return true;
}

/**
 * Field errors alone are easy to miss on a long form, in a modal, or on a
 * field the form hides — a toast goes with the scroll-into-view so a
 * blocked submit is never silent.
 */
function notifyBlockedSubmit(
	fields: Record<string, string>,
	handle: FormControllerInternal,
	ctx: ClientActionContext,
): void {
	const message = validationToastMessage({
		schema: handle.schema,
		data: handle.data,
		fields,
		t: ctx.t,
	});
	ctx.notify({ kind: "error", message });
}

function applyFieldErrors(fields: Record<string, string>, handle: FormControllerInternal): void {
	for (const [name, message] of Object.entries(fields)) {
		handle.setFieldError(name, message);
	}
}

function readFieldErrors(err: unknown): Record<string, string> | null {
	if (!err || typeof err !== "object") {
		return null;
	}
	const obj = err as { fields?: unknown; errors?: unknown };
	const flat = normalizeFieldEntries(obj.fields);
	if (flat) {
		return flat;
	}
	return normalizeFieldEntries(obj.errors);
}

function normalizeFieldEntries(raw: unknown): Record<string, string> | null {
	if (!raw || typeof raw !== "object") {
		return null;
	}
	const entries: Record<string, string> = {};
	for (const [name, value] of Object.entries(raw as Record<string, unknown>)) {
		if (typeof value === "string") {
			entries[name] = value;
		} else if (Array.isArray(value) && typeof value[0] === "string") {
			entries[name] = value[0];
		}
	}
	return Object.keys(entries).length === 0 ? null : entries;
}

// ─── Visit-template interpolation ────────────────────────────────────────────

const PLACEHOLDER_RE = /\{([^}]+)\}/g;

/**
 * Interpolate `{field}` placeholders in a URL template from a row context.
 * Returns the resolved href, or null if interpolation failed (hidden + warned).
 *
 * Rules:
 * - No placeholders → return href unchanged (static visit always works).
 * - Has placeholders + no row context → warn + return null.
 * - Has placeholders + row context, missing key → warn + return null.
 */
function interpolateTemplate(
	href: string,
	row: Record<string, unknown> | null,
	actionName: string,
): string | null {
	const placeholders = [...href.matchAll(PLACEHOLDER_RE)].map((m) => m[1] as string);
	if (placeholders.length === 0) {
		return href;
	}

	if (row === null) {
		if (process.env.NODE_ENV !== "production") {
			console.warn(
				`[tbtop] action "${actionName}": visit template "${href}" has placeholders but no row context — action hidden.`,
			);
		}
		return null;
	}

	let result = href;
	for (const key of placeholders) {
		const val = row[key];
		if (val === undefined || val === null) {
			warnMissingKey(actionName, href, key);
			return null;
		}
		result = result.replace(`{${key}}`, encodeURIComponent(String(val)));
	}
	return result;
}

function warnMissingKey(actionName: string, href: string, key: string): void {
	if (process.env.NODE_ENV !== "production") {
		console.warn(
			`[tbtop] action "${actionName}": visit template "${href}" — key "${key}" not found in row — action hidden.`,
		);
	}
}

export { isExternalUrl };
