import { describe, expect, it } from "vitest";
import { ago, around, calendarDay, calendarMonth, dayTitle, onDay, stopwatch } from "./time";

const NOW = new Date(2026, 11, 24, 13, 0).getTime();
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
/** Sans les espaces insécables, qui ne se voient pas dans un essai. */
const plain = (text: string) => text.replaceAll("\u00a0", " ");
const at = (year: number, month: number, day: number, hours = 0, minutes = 0) => new Date(year, month, day, hours, minutes).getTime();

describe("un jour", () => {
  it.each([
    [NOW - 2 * HOUR, "Aujourd’hui", "aujourd’hui"],
    [at(2026, 11, 23, 23, 59), "Hier", "hier"],
    [at(2026, 11, 22), "Mardi 22 décembre", "le 22 décembre"],
    [at(2026, 11, 1), "Mardi 1er décembre", "le 1er décembre"],
    [at(2025, 6, 14), "Lundi 14 juillet 2025", "le 14 juillet 2025"],
  ])("%i", (day, title, sentence) => {
    expect(plain(dayTitle(day, NOW))).toBe(title);
    expect(plain(onDay(day, NOW))).toBe(sentence);
  });
});

it("dit le temps passé, du plus court au plus long", () => {
  const read = (passed: number) => plain(ago(NOW - passed, NOW));
  // L'horloge du serveur peut avancer un peu sur celle de l'appareil.
  expect([read(-5000), read(20_000), read(12 * MINUTE), read(3 * HOUR + 50 * MINUTE)]).toEqual(["à l’instant", "à l’instant", "il y a 12 min", "il y a 3 h"]);
  expect([read(14 * HOUR), read(2 * DAY), read(19 * DAY)]).toEqual(["hier", "il y a 2 jours", "le 5 décembre"]);
});

it("n'annonce jamais trop tôt une heure à venir", () => {
  const read = (moment: number) => plain(around(moment, NOW));
  expect(read(at(2026, 11, 24, 14, 31))).toBe("vers 14 h 35");
  expect(read(at(2026, 11, 25, 9, 0))).toBe("demain vers 9 h");
  expect(read(at(2026, 11, 25, 8, 59) + 59_000)).toBe("demain vers 9 h");
  expect(read(at(2026, 11, 27, 9, 5))).toBe("le 27 décembre vers 9 h 05");
  expect(read(at(2026, 11, 24, 23, 58))).toBe("vers minuit");
});

it("lit les jours et les mois du serveur sans les décaler", () => {
  expect(plain(calendarDay("2027-01-01"))).toBe("le 1er janvier");
  expect(calendarMonth("2026-12")).toBe("décembre 2026");
});

it("compte une durée qui court", () => {
  expect([0, 42.9, 60, 600].map(stopwatch)).toEqual(["0:00", "0:42", "1:00", "10:00"]);
});
