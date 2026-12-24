import type { Root } from "mdast";
import type { Plugin } from "unified";
import { SKIP, visit } from "unist-util-visit";

const MARKER = /^\[!question\][ \t]*\n?/i;

/**
 * Le bloc `> [!question]` du tuteur devient un `aside`, qu'aucun autre Markdown ne produit : la page y reconnaît ce qu'il
 * demande. Encore vide, il ne se montre pas.
 */
export const remarkQuestion: Plugin<[], Root> = () => (tree) => {
  visit(tree, "blockquote", (quote, index, parent) => {
    const paragraph = quote.children[0];
    const text = paragraph?.type === "paragraph" ? paragraph.children[0] : undefined;
    if (paragraph?.type !== "paragraph" || text?.type !== "text" || !MARKER.test(text.value)) return;
    text.value = text.value.replace(MARKER, "");
    if (!text.value) paragraph.children.shift();
    if (paragraph.children.length === 0) quote.children.shift();
    quote.data = { hName: "aside" };
    if (quote.children.length > 0 || !parent || index === undefined) return;
    parent.children.splice(index, 1);
    return [SKIP, index];
  });
};
