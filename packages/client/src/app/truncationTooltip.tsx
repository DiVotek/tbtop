import { type ReactElement, type RefObject, useState } from "react";
import { Tooltip, TooltipContent, TooltipTrigger } from "../ui/tooltip";

/**
 * A tooltip with the full label, shown only while `labelRef`'s text is cut
 * off by `truncate`. Truncation is measured when the tooltip is about to open
 * (hover after the usual delay, or keyboard focus), so a resized sidebar or a
 * badge that grew is taken into account. `children` is the trigger element.
 */
export function TruncationTooltip({
	labelRef,
	label,
	children,
}: {
	labelRef: RefObject<HTMLElement | null>;
	label: string;
	children: ReactElement;
}) {
	const [open, setOpen] = useState(false);
	return (
		<Tooltip
			open={open}
			onOpenChange={(next) => setOpen(next && isTruncated(labelRef.current))}
		>
			<TooltipTrigger asChild>{children}</TooltipTrigger>
			<TooltipContent side="right">{label}</TooltipContent>
		</Tooltip>
	);
}

export function isTruncated(element: HTMLElement | null): boolean {
	return (
		element !== null && element.textContent !== "" && element.scrollWidth > element.clientWidth
	);
}
