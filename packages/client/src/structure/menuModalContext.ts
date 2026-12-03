import { createContext, useContext } from "react";
import type { ActionOptionsBag } from "./actionBlock.shared";

/** Lets a modal action inside a dropdown menu open its dialog outside the menu. */
export interface MenuModalHost {
	/** Close the menu, then open this action's modal outside it. */
	open(opts: ActionOptionsBag): void;
}

export const MenuModalHostCtx = createContext<MenuModalHost | null>(null);

/** The host of the enclosing dropdown menu; null outside one. */
export function useMenuModalHost(): MenuModalHost | null {
	return useContext(MenuModalHostCtx);
}
