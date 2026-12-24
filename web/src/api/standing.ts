import { useSyncExternalStore } from "react";
import type { Reason, Refusal } from "./types";

/** Où en est la page vis-à-vis du serveur, d'après la dernière chose qu'il a répondue. */
type Standing = {
  /** Le serveur a été mis à jour depuis qu'elle est chargée. */
  isOutdated: boolean;
  /** Il ne lui répond plus, quoi qu'elle demande, et dit pourquoi. */
  shut: Refusal | null;
};

/** La connexion a expiré, ou le serveur ne veut pas de ce navigateur : rien de ce que la page demandera n'aboutira. */
export const shutsOut = (reason: Reason | null): boolean => reason === "signed-out" || reason === "foreign";

let standing: Standing = { isOutdated: false, shut: null };
let version: string | null = null;
const listeners = new Set<() => void>();

/** Toute réponse dit cela, quoi qu'on ait demandé. `refusal` : ce qu'elle refuse. */
export function heed({ headers }: Response, refusal: Refusal | null): void {
  // Un relais qui répond à la place du serveur ne dit pas de version.
  const served = headers.get("x-version");
  version ??= served;
  const isOutdated = standing.isOutdated || (served !== null && served !== version);
  const shut = refusal && shutsOut(refusal.reason) ? refusal : null;
  if (isOutdated === standing.isOutdated && shut?.message === standing.shut?.message) return;
  standing = { isOutdated, shut };
  listeners.forEach((tell) => tell());
}

function subscribe(notify: () => void) {
  listeners.add(notify);
  return () => void listeners.delete(notify);
}

export const useStanding = (): Standing => useSyncExternalStore(subscribe, () => standing);

/** Comme une page qu'on vient de charger. */
export function resetStanding(): void {
  standing = { isOutdated: false, shut: null };
  version = null;
}
