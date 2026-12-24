import { expect, it } from "vitest";
import { DAY, learned, learner, tutor } from "../test/factory";
import { exchanges, textKey } from "./exchanges";

const read = (all: ReturnType<typeof exchanges>) => all.map(({ key, items }) => `${key} : ${items.map((item) => item.key).join(", ")}`);

it("commence un échange à chaque message de la personne", () => {
  const all = exchanges([tutor(1, "a"), learner(2, "b", "k1"), tutor(3, "c"), learned(4, 1, "d"), tutor(5, "e"), learner(6, "f", null)], false);
  expect(read(all)).toEqual(["debut : texte-0", "k1 : k1, texte-0, 4, texte-1", "6 : 6"]);
  // Le texte que le tuteur écrirait maintenant dans le deuxième échange y serait le troisième.
  expect(textKey(all[1]!.items)).toBe("texte-2");
});

it("dit quand le jour change, et le premier jour seulement s'il n'y a rien avant", () => {
  const entries = [tutor(1, "a"), tutor(2, "b"), { ...tutor(3, "c"), at: tutor(3, "c").at + DAY }];
  const days = (earlier: boolean) => exchanges(entries, earlier).flatMap(({ items }) => items.map(({ isNewDay }) => isNewDay));
  expect(days(false)).toEqual([true, false, true]);
  expect(days(true)).toEqual([false, false, true]);
});
