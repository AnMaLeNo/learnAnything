// Les couches : ce qui s'ouvre par-dessus la discussion (la fiche d'une notion, et sur un téléphone
// le volet des notions). Chaque ouverture ajoute une entrée à l'historique du navigateur : le geste
// ou le bouton « retour » ferme la couche du dessus au lieu de quitter l'appli.

/** Ce qui ferme chaque couche ouverte, de la plus ancienne à celle du dessus. */
const pile: (() => void)[] = [];
/** Un retour a été demandé à l'historique et n'est pas encore arrivé. */
let enFermeture = false;

/** Le nombre de couches que l'entrée d'historique où l'on est suppose ouvertes. */
const profondeur = (): number => (history.state as { couches?: number } | null)?.couches ?? 0;

/** Déclare une couche qui vient de s'ouvrir, avec ce qui la ferme. */
export function couche(fermer: () => void): void {
  pile.push(fermer);
  history.pushState({ couches: pile.length }, "");
}

/** Ferme la couche du dessus, comme le fait « retour ». */
export function fermerCouche(): void {
  // Deux appuis coup sur coup ne reculent qu'une fois : le second fermerait la couche d'en dessous, ou quitterait l'appli.
  if (pile.length && !enFermeture) {
    enFermeture = true;
    history.back();
  }
}

window.addEventListener("popstate", () => {
  enFermeture = false;
  while (pile.length > profondeur()) pile.pop()!();
  // « Suivant » mène à une couche déjà fermée : il n'y a rien à rouvrir, on revient.
  if (profondeur() > pile.length) history.back();
});

// La page a été rechargée avec des couches ouvertes : leurs entrées d'historique ne mènent plus à rien.
if (profondeur()) history.go(-profondeur());
