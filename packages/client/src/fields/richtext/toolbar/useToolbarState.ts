import "../lexicalCore";
import { $isCodeNode } from "@lexical/code";
import { $isLinkNode } from "@lexical/link";
import { $isListNode, ListNode } from "@lexical/list";
import { $isHeadingNode } from "@lexical/rich-text";
import { $isTableCellNode } from "@lexical/table";
import { $findMatchingParent, $getNearestNodeOfType } from "@lexical/utils";
import type { ElementFormatType, LexicalEditor, LexicalNode } from "lexical";
import { $getSelection, $isElementNode, $isRangeSelection } from "lexical";
import { useCallback, useEffect, useState } from "react";

export interface ToolbarState {
	isBold: boolean;
	isItalic: boolean;
	isUnderline: boolean;
	isStrikethrough: boolean;
	isLink: boolean;
	blockType: string;
	/** The alignment of the block under the caret; "" is the default (start). */
	align: ElementFormatType;
	/** The caret sits in a table cell. */
	inTable: boolean;
}

const INITIAL_TOOLBAR_STATE: ToolbarState = {
	isBold: false,
	isItalic: false,
	isUnderline: false,
	isStrikethrough: false,
	isLink: false,
	blockType: "paragraph",
	align: "",
	inTable: false,
};

/** The block FORMAT_ELEMENT_COMMAND aligns: the nearest non-inline element. */
function $alignOf(node: LexicalNode): ElementFormatType {
	const block = $findMatchingParent(node, (n) => $isElementNode(n) && !n.isInline());
	return $isElementNode(block) ? block.getFormatType() : "";
}

function listTag(list: ListNode): string {
	return list.getListType() === "number" ? "ol" : "ul";
}

/** The block-type select's value for the top-level block under the caret. */
function $blockTypeOf(anchorNode: LexicalNode): string {
	const element =
		anchorNode.getKey() === "root" ? anchorNode : anchorNode.getTopLevelElementOrThrow();
	if ($isHeadingNode(element)) {
		return element.getTag();
	}
	if ($isListNode(element)) {
		return listTag(element);
	}
	if ($isCodeNode(element)) {
		return "code";
	}
	const parentList = $getNearestNodeOfType(anchorNode, ListNode);
	return parentList ? listTag(parentList) : element.getType();
}

// Extracted from the toolbar component: derives active/pressed button state
// from the current Lexical selection on every editor update.
export function useToolbarState(editor: LexicalEditor): ToolbarState {
	const [state, setState] = useState<ToolbarState>(INITIAL_TOOLBAR_STATE);

	const updateToolbar = useCallback(() => {
		const selection = $getSelection();
		if (!$isRangeSelection(selection)) {
			setState(INITIAL_TOOLBAR_STATE);
			return;
		}

		const anchorNode = selection.anchor.getNode();
		const parent = anchorNode.getParent();
		setState({
			isBold: selection.hasFormat("bold"),
			isItalic: selection.hasFormat("italic"),
			isUnderline: selection.hasFormat("underline"),
			isStrikethrough: selection.hasFormat("strikethrough"),
			isLink: $isLinkNode(parent) || $isLinkNode(anchorNode),
			blockType: $blockTypeOf(anchorNode),
			align: $alignOf(anchorNode),
			inTable: $findMatchingParent(anchorNode, $isTableCellNode) !== null,
		});
	}, []);

	useEffect(() => {
		editor.getEditorState().read(() => updateToolbar());

		return editor.registerUpdateListener(({ editorState }) => {
			editorState.read(() => updateToolbar());
		});
	}, [editor, updateToolbar]);

	return state;
}
