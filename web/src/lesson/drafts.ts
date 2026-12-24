import { useSyncExternalStore } from "react";
import { recall, remember } from "../lib/memory";
import { keepOutgoing } from "./outgoing";

// Ce que la personne écrit et n'a pas envoyé, parcours par parcours. Il est gardé hors de la page : il survit à un
// rechargement, et une dictée peut y poser son texte même si on a quitté la leçon entre-temps.

const key = (course: string) => `brouillon:${course}`;
const listeners = new Set<() => void>();

function subscribe(notify: () => void) {
  listeners.add(notify);
  return () => void listeners.delete(notify);
}

export const readDraft = (course: string): string => recall(key(course)) ?? "";

export function writeDraft(course: string, text: string): void {
  remember(key(course), text || null);
  listeners.forEach((tell) => tell());
}

/** Pose un texte à la suite de ce qui est écrit : après un espace, ou sur une nouvelle ligne. */
export function addToDraft(course: string, text: string, separator: " " | "\n" = " "): string {
  const written = readDraft(course).trimEnd();
  const whole = written ? written + separator + text : text;
  writeDraft(course, whole);
  return whole;
}

/** Un parcours supprimé ne laisse rien derrière lui. */
export function forgetDrafts(course: string): void {
  writeDraft(course, "");
  keepOutgoing(course, null);
}

export const useDraft = (course: string): string => useSyncExternalStore(subscribe, () => readDraft(course));
