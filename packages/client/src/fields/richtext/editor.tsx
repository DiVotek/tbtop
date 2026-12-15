import "./lexicalCore";
import { LexicalComposer } from "@lexical/react/LexicalComposer";
import { ContentEditable } from "@lexical/react/LexicalContentEditable";
import { LexicalErrorBoundary } from "@lexical/react/LexicalErrorBoundary";
import { HistoryPlugin } from "@lexical/react/LexicalHistoryPlugin";
import { HorizontalRulePlugin } from "@lexical/react/LexicalHorizontalRulePlugin";
import { LinkPlugin } from "@lexical/react/LexicalLinkPlugin";
import { ListPlugin } from "@lexical/react/LexicalListPlugin";
import { MarkdownShortcutPlugin } from "@lexical/react/LexicalMarkdownShortcutPlugin";
import { RichTextPlugin } from "@lexical/react/LexicalRichTextPlugin";
import { TablePlugin } from "@lexical/react/LexicalTablePlugin";
import type { SerializedEditorState } from "lexical";
import { useMemo, useRef } from "react";
import { useTranslation } from "../../i18n/i18n";
import { RichtextAutoLinkPlugin } from "./autoLink";
import { EditorValuePlugin } from "./editorValuePlugin";
import type { EmbedDef } from "./embedContext";
import { EmbedsPlugin } from "./embedsPlugin";
import { ImagesPlugin } from "./imagesPlugin";
import { RICHTEXT_TRANSFORMERS } from "./markdownTransformers";
import { RICHTEXT_NODES, RICHTEXT_THEME } from "./richtextConfig";
import { resolveInitialEditorState } from "./richtextInitialState";
import { SlashMenuPlugin } from "./slashMenuPlugin";
import { Toolbar } from "./toolbar";

interface RichtextEditorProps {
	value: SerializedEditorState | string | null;
	placeholder?: string;
	disabled?: boolean;
	embeds?: EmbedDef[];
	/** Pictures from the media library: toolbar, slash menu, drop and paste. */
	images?: boolean;
	/** A11y wiring for the contenteditable: a `<label for>` can't name it, so it is labelled by id. */
	a11y?: EditorA11y;
	onChange: (state: SerializedEditorState | null) => void;
}

export interface EditorA11y {
	id?: string;
	labelledBy?: string;
	describedBy?: string;
	invalid?: boolean;
}

const NO_EMBEDS: EmbedDef[] = [];

export function RichtextEditor({
	value,
	placeholder,
	disabled,
	embeds = NO_EMBEDS,
	images = false,
	a11y,
	onChange,
}: RichtextEditorProps) {
	const t = useTranslation();
	const mountState = useRef(value);

	const initialConfig = useMemo(
		() => ({
			namespace: "TabletopRichtextEditor",
			editable: !disabled,
			nodes: RICHTEXT_NODES,
			theme: RICHTEXT_THEME,
			editorState: resolveInitialEditorState(mountState.current),
			onError: (error: Error) => {
				console.error("Lexical error:", error);
			},
		}),
		[disabled],
	);

	return (
		<LexicalComposer initialConfig={initialConfig}>
			<EmbedsPlugin defs={embeds} disabled={disabled === true}>
				<ImagesPlugin enabled={images} disabled={disabled === true}>
					{/* `cn-textarea` gives the frame the preset's field fill and border (e.g. the
				    dark-mode `bg-input/30` every other input has); p-0 drops its padding. */}
					<div className="cn-textarea relative rounded-surface p-0 transition-[color,box-shadow] focus-within:border-ring focus-within:ring-2 focus-within:ring-ring/50">
						<Toolbar />
						<div className="relative">
							<RichTextPlugin
								contentEditable={
									<ContentEditable
										id={a11y?.id}
										ariaLabelledBy={a11y?.labelledBy}
										ariaDescribedBy={a11y?.describedBy}
										ariaInvalid={a11y?.invalid || undefined}
									/>
								}
								placeholder={
									<div className="tabletop-editor-placeholder">
										{placeholder ?? t("field.richtext.placeholder")}
									</div>
								}
								ErrorBoundary={LexicalErrorBoundary}
							/>
						</div>
						<HistoryPlugin />
						<ListPlugin />
						<LinkPlugin />
						<TablePlugin
							hasCellMerge={false}
							hasCellBackgroundColor={false}
							hasHorizontalScroll
						/>
						<HorizontalRulePlugin />
						<RichtextAutoLinkPlugin />
						<MarkdownShortcutPlugin transformers={RICHTEXT_TRANSFORMERS} />
						<EditorValuePlugin value={value} onChange={onChange} />
						<SlashMenuPlugin />
					</div>
				</ImagesPlugin>
			</EmbedsPlugin>
		</LexicalComposer>
	);
}
