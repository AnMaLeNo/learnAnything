import type { Element, ElementContent, Root, RootContent, Text } from "hast";
import type { Plugin } from "unified";
import { NBSP } from "../lib/text";
import type { Lexicon } from "./lexicon";

type ComposeOptions = {
  lexicon: Lexicon;
  /** La notion qu'on est en train de lire : sa fiche ne renvoie pas vers elle-même. */
  except?: number;
};

/** Là où un nom de notion n'est pas un lien : ce qui en est déjà un, du code, une formule, un titre. */
const NO_LINKS = new Set(["a", "code", "h1", "h2", "h3", "h4", "h5", "h6"]);

/** L'espace insécable d'avant « ; », « ? » et « ! », plus étroit que l'autre. */
const THIN = "\u202f";

/** Ce qui tient à la formule qui le précède, ou qui le suit. */
const CLOSING = /^[\u00a0\u202f]?[.,;:!?…)\]}»”’%°]+/;
const OPENING = /[([{«“‘'’]+[\u00a0\u202f]?$/;

/** Le tuteur écrit des espaces ordinaires : au bord d'un écran étroit, un « ? » ou un « » » passerait seul à la ligne. */
const spaced = (text: string): string => text.replace(/ (?=[;!?])/g, THIN).replace(/ (?=[:»%])/g, NBSP).replace(/« /g, `«${NBSP}`);

const text = (value: string): Text => ({ type: "text", value });
const element = (tagName: string, properties: Element["properties"], children: ElementContent[]): Element => ({ type: "element", tagName, properties, children });

const isFormula = (node: ElementContent | RootContent): node is Element =>
  node.type === "element" && Array.isArray(node.properties.className) && node.properties.className.includes("language-math");

/**
 * Met en page ce que le tuteur a écrit : les espaces d'un texte français, la ponctuation qui tient aux formules, le sens de
 * lecture de chaque bloc, et les noms des notions apprises, dont `components` fait des liens.
 */
export const rehypeCompose: Plugin<[ComposeOptions], Root> =
  ({ lexicon, except }) =>
  (tree) => {
    const known = new Set(except === undefined ? [] : [except]);

    function linked(value: string): ElementContent[] {
      const parts: ElementContent[] = [];
      let done = 0;
      for (const { start, end, notion } of lexicon.find(value, known)) {
        if (start > done) parts.push(text(value.slice(done, start)));
        parts.push(element("a", { dataNotion: notion }, [text(value.slice(start, end))]));
        done = end;
      }
      if (done < value.length) parts.push(text(value.slice(done)));
      return parts;
    }

    /** Une formule se lit de gauche à droite, même dans un texte arabe, et ne se sépare pas de sa ponctuation. */
    function held(formula: Element, before: ElementContent[], next: ElementContent | undefined): Element {
      const parts: ElementContent[] = [element("span", { dir: "ltr" }, [formula])];
      const previous = before.at(-1);
      const opening = previous?.type === "text" ? OPENING.exec(previous.value)?.[0] : undefined;
      if (previous?.type === "text" && opening) {
        previous.value = previous.value.slice(0, -opening.length);
        parts.unshift(text(opening));
      }
      const closing = next?.type === "text" ? CLOSING.exec(spaced(next.value))?.[0] : undefined;
      if (next?.type === "text" && closing) {
        next.value = next.value.slice(closing.length);
        parts.push(text(closing));
      }
      return parts.length > 1 ? element("span", { className: ["hold"] }, parts) : (parts[0] as Element);
    }

    function compose(parent: Element, mayLink: boolean) {
      const children: ElementContent[] = [];
      for (const [i, child] of parent.children.entries()) {
        if (child.type === "text") {
          const value = spaced(child.value);
          children.push(...(mayLink ? linked(value) : [text(value)]));
        } else if (isFormula(child) && parent.tagName !== "pre") {
          children.push(held(child, children, parent.children[i + 1]));
        } else {
          if (child.type === "element" && child.tagName !== "pre" && child.tagName !== "code") compose(child, mayLink && !NO_LINKS.has(child.tagName));
          children.push(child);
        }
      }
      parent.children = children;
    }

    for (const block of tree.children) {
      if (block.type !== "element" || block.tagName === "pre") continue;
      // Un seul sens par bloc : celui de son premier mot. Une liste arabe a ses puces à droite.
      block.properties.dir = "auto";
      compose(block, !NO_LINKS.has(block.tagName));
    }
  };
