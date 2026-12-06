// Les nœuds : les notions apprises, leur liste, leur fiche, et leurs noms cliquables dans les textes.

import type { Noeud } from "./api";
import { $ } from "./dom";
import { markdown } from "./markdown";

let noeuds: Noeud[] = [];

export const trouverNoeud = (titre: string | undefined): Noeud | undefined => noeuds.find((n) => n.titre === titre);

/** Dans un texte rendu, le nom de chaque notion apprise devient un bouton qui rouvre son explication. */
export function relier(element: Element): void {
  element.querySelectorAll("button.notion").forEach((b) => b.replaceWith(b.textContent ?? ""));
  element.normalize();
  if (!noeuds.length) return;
  const parTitre = new Map(noeuds.map((n) => [n.titre.toLowerCase(), n]));
  const titres = [...parTitre.keys()].sort((a, b) => b.length - a.length);
  const motif = new RegExp(
    `(?<![\\p{L}\\p{N}])(${titres.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})(s?)(?![\\p{L}\\p{N}])`,
    "giu",
  );
  const marcheur = document.createTreeWalker(element, NodeFilter.SHOW_TEXT, {
    acceptNode: (t) => (t.parentElement?.closest("code, pre, .katex, button") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const textes: Text[] = [];
  while (marcheur.nextNode()) textes.push(marcheur.currentNode as Text);
  for (const t of textes) {
    const morceaux: (string | HTMLButtonElement)[] = [];
    let fin = 0;
    for (const m of t.data.matchAll(motif)) {
      morceaux.push(t.data.slice(fin, m.index));
      const bouton = document.createElement("button");
      bouton.type = "button";
      bouton.className = "notion";
      bouton.dataset.noeud = String(parTitre.get(m[1].toLowerCase())!.id);
      bouton.textContent = m[0];
      morceaux.push(bouton);
      fin = m.index + m[0].length;
    }
    if (morceaux.length) t.replaceWith(...morceaux, t.data.slice(fin));
  }
}

/** Affiche un texte du tuteur : son Markdown, ses formules, et les notions apprises en boutons. */
export function rendre(element: Element, texte: string): void {
  element.innerHTML = markdown(texte);
  relier(element);
}

function ouvrirFiche(id: string): void {
  const n = noeuds.find((x) => String(x.id) === id);
  if (!n) return;
  const fiche = $<HTMLDialogElement>("fiche");
  $("fiche-titre").textContent = n.titre;
  rendre($("fiche-explication"), n.explication);
  // Dans la fiche d'une notion, son propre nom n'a pas à renvoyer vers elle-même.
  $("fiche-explication").querySelectorAll(`button.notion[data-noeud="${n.id}"]`).forEach((b) => b.replaceWith(b.textContent ?? ""));
  if (!fiche.open) fiche.showModal();
  fiche.scrollTop = 0;
}

/** Remplace la liste des nœuds, et relie leurs noms dans la discussion déjà affichée. */
export function majNoeuds(nouveaux: Noeud[]): void {
  noeuds = nouveaux;
  $("compte").textContent = noeuds.length ? `(${noeuds.length})` : "";
  $("aucun").hidden = noeuds.length > 0;
  const liste = $("liste");
  liste.textContent = "";
  for (const n of noeuds) {
    const bouton = document.createElement("button");
    bouton.type = "button";
    bouton.dataset.noeud = String(n.id);
    bouton.textContent = n.titre;
    liste.appendChild(document.createElement("li")).appendChild(bouton);
  }
  $("fil").querySelectorAll(".bulle.tuteur").forEach(relier);
}

export function brancherNoeuds(): void {
  const fiche = $<HTMLDialogElement>("fiche");
  document.addEventListener("click", (e) => {
    const cible = (e.target as Element).closest<HTMLElement>("[data-noeud]");
    if (cible?.dataset.noeud) ouvrirFiche(cible.dataset.noeud);
  });
  $("fiche-fermer").addEventListener("click", () => fiche.close());
  fiche.addEventListener("click", (e) => { if (e.target === fiche) fiche.close(); });
}
