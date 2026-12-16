import "./lexicalCore";
import { CodeHighlightNode, CodeNode } from "@lexical/code";
import { AutoLinkNode, LinkNode } from "@lexical/link";
import { ListItemNode, ListNode } from "@lexical/list";
import { HorizontalRuleNode } from "@lexical/react/LexicalHorizontalRuleNode";
import { HeadingNode, QuoteNode } from "@lexical/rich-text";
import { TableCellNode, TableNode, TableRowNode } from "@lexical/table";
import type { Klass, LexicalNode } from "lexical";
import { EmbedNode } from "./embedNode";
import { ImageNode } from "./imageNode";

// Shared node set + theme for both the editor (form) and the read-only view.
// Keeping one list avoids the editor and view drifting on which nodes they
// know how to serialize/render.

export const RICHTEXT_NODES: Array<Klass<LexicalNode>> = [
	HeadingNode,
	QuoteNode,
	ListNode,
	ListItemNode,
	CodeNode,
	CodeHighlightNode,
	LinkNode,
	AutoLinkNode,
	TableNode,
	TableRowNode,
	TableCellNode,
	HorizontalRuleNode,
	// Always registered: a stored embed of any kind must load, not throw.
	EmbedNode,
	// Always registered too: a stored image loads where inserting is off.
	ImageNode,
];

export const RICHTEXT_THEME = {
	root: "tabletop-editor",
	paragraph: "",
	heading: { h1: "", h2: "", h3: "" },
	list: { ul: "", ol: "", listitem: "" },
	quote: "",
	// CodeNode renders a bare `<code>`; only these theme classes distinguish a
	// code block from inline code formatting (data-language is set solely by
	// the markdown ``` shortcut, so it cannot be the discriminator).
	code: "tabletop-editor-code",
	link: "",
	// Lexical wraps a table in a scroll container when horizontal scroll is on.
	table: "tabletop-editor-table",
	tableScrollableWrapper: "tabletop-editor-table-scroll",
	tableCell: "tabletop-editor-table-cell",
	tableCellHeader: "tabletop-editor-table-cell-header",
	tableSelection: "tabletop-editor-table-selection",
	tableCellSelected: "tabletop-editor-table-cell-selected",
	hr: "tabletop-editor-hr",
	hrSelected: "tabletop-editor-hr-selected",
	text: {
		bold: "font-bold",
		italic: "italic",
		underline: "underline",
		strikethrough: "line-through",
		code: "tabletop-editor-code-inline",
	},
};
