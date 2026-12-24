import type { Nodes } from "mdast";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import remarkParse from "remark-parse";
import { unified } from "unified";
import { visit } from "unist-util-visit";
import { describe, expect, it } from "vitest";
import { remarkFormulas } from "./formulas";

/** Les formules d'un texte ; celles qui s'affichent au centre sont entre crochets. */
function formulas(source: string): string[] {
  const processor = unified().use(remarkParse).use(remarkGfm).use(remarkMath, { singleDollarTextMath: false }).use(remarkFormulas);
  const tree: Nodes = processor.runSync(processor.parse(source), source);
  const found: string[] = [];
  visit(tree, (node) => {
    if (node.type === "math") found.push(`[${node.value}]`);
    if (node.type !== "inlineMath") return;
    const { hProperties } = node.data as { hProperties: { className: string[] } };
    found.push(hProperties.className.includes("math-display") ? `[${node.value.trim()}]` : node.value);
  });
  return found;
}

describe("un dollar seul", () => {
  it.each([
    ["La droite $f(x) = 5x$ passe par zéro.", ["f(x) = 5x"]],
    ["$a$ et $b$, puis $c$.", ["a", "b", "c"]],
    ["Une formule $a +\nb$ sur deux lignes.", ["a +\nb"]],
    ["Coller $x_1$ et $x_2$ *en italique*.", ["x_1", "x_2"]],
    ["Un prix dans la formule : $5\\$ + 3$.", ["5\\$ + 3"]],
    ["> Combien vaut $4 \\times (-5)$ ?", ["4 \\times (-5)"]],
    ["| $x$ | $y$ |\n|---|---|\n| $1$ | $2$ |", ["x", "y", "1", "2"]],
  ])("ouvre une formule : %s", (source, expected) => {
    expect(formulas(source)).toEqual(expected);
  });

  it.each([
    "Un livre à 10 $ et un autre à 20 $.",
    "Entre 10$ et 20$.",
    "Il coûte $20 ou $30.",
    "De $5 à $10, ou $15.",
    "5$ + 3$ = 8$",
    "Un seul $ ne fait rien.",
    "Une formule jamais fermée : $x + 1",
    "Échappé : \\$x\\$.",
    "Dans du code : `$x$`.",
    "```\n$x$\n```",
  ])("reste du texte : %s", (source) => {
    expect(formulas(source)).toEqual([]);
  });

  it("ne prend pas un prix pour le début de la formule qui suit", () => {
    expect(formulas("À 3 $, on a $x = 3$.")).toEqual(["x = 3"]);
    expect(formulas("Pour $20 on a $x$ livres.")).toEqual(["x"]);
  });
});

describe("les autres façons d'écrire une formule", () => {
  it.each([
    ["$$\na + b\n$$", ["[a + b]"]],
    ["$$3 \\times (-2) = -6$$", ["[3 \\times (-2) = -6]"]],
    ["On a donc $$a = b$$ au milieu.", ["[a = b]"]],
    ["> $$a = b$$", ["[a = b]"]],
    ["Soit \\(a + b\\), et \\[\\frac{a}{b}\\]", ["a + b", "[\\frac{a}{b}]"]],
    ["\\[\na = b \\\\\nc = d\n\\]", ["[a = b \\\\\nc = d]"]],
    ["\\(a \\\\) b\\)", ["a \\\\) b"]],
    ["Une parenthèse \\(jamais fermée", []],
    ["Une barre \\\\(x) oblique", []],
  ])("%s", (source, expected) => {
    expect(formulas(source)).toEqual(expected);
  });
});
