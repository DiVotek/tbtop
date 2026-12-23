import { ChevronDownIcon, ChevronRightIcon } from "lucide-react";
import type { ReactNode } from "react";
import { type IconDef, NodeIcon } from "../ui/node-icon";

interface SectionHeaderProps {
	title?: string;
	description?: string;
	icon?: IconDef;
	/** Already-rendered header-row actions (options.actions). */
	actions?: ReactNode;
	collapsible?: boolean;
	open: boolean;
	onToggle: () => void;
	variant?: "card" | "plain";
}

const VARIANT_HEADING_CLASS = {
	card: "text-sm font-semibold",
	plain: "text-sm font-semibold uppercase tracking-wide text-muted-foreground",
} as const;

/** Section title/description/icon row, optionally a chevron-toggle button and right-aligned actions. */
export function SectionHeader({
	title,
	description,
	icon,
	actions,
	collapsible,
	open,
	onToggle,
	variant,
}: SectionHeaderProps) {
	if (!title && !description && !icon && actions === undefined) {
		return null;
	}
	const Heading = variant === undefined ? "h2" : "h3";
	const headingClass =
		variant === undefined ? "text-lg font-semibold" : VARIANT_HEADING_CLASS[variant];
	const heading = (
		<div className="flex items-center gap-2">
			{icon?.position !== "right" && <NodeIcon icon={icon} />}
			{title && <Heading className={headingClass}>{title}</Heading>}
			{icon?.position === "right" && <NodeIcon icon={icon} />}
		</div>
	);
	const titleRow = collapsible ? (
		<button
			type="button"
			className="flex items-center justify-between gap-2 text-left"
			onClick={onToggle}
			aria-expanded={open}
			data-testid="section-toggle"
		>
			{heading}
			{open ? (
				<ChevronDownIcon className="size-4 shrink-0" />
			) : (
				<ChevronRightIcon className="size-4 shrink-0" />
			)}
		</button>
	) : (
		heading
	);
	return (
		<div className="flex flex-col gap-1">
			{actions !== undefined ? (
				<div className="flex flex-wrap items-center justify-between gap-2">
					{titleRow}
					<div
						className="flex flex-wrap items-center gap-2"
						data-testid="section-actions"
					>
						{actions}
					</div>
				</div>
			) : (
				titleRow
			)}
			{description && <p className="text-sm text-muted-foreground">{description}</p>}
		</div>
	);
}
