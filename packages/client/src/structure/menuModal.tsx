import { useCallback, useState } from "react";
import type { ActionOptionsBag } from "./actionBlock.shared";
import { MenuModalContext } from "./menuModalContext";
import { ActionModal } from "./modalActionBlock";

/**
 * State for a dropdown menu whose items may open an action's modal. The menu
 * is controlled: opening a modal closes it and keeps focus off its trigger,
 * and the modal renders beside the menu (MenuModalOutlet), so it outlives it.
 */
export function useMenuModal() {
	const [menuOpen, setMenuOpen] = useState(false);
	const [modal, setModal] = useState<ActionOptionsBag | null>(null);
	const [modalOpen, setModalOpen] = useState(false);
	const openModal = useCallback((opts: ActionOptionsBag) => {
		setModal(opts);
		setModalOpen(true);
		setMenuOpen(false);
	}, []);
	// The menu gives focus back to its trigger on close; the dialog takes it.
	const onCloseAutoFocus = useCallback(
		(event: Event) => {
			if (modalOpen) {
				event.preventDefault();
			}
		},
		[modalOpen],
	);

	return { menuOpen, setMenuOpen, openModal, modal, modalOpen, setModalOpen, onCloseAutoFocus };
}

/**
 * The modal a menu item opened, rendered outside the menu. A modal action
 * inside it opens its own modal, not one in a menu around this one.
 */
export function MenuModalOutlet({ state }: { state: ReturnType<typeof useMenuModal> }) {
	if (!state.modal) {
		return null;
	}
	return (
		<MenuModalContext.Provider value={null}>
			<ActionModal
				opts={state.modal}
				open={state.modalOpen}
				onOpenChange={state.setModalOpen}
			/>
		</MenuModalContext.Provider>
	);
}
