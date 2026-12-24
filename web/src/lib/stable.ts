import { useCallback, useLayoutEffect, useRef } from "react";

/**
 * Une fonction qui reste la même d'un affichage à l'autre et fait toujours ce que fait la dernière : de quoi la donner à un
 * composant sans qu'il se redessine à chaque mot du tuteur.
 */
export function useStable<Args extends unknown[]>(latest: (...args: Args) => void): (...args: Args) => void {
  const ref = useRef(latest);
  useLayoutEffect(() => {
    ref.current = latest;
  });
  return useCallback((...args) => ref.current(...args), []);
}
