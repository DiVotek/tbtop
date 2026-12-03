/**
 * Hosts the dialog of a modal action that sits inside a dropdown menu.
 *
 * A Radix menu item is the React parent of whatever it renders, so a dialog
 * rendered inside the item receives the item's pointer/keyboard handlers and
 * unmounts with the menu: a click in the dialog closes the menu and takes the
 * dialog with it. The menu's trigger button asks the host instead; the host
 * closes the menu and opens the dialog once the menu has let go of focus,
 * rendered next to the menu rather than inside it.
 */
import { type ReactNode, useCallback, useRef, useState } from "react";
import type { ActionOptionsBag } from "./actionBlock.shared";
import type { MenuModalHost } from "./menuModalContext";
import { ActionModal } from "./modalActionBlock";

export interface MenuModal {
	/** Controlled open state for the `DropdownMenu`. */
	menuOpen: boolean;
	setMenuOpen: (open: boolean) => void;
	/** Pass to `DropdownMenuContent`: opens the pending modal once the menu closed. */
	onCloseAutoFocus: (event: Event) => void;
	/** Provide via `MenuModalHostCtx` around the menu items. */
	host: MenuModalHost;
	/** The hosted dialog — render it as a sibling of the `DropdownMenu`. */
	modal: ReactNode;
}

export function useMenuModal(): MenuModal {
	const [menuOpen, setMenuOpen] = useState(false);
	const [active, setActive] = useState<ActionOptionsBag | null>(null);
	const [modalOpen, setModalOpen] = useState(false);
	const pending = useRef<ActionOptionsBag | null>(null);

	const host = useRef<MenuModalHost>({
		open: (opts) => {
			pending.current = opts;
			setMenuOpen(false);
		},
	}).current;

	const onCloseAutoFocus = useCallback((event: Event) => {
		const next = pending.current;
		if (!next) {
			return;
		}
		pending.current = null;
		// Focus goes into the dialog, not back to the menu trigger.
		event.preventDefault();
		setActive(next);
		setModalOpen(true);
	}, []);

	// Kept mounted after close so the dialog's exit animation can run.
	const modal = active ? (
		<ActionModal opts={active} open={modalOpen} onOpenChange={setModalOpen} />
	) : null;

	return { menuOpen, setMenuOpen, onCloseAutoFocus, host, modal };
}
