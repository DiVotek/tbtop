import "./lexicalCore";
import { type ElementTransformer, TRANSFORMERS, type Transformer } from "@lexical/markdown";
import {
	$createHorizontalRuleNode,
	$isHorizontalRuleNode,
	HorizontalRuleNode,
} from "@lexical/react/LexicalHorizontalRuleNode";

/** `---`, `***` or `___` on an empty line becomes a divider, as in Markdown. */
export const HORIZONTAL_RULE: ElementTransformer = {
	dependencies: [HorizontalRuleNode],
	export: (node) => ($isHorizontalRuleNode(node) ? "***" : null),
	regExp: /^(---|\*\*\*|___)\s?$/,
	// oxlint-disable-next-line max-params -- Lexical's ElementTransformer.replace signature
	replace: (parentNode, _children, _match, isImport) => {
		const line = $createHorizontalRuleNode();
		// Typed at the end of the document, keep the empty paragraph to type into next.
		if (isImport || parentNode.getNextSibling() !== null) {
			parentNode.replace(line);
		} else {
			parentNode.insertBefore(line);
		}
		line.selectNext();
	},
	type: "element",
};

/** The editor's Markdown shortcuts: Lexical's set plus the divider. */
export const RICHTEXT_TRANSFORMERS: Transformer[] = [HORIZONTAL_RULE, ...TRANSFORMERS];
