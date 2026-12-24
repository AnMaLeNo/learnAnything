import { useEffect } from "react";
import { useStanding } from "../api/standing";
import { page } from "../lib/page";

const occupations = new Set<symbol>();

/** Pendant ce temps, la page ne se recharge pas d'elle-même : une réponse arrive, on dicte, un formulaire est à moitié rempli. */
export function useOccupied(isOccupied: boolean) {
  useEffect(() => {
    if (!isOccupied) return;
    const occupation = Symbol("occupation");
    occupations.add(occupation);
    return () => void occupations.delete(occupation);
  }, [isOccupied]);
}

/**
 * Le programme a été mis à jour pendant que la page était ouverte : il n'y a qu'une version du contrat, la sienne n'est plus
 * la bonne. Elle se recharge dès que rien n'est en cours ; ce qu'on écrivait au tuteur est gardé. Pas quand le serveur la
 * refuse : il la refuserait encore, et ce qu'il en dit doit pouvoir se lire.
 */
export function useUpToDate() {
  const { isOutdated, shut } = useStanding();
  const mustReload = isOutdated && !shut;
  useEffect(() => {
    if (!mustReload) return;
    const reloadIfFree = () => occupations.size === 0 && page.reload();
    reloadIfFree();
    const timer = setInterval(reloadIfFree, 1000);
    return () => clearInterval(timer);
  }, [mustReload]);
}

const LAST = "rechargement";

/** Un morceau de la page n'existe plus sous ce nom : une version plus récente l'a remplacé. */
export function reloadWhenReplaced() {
  window.addEventListener("vite:preloadError", (event) => {
    // S'il manque encore après, ce n'est pas une affaire de version.
    if (Date.now() - Number(sessionStorage.getItem(LAST)) < 60_000) return;
    sessionStorage.setItem(LAST, String(Date.now()));
    event.preventDefault();
    page.reload();
  });
}
