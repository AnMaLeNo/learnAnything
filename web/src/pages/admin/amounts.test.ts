import { expect, it } from "vitest";
import { dollars, readAmount, writeAmount } from "./amounts";

it("lit un montant comme on le tape", () => {
  expect(["5", "5,50", " 0.5 ", "0"].map(readAmount)).toEqual([5, 5.5, 0.5, 0]);
  expect(readAmount("  ")).toBeNull();
  expect(["cinq", "-1", "1,2,3"].map(readAmount)).toEqual([undefined, undefined, undefined]);
});

it("le rend pareil", () => {
  expect([5, 5.5, null].map(writeAmount)).toEqual(["5", "5,5", ""]);
  expect(dollars(3.482).replaceAll("\u00a0", " ")).toBe("3,48 $");
});
