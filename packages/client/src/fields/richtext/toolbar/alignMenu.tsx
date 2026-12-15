import "../lexicalCore";
import { useLexicalComposerContext } from "@lexical/react/LexicalComposerContext";
import { type ElementFormatType, FORMAT_ELEMENT_COMMAND } from "lexical";
import { AlignCenter, AlignJustify, AlignLeft, AlignRight } from "lucide-react";
import { useTranslation } from "../../../i18n/i18n";
import { Button } from "../../../ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuTrigger,
} from "../../../ui/dropdown-menu";

const ALIGNMENTS = [
	{ format: "left", Icon: AlignLeft, label: "align_left" },
	{ format: "center", Icon: AlignCenter, label: "align_center" },
	{ format: "right", Icon: AlignRight, label: "align_right" },
	{ format: "justify", Icon: AlignJustify, label: "align_justify" },
] as const satisfies ReadonlyArray<{ format: ElementFormatType; Icon: unknown; label: string }>;

/**
 * The toolbar's alignment button: shows the alignment of the block under the
 * caret and sets another. Picking the active one returns the block to the
 * default (start) alignment, which is stored as an empty format.
 */
export function AlignMenu({ align }: { align: ElementFormatType }) {
	const t = useTranslation();
	const [editor] = useLexicalComposerContext();
	const current = ALIGNMENTS.find((a) => a.format === align);
	const Icon = current?.Icon ?? AlignLeft;

	return (
		<DropdownMenu>
			<DropdownMenuTrigger asChild>
				<Button
					type="button"
					variant="ghost"
					size="icon"
					title={t("field.richtext.align")}
					aria-label={t("field.richtext.align")}
					data-active={current ? "" : undefined}
					data-testid="richtext-align-menu"
					className="text-muted-foreground [&_svg]:size-[18px] data-[active]:bg-muted data-[active]:text-foreground"
				>
					<Icon />
				</Button>
			</DropdownMenuTrigger>
			<DropdownMenuContent align="start">
				{ALIGNMENTS.map(({ format, Icon: ItemIcon, label }) => (
					<DropdownMenuItem
						key={format}
						aria-checked={align === format}
						data-active={align === format ? "" : undefined}
						className="data-[active]:bg-muted"
						onSelect={() =>
							editor.dispatchCommand(
								FORMAT_ELEMENT_COMMAND,
								align === format ? "" : format,
							)
						}
					>
						<ItemIcon />
						{t(`field.richtext.${label}`)}
					</DropdownMenuItem>
				))}
			</DropdownMenuContent>
		</DropdownMenu>
	);
}
