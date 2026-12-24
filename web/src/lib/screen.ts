import { useLayoutEffect, useSyncExternalStore } from "react";

function useMedia(query: string): boolean {
  return useSyncExternalStore(
    (notify) => {
      const media = window.matchMedia(query);
      media.addEventListener("change", notify);
      return () => media.removeEventListener("change", notify);
    },
    () => window.matchMedia(query).matches,
  );
}

/** Le chemin tient à côté de la leçon (`wide`, dans `index.css`). */
export const useWide = (): boolean => useMedia("(width >= 62rem)");

/** Vrai sans clavier à l'écran : donner le foyer à un champ ne cache alors rien. */
export const hasRealKeyboard = (): boolean => window.matchMedia("(pointer: fine)").matches;

/** La personne préfère sans mouvement. */
export const prefersCalm = (): boolean => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Ce qui cache autant de la page est un clavier, pas la barre d'adresse. */
const KEYBOARD = 150;

/**
 * Donne à la page la hauteur de ce qui se voit d'elle (`--height`). Sous le clavier d'un iPhone, Safari ne la raccourcit pas :
 * il la fait glisser vers le haut. On la raccourcit et on la remet en place : l'en-tête reste en haut, la saisie juste
 * au-dessus du clavier.
 */
export function useVisibleHeight() {
  useLayoutEffect(() => {
    const view = window.visualViewport;
    if (!view) return;
    const root = document.documentElement;
    const fit = () => {
      // Agrandie avec deux doigts, la page ne montre plus qu'une partie d'elle-même : ce n'est pas un clavier.
      if (Math.abs(view.scale - 1) > 0.01) return;
      root.style.setProperty("--height", `${view.height}px`);
      root.toggleAttribute("data-keyboard", window.innerHeight - view.height > KEYBOARD);
      if (view.offsetTop > 0) window.scrollTo(0, 0);
    };
    fit();
    view.addEventListener("resize", fit);
    view.addEventListener("scroll", fit);
    return () => {
      view.removeEventListener("resize", fit);
      view.removeEventListener("scroll", fit);
      root.style.removeProperty("--height");
      root.removeAttribute("data-keyboard");
    };
  }, []);
}
