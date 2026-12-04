import { createContext, useContext } from "react";
import type { ActionOptionsBag } from "./actionBlock.shared";

/**
 * Inside a dropdown menu, a modal action hands its modal to the menu's owner
 * instead of rendering it in the menu item: closing the menu unmounts the
 * item, and a click inside the dialog (a portal) closes the menu.
 */
export const MenuModalContext = createContext<((opts: ActionOptionsBag) => void) | null>(null);

/** The open function of the nearest menu that hosts modals; null outside one. */
export function useMenuModalHost(): ((opts: ActionOptionsBag) => void) | null {
	return useContext(MenuModalContext);
}
