import { describe, expect, it } from "vitest";
import { AT_EXCHANGE, atPlace, type Hold, scrollFor, seenAt } from "./place";

const SHORT = { exchange: 1000, answer: 1080 };

/** Où la discussion se retrouve, d'une hauteur à l'autre. */
function scrolls(hold: Hold, heights: number[], landmarks = SHORT): number[] {
  let held = hold;
  return heights.map((height) => {
    held = seenAt(held, height);
    return scrollFor(held, height, landmarks);
  });
}

describe("après un envoi, ou à l'ouverture", () => {
  it("met le dernier échange en haut", () => {
    expect(scrolls(AT_EXCHANGE, [600])).toEqual([1000]);
  });

  it("l'y laisse quand le clavier se range, après un envoi au téléphone", () => {
    expect(scrolls(AT_EXCHANGE, [300, 450, 600])).toEqual([1000, 1000, 1000]);
  });

  it("montre ce qui touchait le bas quand le clavier s'ouvre, et revient quand il se ferme", () => {
    expect(scrolls(AT_EXCHANGE, [600, 300, 280, 600])).toEqual([1000, 1300, 1320, 1000]);
  });

  it("d'un très long message, ne montre que la fin", () => {
    expect(scrolls(AT_EXCHANGE, [600], { exchange: 1000, answer: 2000 })).toEqual([1760]);
  });
});

it("là où la personne a défilé, garde ce qui touchait le bas", () => {
  expect(scrolls(atPlace(500, 600), [600, 300, 576, 600])).toEqual([500, 800, 524, 500]);
});
