import { expect, it } from "vitest";
import { counted, french, matches, number, percent } from "./text";

const plain = (text: string) => text.replaceAll("\u00a0", "~");

it("compose les phrases du serveur", () => {
  expect(plain(french("Le parcours « x » n'est plus là : reviens plus tard !"))).toBe("Le parcours «~x~» n’est plus là~: reviens plus tard~!");
  // Une adresse et une heure n'ont pas d'espace à changer.
  expect(french("http://localhost:8420 à 12:41")).toBe("http://localhost:8420 à 12:41");
});

it("accorde à partir de deux", () => {
  expect([0, 1, 2].map((count) => plain(counted(count, "notion")))).toEqual(["0~notion", "1~notion", "2~notions"]);
});

it("écrit les nombres à la française", () => {
  expect(number(5.5, 2)).toBe("5,5");
  expect(number(12.004, 2)).toBe("12");
});

it("n'annonce une limite ni intacte ni atteinte avant l'heure", () => {
  expect([0, 0.001, 0.384, 0.999, 1, 1.2].map((part) => plain(percent(part)))).toEqual(["0~%", "1~%", "38~%", "99~%", "100~%", "120~%"]);
});

it("cherche tous les mots, sans les accents, et trouve tout quand on ne cherche rien", () => {
  expect(matches("nega nombre", "Nombres négatifs")).toBe(true);
  expect(matches("nega fonction", "Nombres négatifs")).toBe(false);
  expect(matches("", "x")).toBe(true);
});
