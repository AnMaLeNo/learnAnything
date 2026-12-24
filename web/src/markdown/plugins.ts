import "katex/dist/katex.min.css";
import rehypeKatex from "rehype-katex";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import type { PluggableList } from "unified";
import { rehypeCompose } from "./compose";
import { remarkFormulas } from "./formulas";
import type { Lexicon } from "./lexicon";
import { remarkLines } from "./lines";
import { remarkQuestion } from "./question";

/** Comment se lit le Markdown du tuteur. */
export const REMARK: PluggableList = [
  // Un seul « ~ » veut dire « environ », pas « barré ».
  [remarkGfm, { singleTilde: false }],
  [remarkMath, { singleDollarTextMath: false }],
  remarkFormulas,
  remarkQuestion,
  remarkLines,
];

/** Une formule que KaTeX ne sait pas lire se montre telle qu'elle est écrite, sans rouge : personne n'y peut rien. */
export const INLINE: PluggableList = [[rehypeKatex, { strict: "ignore", errorColor: "currentColor" }]];

/** Comment il s'affiche. `except` : la notion dont c'est la fiche. */
export const rehypeFor = (lexicon: Lexicon, except?: number): PluggableList => [[rehypeCompose, { lexicon, except }], ...INLINE];
