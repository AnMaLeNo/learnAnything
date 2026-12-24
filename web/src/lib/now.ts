import { useSyncExternalStore } from "react";

const MINUTE = 60_000;

const listeners = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | undefined;

/** Une seule horloge pour toute la page. */
function everyFewSeconds(notify: () => void) {
  listeners.add(notify);
  timer ??= setInterval(() => listeners.forEach((tell) => tell()), 10_000);
  return () => {
    listeners.delete(notify);
    if (listeners.size > 0) return;
    clearInterval(timer);
    timer = undefined;
  };
}

/** L'heure, à la minute près : de quoi tenir « il y a 12 min » ou « Hier » à jour sur une page restée ouverte. */
export const useNow = (): number => useSyncExternalStore(everyFewSeconds, () => Math.floor(Date.now() / MINUTE) * MINUTE);
