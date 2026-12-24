import type { Notion } from "../api/types";
import { plain } from "../lib/text";

/** Un passage d'un texte qui désigne une notion. */
type Mention = { start: number; end: number; notion: number };

/** Les mots qui désignent les notions apprises. */
export type Lexicon = {
  /**
   * Les notions dont ce texte parle, sauf celles de `known`, et chacune une seule fois. `known` s'allonge de ce qui est
   * trouvé : un message se lit morceau par morceau, sans rien répéter.
   */
  find: (text: string, known: Set<number>) => Mention[];
  /** Les notions dont ce texte parle, en un mot : tant qu'il ne change pas, ses liens non plus. */
  outline: (text: string) => string;
};

type Token = { word: string; start: number; end: number };
type Term = { words: string[]; notion: number };

const IDEOGRAM = String.raw`\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}`;
/**
 * Un mot entier, ou un signe. Le chinois et le japonais ne séparent pas leurs mots : chaque caractère en est un, et un terme
 * s'y retrouve n'importe où.
 */
const TOKENS = new RegExp(String.raw`[${IDEOGRAM}]|(?:(?![${IDEOGRAM}])[\p{L}\p{N}\p{M}])+|[^\s\p{L}\p{N}\p{M}]`, "gu");

const tokens = (text: string): Token[] =>
  [...text.matchAll(TOKENS)].map(({ 0: found, index }) => ({ word: plain(found).replace("’", "'"), start: index, end: index + found.length }));

/** Le même mot, au pluriel près : « carré » et « carrés », « tableau » et « tableaux », « box » et « boxes ». */
function isSameWord(one: string, other: string): boolean {
  const [short, long] = one.length <= other.length ? [one, other] : [other, one];
  return long.startsWith(short) && ["", "s", "x", "es"].includes(long.slice(short.length));
}

/** Sous quels mots chercher celui-ci, au singulier comme au pluriel. */
const roots = (word: string): string[] => [word, ...["s", "x", "es"].filter((plural) => word.endsWith(plural)).map((plural) => word.slice(0, -plural.length))];

/** Une lettre ou un chiffre seuls ne désignent rien : « a », « y » sont aussi des mots de tous les jours. */
const isTooShort = (words: string[]) => words.length === 0 || (words.length === 1 && /^[a-z0-9]$/.test(words[0]!));

/** `course` : le parcours où l'on est. Un mot appris à deux endroits renvoie à sa notion d'ici, sinon à la plus récente. */
export function lexicon(notions: Notion[], course: string): Lexicon {
  const byFirstWord = new Map<string, Term[]>();
  const ordered = notions.toSorted((a, b) => Number(b.course === course) - Number(a.course === course) || b.learnedAt - a.learnedAt);
  for (const { id, terms } of ordered) {
    for (const term of terms) {
      const words = tokens(term).map(({ word }) => word);
      if (isTooShort(words)) continue;
      for (const root of roots(words[0]!)) byFirstWord.set(root, [...(byFirstWord.get(root) ?? []), { words, notion: id }]);
    }
  }

  /** Le terme le plus long qui commence à ce mot du texte : « nombre négatif » plutôt que « nombre ». */
  function longestAt(text: Token[], position: number): Term | undefined {
    let longest: Term | undefined;
    for (const root of roots(text[position]!.word)) {
      for (const term of byFirstWord.get(root) ?? []) {
        if (longest && term.words.length <= longest.words.length) continue;
        if (term.words.every((word, i) => text[position + i] && isSameWord(word, text[position + i]!.word))) longest = term;
      }
    }
    return longest;
  }

  function find(text: string, known: Set<number>): Mention[] {
    const words = tokens(text);
    const found: Mention[] = [];
    for (let position = 0; position < words.length; position += 1) {
      const term = longestAt(words, position);
      if (!term) continue;
      const last = position + term.words.length - 1;
      if (!known.has(term.notion)) {
        known.add(term.notion);
        found.push({ start: words[position]!.start, end: words[last]!.end, notion: term.notion });
      }
      // Déjà dit ou non, ses mots sont les siens : dans « nombre négatif », « nombre » ne renvoie pas ailleurs.
      position = last;
    }
    return found;
  }

  const outlines = new Map<string, string>();
  function outline(text: string): string {
    const known = outlines.get(text) ?? find(text, new Set()).map(({ start, end, notion }) => `${start}-${end}:${notion}`).join(" ");
    outlines.set(text, known);
    return known;
  }
  return { find, outline };
}
