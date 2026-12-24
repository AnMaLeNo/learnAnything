import type { PhrasingContent, Root, Text } from "mdast";
import type { Plugin } from "unified";
import { SKIP, visit } from "unist-util-visit";

/** Le seul HTML qu'on lit : dans la case d'un tableau, c'est la seule façon d'aller à la ligne. */
const BREAK = /^<br\s*\/?>$/i;

/** Un retour à la ligne du tuteur en est un : Markdown en ferait un espace, et deux calculs écrits l'un sous l'autre se suivraient. */
export const remarkLines: Plugin<[], Root> = () => (tree) => {
  visit(tree, (node, index, parent) => {
    if (!parent || index === undefined) return;
    if (node.type === "html" && BREAK.test(node.value)) {
      parent.children[index] = { type: "break" };
      return;
    }
    if (node.type !== "text" || !node.value.includes("\n")) return;
    const lines = node.value.split("\n").map((value): Text => ({ type: "text", value }));
    const broken = lines.flatMap((line, i): PhrasingContent[] => (i ? [{ type: "break" }, line] : [line]));
    parent.children.splice(index, 1, ...broken);
    return [SKIP, index + broken.length];
  });
};
