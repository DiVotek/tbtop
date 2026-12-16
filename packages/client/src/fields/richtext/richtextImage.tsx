import "./lexicalCore";
import { useLexicalComposerContext } from "@lexical/react/LexicalComposerContext";
import { useLexicalEditable } from "@lexical/react/useLexicalEditable";
import { useLexicalNodeSelection } from "@lexical/react/useLexicalNodeSelection";
import { $getNodeByKey, type NodeKey } from "lexical";
import { X } from "lucide-react";
import type { MouseEvent } from "react";
import { useTranslation } from "../../i18n/i18n";
import { cn } from "../../lib/cn";
import { Button } from "../../ui/button";
import { useImagesController } from "./imagesContext";

interface RichtextImageProps {
	nodeKey: NodeKey;
	src: string;
	alt: string;
}

/** A picture in the editor; selected, it offers its alt text and removal. */
export function RichtextImage({ nodeKey, src, alt }: RichtextImageProps) {
	const t = useTranslation();
	const [editor] = useLexicalComposerContext();
	const editable = useLexicalEditable();
	const [isSelected, setSelected, clearSelection] = useLexicalNodeSelection(nodeKey);
	const ctrl = useImagesController();
	const interactive = editable && ctrl !== null && !ctrl.disabled;

	const onClick = () => {
		if (!interactive) {
			return;
		}
		clearSelection();
		setSelected(true);
	};
	const onAlt = (e: MouseEvent) => {
		e.stopPropagation();
		ctrl?.requestAlt(nodeKey);
	};
	const onRemove = (e: MouseEvent) => {
		e.stopPropagation();
		editor.update(() => $getNodeByKey(nodeKey)?.remove());
	};

	return (
		<figure
			className={cn(
				"group relative my-2 inline-block max-w-full rounded-surface",
				isSelected && interactive && "ring-2 ring-ring/50",
			)}
			data-testid="richtext-image"
			onClick={onClick}
		>
			<img src={src} alt={alt} className="block h-auto max-h-96 max-w-full rounded-surface" />
			{interactive && (
				<div
					className={cn(
						"absolute top-2 right-2 flex gap-1",
						!isSelected && "opacity-0 group-hover:opacity-100",
					)}
				>
					<Button
						type="button"
						variant="secondary"
						size="sm"
						onClick={onAlt}
						data-testid="richtext-image-alt"
					>
						{t("field.richtext.image_alt")}
					</Button>
					<Button
						type="button"
						variant="secondary"
						size="sm"
						onClick={onRemove}
						aria-label={t("field.richtext.image_remove")}
						data-testid="richtext-image-remove"
					>
						<X />
					</Button>
				</div>
			)}
		</figure>
	);
}
