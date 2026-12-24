import { describe, expect, it } from "vitest";
import type { Notion } from "../api/types";
import { notion } from "../test/factory";
import { lexicon } from "./lexicon";

const NUMBER = notion(1, "Nombre");
const NEGATIVE = notion(2, "Nombres négatifs");
const MEAN = notion(3, "Moyenne", { terms: ["moyenne", "moyenne arithmétique"] });
const WRITING = notion(4, "Écriture f(x)", { terms: ["f(x)"] });
const known = [NUMBER, NEGATIVE, MEAN, WRITING];

/** Ce qu'un texte désigne : « les mots → la notion ». */
function mentions(text: string, notions = known, already: number[] = []) {
  return lexicon(notions, "a")
    .find(text, new Set(already))
    .map(({ start, end, notion }) => `${text.slice(start, end)} → ${notion}`);
}

describe("les notions dont parle un texte", () => {
  it("se trouvent sans les accents, ni les majuscules, ni le pluriel", () => {
    expect(mentions("Les MOYENNES et un nombre negatif.")).toEqual(["MOYENNES → 3", "nombre negatif → 2"]);
  });

  it("prennent le terme le plus long, et ses mots ne servent qu'à lui", () => {
    expect(mentions("Un nombre négatif, puis un nombre négatif, puis un nombre.")).toEqual(["nombre négatif → 2", "nombre → 1"]);
    expect(mentions("La moyenne arithmétique.")).toEqual(["moyenne arithmétique → 3"]);
  });

  it("ne se montrent qu'une fois", () => {
    expect(mentions("La moyenne, puis la moyenne.")).toEqual(["moyenne → 3"]);
    expect(mentions("La moyenne.", known, [3])).toEqual([]);
  });

  it("ne se trouvent que dans des mots entiers", () => {
    expect(mentions("Moyennement, surnombre, nombreux, énombre.")).toEqual([]);
    expect(mentions("l'écart-type et la d’abscisse", [notion(1, "Type"), notion(2, "Abscisse")])).toEqual(["type → 1", "abscisse → 2"]);
  });

  it("peuvent s'écrire avec des signes", () => {
    expect(mentions("On écrit f(x), ou f (x).")).toEqual(["f(x) → 4"]);
  });

  it("se trouvent aussi en cyrillique, et dans des écritures sans espaces", () => {
    expect(mentions("Среднее значение, а не средненький.", [notion(1, "Среднее значение")])).toEqual(["Среднее значение → 1"]);
    expect(mentions("средненький", [notion(1, "Средне")])).toEqual([]);
    expect(mentions("这个函数的值", [notion(1, "函数")])).toEqual(["函数 → 1"]);
  });

  it("ne se cachent pas derrière une lettre seule", () => {
    expect(mentions("Il y a x.", [notion(1, "Variable", { terms: ["x", "y"] })])).toEqual([]);
    expect(mentions("Le nombre π.", [notion(1, "Pi", { terms: ["π"] })])).toEqual(["π → 1"]);
  });

  it("ne changent pas quand on en apprend une dont il ne parle pas", () => {
    const text = "La moyenne d'un nombre.";
    const outline = (notions: Notion[]) => lexicon(notions, "a").outline(text);
    expect(outline([...known, notion(9, "Fraction")])).toBe(outline(known));
    expect(outline([...known, notion(9, "Moyenne d'un nombre")])).not.toBe(outline(known));
  });

  it("d'ici passent avant celles d'un autre parcours, puis la plus récente", () => {
    const elsewhere = notion(8, "Moyenne", { course: "b", learnedAt: MEAN.learnedAt + 1 });
    const older = notion(9, "Moyenne", { course: "c", learnedAt: 0 });
    expect(mentions("La moyenne, et la moyenne.", [elsewhere, MEAN, older])).toEqual(["moyenne → 3"]);
    expect(mentions("La moyenne.", [older, elsewhere])).toEqual(["moyenne → 8"]);
  });
});
