import type { Admin, Course, Entry, Me, Notion, PersonRow } from "../api/types";

/** Midi, le 24 décembre 2026, à Paris : l'heure de tous les essais. */
export const NOON = new Date(2026, 11, 24, 12, 0).getTime();
export const MINUTE = 60_000;
export const DAY = 24 * 60 * MINUTE;

/** Un parcours d'essai où c'est à la personne de répondre, sauf ce qu'on en change. */
export const course = (id: string, change: Partial<Course> = {}): Course => ({
  id,
  name: `Parcours ${id}`,
  goal: "Comprendre la moyenne.",
  start: null,
  language: "fr",
  createdAt: NOON - 19 * DAY,
  activeAt: NOON - 10 * MINUTE,
  notions: 0,
  latest: null,
  awaiting: "learner",
  ...change,
});

/** Une notion du parcours « a », apprise le jour de son rang, sauf ce qu'on en change. */
export const notion = (id: number, title: string, change: Partial<Notion> = {}): Notion => ({
  id,
  course: "a",
  rank: id,
  title,
  terms: [title.toLowerCase()],
  learnedAt: NOON - DAY + id * MINUTE,
  ...change,
});

/** Qui regarde : Léa, une invitée, qui a de quoi faire. */
export const me = (change: Partial<Me> = {}): Me => ({
  email: "lea@exemple.fr",
  owner: false,
  signOut: "https://auth.exemple.fr/sortir",
  tutor: { used: 0.38, exhausted: false },
  dictation: { state: "ready", backAt: null, minutes: 12, limit: 60 },
  renewsOn: "2027-01-01",
  ...change,
});

// --- Les éléments d'une discussion ------------------------------------------------------------------------------

/** Un élément par minute, d'après son numéro. */
const at = (id: number) => NOON - 60 * MINUTE + id * MINUTE;

export const learner = (id: number, text: string, key: string | null = `cle-${id}`): Entry => ({ id, at: at(id), kind: "learner", text, key });
export const tutor = (id: number, text: string): Entry => ({ id, at: at(id), kind: "tutor", text });
export const learned = (id: number, notion: number, title: string): Entry => ({ id, at: at(id), kind: "learned", notion, title });
export const failure = (id: number, text: string, retryAt: number | null = null): Entry => ({ id, at: at(id), kind: "failure", text, retryAt });

// --- La gestion -------------------------------------------------------------------------------------------------

export const person = (id: number, email: string, change: Partial<PersonRow> = {}): PersonRow => ({
  id,
  email,
  owner: false,
  arrivedAt: NOON - 19 * DAY,
  seenAt: NOON - 10 * MINUTE,
  courses: 1,
  notions: 3,
  dollars: 1.234,
  minutes: 7,
  limits: { tutor: null, dictation: null },
  ...change,
});

export const admin = (change: Partial<Admin> = {}): Admin => ({
  month: "2026-12",
  months: ["2026-12", "2026-11"],
  limits: { tutor: 5, dictation: 60 },
  people: [person(1, "ada@exemple.fr", { owner: true }), person(2, "lea@exemple.fr")],
  incidents: [],
  dictation: { state: "ready", backAt: null, today: 12, failed: 0 },
  account: null,
  portal: "https://auth.exemple.fr",
  ...change,
});
