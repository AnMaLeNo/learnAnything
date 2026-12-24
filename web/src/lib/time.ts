import { NBSP } from "./text";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const weekday = new Intl.DateTimeFormat("fr-FR", { weekday: "long" });
const month = new Intl.DateTimeFormat("fr-FR", { month: "long" });
const clock = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit" });

const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);
const midnight = (at: number) => new Date(at).setHours(0, 0, 0, 0);
/** Des jours du calendrier. Arrondi : un changement d'heure fait un jour de 23 ou de 25 heures. */
const daysBetween = (from: number, to: number) => Math.round((midnight(to) - midnight(from)) / DAY);

export const isSameDay = (one: number, other: number): boolean => midnight(one) === midnight(other);

/** « 5 décembre », « 1er janvier », et l'année quand ce n'est pas celle de `now`. */
function date(at: number, now: number): string {
  const day = new Date(at);
  const number = day.getDate() === 1 ? "1er" : String(day.getDate());
  const year = day.getFullYear() === new Date(now).getFullYear() ? "" : `${NBSP}${day.getFullYear()}`;
  return `${number}${NBSP}${month.format(day)}${year}`;
}

/** Le jour, seul sur sa ligne : « Aujourd’hui », « Hier », « Mardi 22 décembre ». */
export function dayTitle(at: number, now: number): string {
  const days = daysBetween(at, now);
  if (days === 0) return "Aujourd’hui";
  if (days === 1) return "Hier";
  return `${capital(weekday.format(at))} ${date(at, now)}`;
}

/** Le jour, dans une phrase : « aujourd’hui », « hier », « le 5 décembre ». */
export function onDay(at: number, now: number): string {
  const days = daysBetween(at, now);
  if (days === 0) return "aujourd’hui";
  return days === 1 ? "hier" : `le ${date(at, now)}`;
}

/** Le temps passé : « à l’instant », « il y a 12 min », « il y a 3 h », « hier », « il y a 4 jours », « le 5 décembre ». */
export function ago(at: number, now: number): string {
  const passed = now - at;
  if (passed < MINUTE) return "à l’instant";
  if (passed < HOUR) return `il y a ${Math.floor(passed / MINUTE)}${NBSP}min`;
  const days = daysBetween(at, now);
  if (days === 0) return `il y a ${Math.floor(passed / HOUR)}${NBSP}h`;
  if (days === 1) return "hier";
  return days < 7 ? `il y a ${days}${NBSP}jours` : `le ${date(at, now)}`;
}

/**
 * Une heure à venir, à cinq minutes près et jamais trop tôt : « vers 9 h », « demain vers 14 h 30 », « le 3 janvier vers 9 h ».
 */
export function around(at: number, now: number): string {
  const rounded = Math.ceil(at / (5 * MINUTE)) * 5 * MINUTE;
  const time = new Date(rounded);
  const minutes = time.getMinutes() ? `${NBSP}${String(time.getMinutes()).padStart(2, "0")}` : "";
  const hour = `vers ${time.getHours()}${NBSP}h${minutes}`;
  const days = daysBetween(now, rounded);
  if (days <= 0) return hour;
  // La fin de ce jour-ci, plutôt que le début du suivant.
  if (days === 1 && time.getHours() === 0 && time.getMinutes() === 0) return "vers minuit";
  return days === 1 ? `demain ${hour}` : `le ${date(rounded, now)} ${hour}`;
}

/** « 14:05 » */
export const timeOfDay = (at: number): string => clock.format(at);

/** Une durée qui court : « 0:42 », « 10:00 ». */
export function stopwatch(seconds: number): string {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

// --- Un jour ou un mois du calendrier, écrits par le serveur ----------------------------------------------------
// Ils n'ont ni heure ni fuseau : on les lit à midi, où aucun fuseau ne les change de jour.

const noon = (day: string) => new Date(`${day}T12:00:00`);

/** « 2027-01-01 » : « le 1er janvier ». */
export const calendarDay = (day: string): string => `le ${date(noon(day).getTime(), noon(day).getTime())}`;

/** « 2026-12 » : « décembre 2026 ». */
export function calendarMonth(name: string): string {
  const day = noon(`${name}-01`);
  return `${month.format(day)} ${day.getFullYear()}`;
}
