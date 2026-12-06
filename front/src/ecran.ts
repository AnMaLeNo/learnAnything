// L'écran d'un téléphone. Quand le clavier s'ouvre, la page doit tenir dans ce qui reste visible :
// l'en-tête toujours en haut, la zone de saisie juste au-dessus du clavier.

const vue = window.visualViewport;

/** Donne à la page la hauteur de ce qui est visible (`--hauteur`, que lit la feuille de style). */
function caler(): void {
  // Page agrandie avec les doigts : ce qui est visible n'est plus l'écran, on ne touche à rien.
  if (!vue || Math.abs(vue.scale - 1) > 0.01) return;
  document.documentElement.style.setProperty("--hauteur", `${vue.height}px`);
  // Safari ne raccourcit pas la page sous le clavier, il la fait glisser vers le haut : on la remet en place.
  if (vue.offsetTop) window.scrollTo(0, 0);
  // Le champ où l'on écrit (dans le formulaire d'un nouveau parcours, par exemple) reste en vue.
  const champ = document.activeElement;
  if (champ instanceof HTMLInputElement || champ instanceof HTMLTextAreaElement) champ.scrollIntoView({ block: "nearest" });
}

export function brancherEcran(): void {
  vue?.addEventListener("resize", caler);
  vue?.addEventListener("scroll", caler);
  caler();
}
