import "./lexicalCore";
import { useLexicalComposerContext } from "@lexical/react/LexicalComposerContext";
import { DRAG_DROP_PASTE } from "@lexical/rich-text";
import { $getNodeByKey, COMMAND_PRIORITY_LOW, type NodeKey } from "lexical";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { useTranslation } from "../../i18n/i18n";
import { extractMessage, isImageMime, uploadMediaItem } from "../../media/mediaApiHelpers";
import { MediaPickerModal } from "../../media/mediaPickerField";
import type { MediaItem } from "../../media/types";
import { useMediaClient } from "../../media/useMediaApi";
import { $captureInsertTarget, $insertEmbedAt, type InsertTarget } from "./embedInsert";
import { ImageAltDialog } from "./imageAltDialog";
import { $createImageNode, $isImageNode } from "./imageNode";
import { type ImagesController, ImagesCtx } from "./imagesContext";

const IMAGE_ACCEPT = ["image/*"];

interface ImagesPluginProps {
	enabled: boolean;
	disabled: boolean;
	children: ReactNode;
}

/** Images on: the picker, the alt dialog and drop/paste uploads; off, the children alone. */
export function ImagesPlugin({ enabled, disabled, children }: ImagesPluginProps) {
	if (!enabled) {
		return <>{children}</>;
	}
	return <ActiveImages disabled={disabled}>{children}</ActiveImages>;
}

function $insertImage(target: InsertTarget, item: MediaItem): void {
	const mediaId = Number(item.id);
	if (!Number.isInteger(mediaId) || mediaId < 1) {
		return;
	}
	$insertEmbedAt(target, $createImageNode({ mediaId, src: item.url, alt: item.alt ?? "" }));
}

function ActiveImages({ disabled, children }: { disabled: boolean; children: ReactNode }) {
	const t = useTranslation();
	// Media paths live under the admin API base, as the library's own uploads do.
	const client = useMediaClient();
	const [editor] = useLexicalComposerContext();
	const [picking, setPicking] = useState<InsertTarget | undefined>(undefined);
	const [altFor, setAltFor] = useState<{ key: NodeKey; alt: string } | null>(null);
	const [uploading, setUploading] = useState(0);
	const mounted = useRef(true);
	useEffect(
		() => () => {
			mounted.current = false;
		},
		[],
	);

	// Uploads a file, inserts it at target; returns the caret after it.
	const uploadOne = useCallback(
		async (file: File, target: InsertTarget): Promise<InsertTarget> => {
			try {
				const item = await uploadMediaItem(client, { file, folderId: null });
				let next = target;
				editor.update(
					() => {
						$insertImage(target, item);
						next = $captureInsertTarget();
					},
					{ discrete: true },
				);
				return next;
			} catch (err) {
				toast.error(`${t("field.richtext.image_upload_failed")}: ${extractMessage(err)}`);
				return target;
			} finally {
				if (mounted.current) {
					setUploading((n) => n - 1);
				}
			}
		},
		[client, editor, t],
	);

	const upload = useCallback(
		async (files: File[], target: InsertTarget) => {
			setUploading((n) => n + files.length);
			// One after another, so the pictures land in the order they were dropped.
			let at = target;
			for (const file of files) {
				at = await uploadOne(file, at);
			}
		},
		[uploadOne],
	);

	useEffect(
		() =>
			editor.registerCommand(
				DRAG_DROP_PASTE,
				(files) => {
					const images = files.filter((file) => isImageMime(file.type));
					if (disabled || images.length === 0) {
						return false;
					}
					void upload(images, $captureInsertTarget());
					return true;
				},
				COMMAND_PRIORITY_LOW,
			),
		[editor, disabled, upload],
	);

	const requestPick = useCallback(() => {
		setPicking(editor.getEditorState().read($captureInsertTarget));
	}, [editor]);

	const requestAlt = useCallback(
		(key: NodeKey) => {
			const alt = editor.getEditorState().read(() => {
				const node = $getNodeByKey(key);
				return $isImageNode(node) ? node.getAlt() : null;
			});
			if (alt !== null) {
				setAltFor({ key, alt });
			}
		},
		[editor],
	);

	const ctrl = useMemo<ImagesController>(
		() => ({ disabled, requestPick, requestAlt }),
		[disabled, requestPick, requestAlt],
	);

	const refocus = () =>
		setTimeout(() => editor.getRootElement()?.focus({ preventScroll: true }), 0);

	return (
		<ImagesCtx.Provider value={ctrl}>
			{children}
			{uploading > 0 && (
				<div
					className="px-3 pb-2 text-muted-foreground text-xs"
					data-testid="richtext-image-uploading"
				>
					{t("field.richtext.image_uploading")}
				</div>
			)}
			<MediaPickerModal
				open={picking !== undefined}
				multiple={false}
				accept={IMAGE_ACCEPT}
				initialItems={[]}
				onClose={() => {
					setPicking(undefined);
					refocus();
				}}
				onSelect={(item) => {
					const target = picking ?? null;
					setPicking(undefined);
					if (isImageMime(item.mime)) {
						editor.update(() => $insertImage(target, item));
					}
					refocus();
				}}
				onConfirm={() => setPicking(undefined)}
			/>
			<ImageAltDialog
				request={altFor}
				onApply={(key, alt) => {
					editor.update(() => {
						const node = $getNodeByKey(key);
						if ($isImageNode(node)) {
							node.setAlt(alt);
						}
					});
				}}
				onClose={() => {
					setAltFor(null);
					refocus();
				}}
			/>
		</ImagesCtx.Provider>
	);
}
