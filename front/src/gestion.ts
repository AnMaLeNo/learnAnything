// La page de gestion, pour le propriétaire : qui se sert de l'appli, combien, et avec quelles limites.

import { type Gestion, api } from "./api";
import { $ } from "./dom";

const dollars = (x: number): string => x.toLocaleString("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 }) + " $";
const minutes = (x: number): string => x.toLocaleString("fr-FR", { maximumFractionDigits: 1 }) + " min";
const nombre = (champ: HTMLInputElement): number | null => (champ.value === "" ? null : Number(champ.value));

function panne(e: Error | null): void {
  $("panne").hidden = !e;
  $("panne").textContent = e ? e.message : "";
}

/** Envoie un réglage, puis redessine la page avec ce que le serveur a retenu. */
async function regler(chemin: string, corps: unknown): Promise<void> {
  try {
    afficher(await api<Gestion>(chemin, corps));
    panne(null);
  } catch (e) {
    panne(e as Error);
  }
}

/** Une case : ce qui a été consommé, et « limite atteinte » quand c'est le cas. */
function consomme(cellule: HTMLTableCellElement, texte: string, atteinte: boolean): void {
  cellule.textContent = texte;
  if (!atteinte) return;
  cellule.append(" ");
  const marque = cellule.appendChild(document.createElement("span"));
  marque.className = "atteinte";
  marque.textContent = "limite atteinte";
}

function afficher(g: Gestion): void {
  $("reprise").textContent = g.reprise;
  $<HTMLInputElement>("defaut-dollars").value = String(g.limite);
  $<HTMLInputElement>("defaut-minutes").value = String(g.limite_dictee);
  $("mois").textContent = "· " + new Date(g.mois + "-01").toLocaleDateString("fr-FR", { month: "long", year: "numeric" });
  $("portail").hidden = !g.portail;
  if (g.portail) {
    $<HTMLAnchorElement>("portail-lien").href = g.portail;
    $("portail-lien").textContent = g.portail.replace(/^https:\/\//, "");
  }
  const corps = $<HTMLTableSectionElement>("personnes");
  corps.textContent = "";
  const colonnes = [...document.querySelectorAll("thead th")].map((th) => th.textContent ?? "");
  // Sur un téléphone, chaque personne est une carte : chaque case y porte le nom de sa colonne.
  const nommer = (rang: HTMLTableRowElement): void => {
    [...rang.cells].forEach((cellule, i) => { cellule.dataset.colonne = colonnes[i]; });
  };
  for (const p of g.personnes) {
    const rang = corps.insertRow();
    rang.insertCell().textContent = p.email;
    rang.insertCell().textContent = String(p.parcours);
    consomme(rang.insertCell(), dollars(p.dollars), p.bloquee);
    if (p.proprietaire) {
      rang.insertCell().textContent = "Sans limite";
      consomme(rang.insertCell(), minutes(p.minutes), false);
      rang.insertCell().textContent = "Sans limite";
      rang.insertCell();
      nommer(rang);
      continue;
    }
    // Les deux champs de la ligne appartiennent au formulaire de sa dernière case.
    const champ = (cellule: HTMLTableCellElement, valeur: number | null, defaut: number, pas: string, nom: string): HTMLInputElement => {
      const c = cellule.appendChild(document.createElement("input"));
      Object.assign(c, { type: "number", min: "0", step: pas, inputMode: "decimal", id: `${nom}-${p.id}` });
      c.setAttribute("form", `limites-${p.id}`);
      c.placeholder = String(defaut);
      c.value = valeur === null ? "" : String(valeur);
      c.setAttribute("aria-label", `Limite de ${nom} de ${p.email}`);
      return c;
    };
    const enDollars = champ(rang.insertCell(), p.limite, g.limite, "0.5", "tuteur");
    consomme(rang.insertCell(), minutes(p.minutes), p.sans_dictee);
    const enMinutes = champ(rang.insertCell(), p.limite_dictee, g.limite_dictee, "1", "dictee");
    const formulaire = rang.insertCell().appendChild(document.createElement("form"));
    formulaire.id = `limites-${p.id}`;
    const bouton = formulaire.appendChild(document.createElement("button"));
    bouton.type = "submit";
    bouton.textContent = "OK";
    nommer(rang);
    formulaire.addEventListener("submit", (e) => {
      e.preventDefault();
      void regler(`api/gestion/personnes/${p.id}/limites`, { dollars: nombre(enDollars), minutes: nombre(enMinutes) });
    });
  }
}

$("defaut").addEventListener("submit", (e) => {
  e.preventDefault();
  void regler("api/gestion/limites", {
    dollars: nombre($<HTMLInputElement>("defaut-dollars")),
    minutes: nombre($<HTMLInputElement>("defaut-minutes")),
  });
});

api<Gestion>("api/gestion").then(afficher).catch(panne);
