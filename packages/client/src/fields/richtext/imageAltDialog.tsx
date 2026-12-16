import type { NodeKey } from "lexical";
import { useEffect, useState } from "react";
import { useTranslation } from "../../i18n/i18n";
import { Button } from "../../ui/button";
import {
	ResponsiveDialog,
	ResponsiveDialogContent,
	ResponsiveDialogFooter,
	ResponsiveDialogHeader,
	ResponsiveDialogTitle,
} from "../../ui/revola";

interface ImageAltDialogProps {
	request: { key: NodeKey; alt: string } | null;
	onApply: (key: NodeKey, alt: string) => void;
	onClose: () => void;
}

/** The alt text of one picture in the text; empty falls back to the media item's own alt. */
export function ImageAltDialog({ request, onApply, onClose }: ImageAltDialogProps) {
	const t = useTranslation();
	const [alt, setAlt] = useState("");

	useEffect(() => {
		setAlt(request?.alt ?? "");
	}, [request]);

	const apply = () => {
		if (request) {
			onApply(request.key, alt.trim());
		}
		onClose();
	};

	return (
		<ResponsiveDialog open={request !== null} onOpenChange={(next) => !next && onClose()}>
			<ResponsiveDialogContent className="flex flex-col gap-4 p-6 sm:max-w-md">
				<ResponsiveDialogHeader>
					<ResponsiveDialogTitle>{t("field.richtext.image_alt")}</ResponsiveDialogTitle>
				</ResponsiveDialogHeader>

				<label className="flex flex-col gap-1.5 text-sm">
					<span className="text-muted-foreground">
						{t("field.richtext.image_alt_hint")}
					</span>
					<input
						autoFocus
						type="text"
						value={alt}
						onChange={(e) => setAlt(e.target.value)}
						onKeyDown={(e) => {
							if (e.key === "Enter") {
								e.preventDefault();
								apply();
							}
						}}
						data-testid="richtext-image-alt-input"
						className="h-9 rounded-surface border bg-background px-3 text-sm outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/50"
					/>
				</label>

				<ResponsiveDialogFooter>
					<Button type="button" onClick={apply} data-testid="richtext-image-alt-apply">
						{t("field.richtext.link_apply")}
					</Button>
				</ResponsiveDialogFooter>
			</ResponsiveDialogContent>
		</ResponsiveDialog>
	);
}
