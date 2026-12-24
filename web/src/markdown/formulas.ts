/// <reference types="micromark-extension-math" />
/// <reference types="remark-math" />
/// <reference types="remark-parse" />
import type { Root } from "mdast";
import { asciiDigit, markdownLineEnding, markdownLineEndingOrSpace } from "micromark-util-character";
import type { Code, Construct, Extension, State, TokenizeContext, Tokenizer } from "micromark-util-types";
import type { Plugin } from "unified";
import { visit } from "unist-util-visit";

// remark-math sait lire `$$…$$`. Le reste est ici : un `$` seul n'ouvre une formule que selon la règle de Pandoc, pour que
// « 10 $ et 20 $ » reste du texte, et `\(…\)` et `\[…\]` valent `$…$` et `$$…$$`. Les morceaux reconnus portent les noms de
// remark-math, qui en fait la suite.

const DOLLAR = 36;
const BACKSLASH = 92;
/** `(` et `[`, avec ce qui les ferme. */
const CLOSERS = new Map<Code, Code>([
  [40, 41],
  [91, 93],
]);

/** Un second `$` d'affilée n'ouvre rien : c'est la fin d'un `$$` qu'on n'a pas su fermer. */
function previous(this: TokenizeContext, code: Code): boolean {
  return code !== DOLLAR || this.events.at(-1)?.[1].type === "characterEscape";
}

/**
 * `$…$` : pas d'espace juste après le premier, ni juste avant le second, ni de chiffre juste après. Le premier `$` venu ferme,
 * ou rien ne s'ouvrait.
 */
const tokenizeDollars: Tokenizer = (effects, ok, nok) => {
  let last: Code = null;

  const start: State = (code) => {
    effects.enter("mathText");
    effects.enter("mathTextSequence");
    effects.consume(code);
    effects.exit("mathTextSequence");
    return open;
  };
  const open: State = (code) => (code === DOLLAR || markdownLineEndingOrSpace(code) ? nok(code) : between(code));
  const between: State = (code) => {
    if (code === null) return nok(code);
    if (code === DOLLAR) {
      if (markdownLineEndingOrSpace(last)) return nok(code);
      effects.enter("mathTextSequence");
      effects.consume(code);
      effects.exit("mathTextSequence");
      effects.exit("mathText");
      return after;
    }
    if (markdownLineEnding(code)) return lineEnding(code);
    effects.enter("mathTextData");
    return data(code);
  };
  const lineEnding: State = (code) => {
    effects.enter("lineEnding");
    effects.consume(code);
    effects.exit("lineEnding");
    last = code;
    return between;
  };
  const data: State = (code) => {
    if (code === null || code === DOLLAR || markdownLineEnding(code)) {
      effects.exit("mathTextData");
      return between(code);
    }
    effects.consume(code);
    last = code;
    return code === BACKSLASH ? escaped : data;
  };
  /** `\$` : un dollar dans la formule. */
  const escaped: State = (code) => {
    if (code !== DOLLAR) return data(code);
    effects.consume(code);
    last = code;
    return data;
  };
  const after: State = (code) => (asciiDigit(code) ? nok(code) : ok(code));
  return start;
};

/** `\(…\)` et `\[…\]`. */
const tokenizeBrackets: Tokenizer = (effects, ok, nok) => {
  let closer: Code | undefined;

  const start: State = (code) => {
    effects.enter("mathText");
    effects.enter("mathTextSequence");
    effects.consume(code);
    return open;
  };
  const open: State = (code) => {
    closer = CLOSERS.get(code);
    if (closer === undefined) return nok(code);
    effects.consume(code);
    effects.exit("mathTextSequence");
    return between;
  };
  const between: State = (code) => {
    if (code === null) return nok(code);
    if (markdownLineEnding(code)) {
      effects.enter("lineEnding");
      effects.consume(code);
      effects.exit("lineEnding");
      return between;
    }
    const token = effects.enter(code === BACKSLASH ? "mathTextSequence" : "mathTextData");
    if (code !== BACKSLASH) return data(code);
    effects.consume(code);
    return (code) => {
      if (code === closer) {
        effects.consume(code);
        effects.exit("mathTextSequence");
        effects.exit("mathText");
        return ok;
      }
      // Une commande de la formule, comme `\frac`.
      token.type = "mathTextData";
      return code === BACKSLASH ? pair(code) : data(code);
    };
  };
  const data: State = (code) => {
    if (code === null || code === BACKSLASH || markdownLineEnding(code)) {
      effects.exit("mathTextData");
      return between(code);
    }
    effects.consume(code);
    return data;
  };
  /** `\\` : un retour à la ligne de la formule ; le second ne commence rien. */
  const pair: State = (code) => {
    effects.consume(code);
    return data;
  };
  return start;
};

const dollars: Construct = { name: "mathText", tokenize: tokenizeDollars, previous };
const brackets: Construct = { name: "mathText", tokenize: tokenizeBrackets };
const syntax: Extension = { text: { [DOLLAR]: dollars, [BACKSLASH]: brackets } };

/**
 * À employer après remark-math, réglé pour laisser les `$` seuls. Une formule entre `$$` ou `\[ \]` s'affiche au centre,
 * même au milieu d'un paragraphe : remark-math ne le fait que si les `$$` sont seuls sur leur ligne.
 */
export const remarkFormulas: Plugin<[], Root> = function () {
  const data = this.data();
  (data.micromarkExtensions ??= []).push(syntax);

  return (tree, file) => {
    const source = String(file);
    visit(tree, "inlineMath", (node) => {
      const start = node.position?.start.offset ?? 0;
      if (!source.startsWith("$$", start) && !source.startsWith("\\[", start)) return;
      node.data = { ...node.data, hProperties: { className: ["language-math", "math-display"] } };
    });
  };
};
