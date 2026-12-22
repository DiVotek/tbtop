import { Node } from "../../dsl";
import { trans } from "../../i18n";
import type { PageDef } from "../page";

/**
 * The package's media library page at `media-library`, in the Content nav
 * group (MediaLibraryPage): a `mediaLibrary` node the client renders over the
 * panel's media API. It needs `createAdmin({ media })`.
 */
export function mediaLibraryPage(): PageDef<"media-library"> {
	return {
		path: "media-library",
		title: () => trans("media.library.title"),
		nav: { label: () => trans("media.library.title"), group: "Content", order: 10 },
		view: () => new Node("mediaLibrary"),
	};
}
