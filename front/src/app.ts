// L'appli : une discussion avec le tuteur, et les nœuds (les notions apprises).

import "katex/dist/katex.min.css";

import { type Resume, api } from "./api";
import { arreterLeMicro, brancherDictee, dicteeEnCours } from "./dictee";
import { envoyer, lireCompte, majEnvoyer, montrer, ouvrir, presDuBas } from "./discussion";
import { $, tactile } from "./dom";
import { brancherEcran } from "./ecran";
import { etat } from "./etat";
import { brancherNoeuds } from "./noeuds";

const saisie = $<HTMLTextAreaElement>("texte");
const choix = $<HTMLSelectElement>("choix");
const depart = $<HTMLInputElement>("depart");
const depuisNotions = $<HTMLInputElement>("depuis-notions");

// « Partir de mes notions » remplace le point de départ écrit : le tuteur part de ce qui est appris ailleurs.
function majDepart(): void {
  depart.hidden = depuisNotions.checked;
  depart.required = !depuisNotions.checked;
}

async function demarrer(): Promise<void> {
  await lireCompte();
  const { parcours } = await api<{ parcours: Resume[] }>("api/parcours");
  choix.textContent = "";
  for (const p of parcours) choix.add(new Option(p.nom, p.id));
  choix.hidden = !parcours.length;
  $("annuler").hidden = !parcours.length;
  // La case ne se propose qu'à qui a déjà appris quelque chose, et elle n'est jamais cochée d'avance.
  const apprises = parcours.reduce((somme, p) => somme + p.noeuds, 0);
  $("depuis-notions-ligne").hidden = !apprises;
  $("depuis-notions-detail").textContent =
    `tu pars de ce que tu as appris dans tes autres parcours (${apprises} notion${apprises > 1 ? "s" : ""}), sans autre point de départ`;
  depuisNotions.checked = false;
  majDepart();
  if (!parcours.length) return montrer(true);
  const memoire = localStorage.getItem("parcours");
  await ouvrir(parcours.find((p) => p.id === memoire)?.id ?? parcours[parcours.length - 1].id);
}

// ------------------------------------------------------------------ Les parcours

choix.addEventListener("change", () => void ouvrir(choix.value));
depuisNotions.addEventListener("change", majDepart);
$("nouveau").addEventListener("click", () => { montrer(true); $("nom").focus(); });
$("annuler").addEventListener("click", () => montrer(false));
$("creation").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("creation-erreur").hidden = true;
  try {
    const cree = await api<Resume>("api/parcours", {
      nom: $<HTMLInputElement>("nom").value,
      objectif: $<HTMLTextAreaElement>("objectif").value,
      depart: depart.value,
      depuis_notions: depuisNotions.checked,
    });
    localStorage.setItem("parcours", cree.id);
    await demarrer();
    // Le tuteur ouvre la marche : il commence par le point de départ.
    void envoyer("Commençons.");
  } catch (erreur) {
    $("creation-erreur").textContent = (erreur as Error).message;
    $("creation-erreur").hidden = false;
  }
});

// ------------------------------------------------------------------ La saisie

// Mesurer la saisie la replie un instant sur une ligne : la discussion s'allonge puis raccourcit, et
// des navigateurs y perdent sa position (elle glisse sous la saisie à chaque frappe). On la lui
// rend : en bas si elle y était, sinon là où la personne l'avait remontée.
const fil = $("fil");
const ajuster = (): void => {
  const haut = fil.scrollTop;
  const enBas = presDuBas();
  saisie.style.height = "auto";
  saisie.style.height = saisie.scrollHeight + 2 + "px";
  fil.scrollTop = enBas ? fil.scrollHeight : haut;
};
saisie.addEventListener("input", ajuster);

// Entrée va toujours à la ligne : seul le bouton envoie, pour qu'un message ne parte pas par réflexe.
function envoyerSaisie(): void {
  const texte = saisie.value.trim();
  if (!texte || etat.occupe || etat.bloquee || !etat.courant) return;
  saisie.value = "";
  ajuster();
  if (tactile()) saisie.blur(); // le clavier se range : la réponse a tout l'écran pour se lire
  void envoyer(texte);
}

$("saisie").addEventListener("submit", (e) => {
  e.preventDefault();
  if (etat.occupe || etat.bloquee || !etat.courant) return;
  // Pendant une dictée, « Envoyer » arrête le micro, attend la transcription, puis envoie le tout.
  if (dicteeEnCours()) {
    etat.envoiApresDictee = true;
    majEnvoyer();
    arreterLeMicro();
    return;
  }
  envoyerSaisie();
});

brancherDictee((transcrite) => {
  // « Envoyer » avait été demandé pendant la dictée : le message part maintenant. Si la transcription
  // a échoué, il reste dans la zone de saisie : ce qui a été dit ne doit pas se perdre sans qu'on le voie.
  const envoyerMaintenant = etat.envoiApresDictee && transcrite;
  etat.envoiApresDictee = false;
  majEnvoyer();
  if (envoyerMaintenant) envoyerSaisie();
  lireCompte().catch(() => {}); // cette dictée a pu finir les minutes du mois
});

// ------------------------------------------------------------------ Le reste de la page

brancherNoeuds();
brancherEcran();
document.addEventListener("click", (e) => {
  if (!(e.target as Element).closest("#moi")) $<HTMLDetailsElement>("moi").open = false;
});

demarrer().catch((e: Error) => {
  $("panne").hidden = false;
  // Une erreur du navigateur (TypeError) : le serveur est injoignable. Sinon, c'est lui qui dit ce qui ne va pas.
  $("panne").textContent = e instanceof TypeError ? `Le serveur ne répond pas : ${e.message}` : e.message;
});
