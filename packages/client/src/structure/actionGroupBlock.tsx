import { ChevronDownIcon, MoreHorizontalIcon } from "lucide-react";
import { useRef, useState } from "react";
import type { RenderProps } from "../render/blockRegistry";
import { Button } from "../ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "../ui/dropdown-menu";
import { MenuModalOutlet, useMenuModal } from "./menuModal";
import { MenuModalContext } from "./menuModalContext";
import { useNearestRow } from "./rowContext";
import type { StructureNode } from "./structure";

interface ActionGroupOptions {
	label: string;
	/** Render mode: 'dropdown' → Radix DropdownMenu; 'buttons' or absent → flat button list. */
	as?: "buttons" | "dropdown";
}

export function ActionGroupBlock({
	options,
	children,
	renderChild,
}: RenderProps<ActionGroupOptions>) {
	const asMode = options.as ?? "buttons";

	if (asMode === "dropdown") {
		return (
			<ActionGroupDropdown label={options.label} nodes={children} renderChild={renderChild} />
		);
	}

	return <ActionGroupButtons label={options.label} nodes={children} renderChild={renderChild} />;
}

// ─── Dropdown mode (Radix) ────────────────────────────────────────────────────

interface GroupProps {
	label: string;
	nodes: StructureNode[] | undefined;
	renderChild: (node: StructureNode) => React.ReactNode;
}

function ActionGroupDropdown({ label, nodes, renderChild }: GroupProps) {
	const row = useNearestRow();
	const menu = useMenuModal();

	// Inside a table row: icon-only trigger (MoreHorizontal); outside: label + chevron.
	const trigger = row ? (
		<Button
			variant="ghost"
			size="sm"
			className="h-8 w-8 p-0"
			data-testid="action-group-trigger"
			aria-label={label}
		>
			<MoreHorizontalIcon className="size-4" aria-hidden />
		</Button>
	) : (
		// Same height as the action buttons beside it (Button's default size).
		<Button variant="outline" data-testid="action-group-trigger">
			{label}
			<ChevronDownIcon className="ml-1 size-4" />
		</Button>
	);

	return (
		<>
			<DropdownMenu open={menu.menuOpen} onOpenChange={menu.setMenuOpen}>
				<DropdownMenuTrigger asChild>{trigger}</DropdownMenuTrigger>
				<DropdownMenuContent
					align="end"
					data-testid="action-group-menu"
					onCloseAutoFocus={menu.onCloseAutoFocus}
				>
					<MenuModalContext.Provider value={menu.openModal}>
						{nodes?.map((child, i) => (
							// biome-ignore lint/suspicious/noArrayIndexKey: structure nodes are positional
							<DropdownMenuItem key={i} asChild>
								<div className="w-full">{renderChild(child)}</div>
							</DropdownMenuItem>
						))}
					</MenuModalContext.Provider>
				</DropdownMenuContent>
			</DropdownMenu>
			<MenuModalOutlet state={menu} />
		</>
	);
}

// ─── Buttons mode (default, backward-compat) ─────────────────────────────────

function ActionGroupButtons({ label, nodes, renderChild }: GroupProps) {
	const [open, setOpen] = useState(false);
	const containerRef = useRef<HTMLDivElement>(null);

	return (
		<div className="relative inline-block" ref={containerRef}>
			<Button
				variant="outline"
				onClick={() => setOpen((prev) => !prev)}
				data-testid="action-group-trigger"
			>
				{label}
				<ChevronDownIcon className="ml-1 size-4" />
			</Button>
			{open && (
				<div
					className="absolute left-0 top-full z-50 mt-1 min-w-40 rounded-surface border bg-popover p-1 shadow-md"
					data-testid="action-group-menu"
					onPointerDown={(e) => e.stopPropagation()}
				>
					{renderMenuItems(nodes, renderChild, () => setOpen(false))}
				</div>
			)}
		</div>
	);
}

function renderMenuItems(
	nodes: StructureNode[] | undefined,
	renderChild: (node: StructureNode) => React.ReactNode,
	_close: () => void,
): React.ReactNode {
	if (!nodes) {
		return null;
	}
	return nodes.map((child, i) => (
		// biome-ignore lint/suspicious/noArrayIndexKey: structure nodes are positional
		<div key={i} className="px-1 py-0.5">
			{renderChild(child)}
		</div>
	));
}
