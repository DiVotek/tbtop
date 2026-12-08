import type { NodeKey } from "lexical";
import { createContext, useContext } from "react";

/** What a richtext with images() offers its toolbar, slash menu and pictures. */
export interface ImagesController {
	disabled: boolean;
	/** Opens the media library picker; the chosen image goes where the caret was. */
	requestPick: () => void;
	/** Opens the alt text dialog for one picture. */
	requestAlt: (nodeKey: NodeKey) => void;
}

export const ImagesCtx = createContext<ImagesController | null>(null);

/** Null outside an editor whose field allows images (views, plain fields). */
export function useImagesController(): ImagesController | null {
	return useContext(ImagesCtx);
}
