// La discussion avec le tuteur : les bulles, et sa réponse qui s'écrit au fil de l'eau.

import { type Evenement, type Message, type Moi, type Parcours, Refus, api, refus } from "./api";
import { $ } from "./dom";
import { etat } from "./etat";
import { majNoeuds, rendre, trouverNoeud } from "./noeuds";

const fil = $("fil");
const micro = $<HTMLButtonElement>("micro");

export const majEnvoyer = (): void => {
  $<HTMLButtonElement>("envoyer").disabled = etat.occupe || etat.bloquee || etat.envoiApresDictee;
};

/** Ce qu'il reste de la discussion sous ce qu'elle montre. */
const reste = (): number => fil.scrollHeight - fil.scrollTop - fil.clientHeight;
const PRES = 120; // en dessous, la discussion est tenue pour être à sa fin
const presDuBas = (): boolean => reste() < PRES;

// Quand la discussion change de hauteur (le clavier s'ouvre, la saisie grandit), elle garde sa
// distance à sa fin si elle en était près : le dernier message ne passe pas sous le clavier.
let hauteur = fil.clientHeight;
new ResizeObserver(() => {
  const avant = reste() - (hauteur - fil.clientHeight); // sa distance à la fin avant de changer de hauteur
  hauteur = fil.clientHeight;
  if (avant < PRES) fil.scrollTop = fil.scrollHeight - fil.clientHeight - Math.max(0, avant);
}).observe(fil);

/**
 * Fait un changement qui touche à la hauteur de la discussion sans qu'elle perde sa place : près de
 * sa fin, elle en garde sa distance ; plus haut, elle ne bouge pas.
 */
export function sansBouger(changer: () => void): void {
  const haut = fil.scrollTop;
  const bas = reste();
  changer();
  fil.scrollTop = bas < PRES ? fil.scrollHeight - fil.clientHeight - bas : haut;
  hauteur = fil.clientHeight;
}

function poser<T extends HTMLElement>(element: T): T {
  const suivre = presDuBas();
  const attente = fil.querySelector(".attente");
  if (attente) fil.insertBefore(element, attente);
  else fil.appendChild(element);
  if (suivre) fil.scrollTop = fil.scrollHeight;
  return element;
}

function bulle(role: "eleve" | "tuteur" | "erreur", texte: string): HTMLDivElement {
  const div = document.createElement("div");
  div.className = `bulle ${role}` + (role === "tuteur" ? " rendu" : "");
  if (role === "tuteur") rendre(div, texte);
  else div.textContent = texte;
  return poser(div);
}

function pastille(outil: string, entree: { titre?: string }): void {
  if (outil !== "creer_noeud") return;
  const bouton = document.createElement("button");
  bouton.type = "button";
  bouton.className = "pastille";
  bouton.textContent = "＋ " + (entree.titre || "");
  const n = trouverNoeud(entree.titre);
  if (n) bouton.dataset.noeud = String(n.id);
  poser(bouton);
}

function afficherMessage(m: Message): void {
  if (m.role === "outil") pastille(m.outil, m.entree || {});
  else bulle(m.role, m.texte);
}

function attendre(oui: boolean): void {
  etat.occupe = oui;
  majEnvoyer();
  const actuelle = fil.querySelector(".attente");
  if (oui && !actuelle) {
    const div = document.createElement("div");
    div.className = "attente";
    div.textContent = "Le tuteur réfléchit";
    fil.appendChild(div);
    fil.scrollTop = fil.scrollHeight;
  } else if (!oui && actuelle) actuelle.remove();
}

/** Montre la discussion, ou le formulaire d'un nouveau parcours. */
export function montrer(creation: boolean): void {
  $("creation").hidden = !creation;
  $("vues").hidden = creation;
  $("notions").hidden = creation;
}

/** Ouvre un parcours : sa discussion, ses nœuds, et s'il est en train de répondre. */
export async function ouvrir(identifiant: string, avertissement?: string): Promise<void> {
  etat.courant = identifiant;
  localStorage.setItem("parcours", identifiant);
  $<HTMLSelectElement>("choix").value = identifiant;
  const p = await api<Parcours>(`api/parcours/${identifiant}`);
  if (etat.courant !== identifiant) return;
  montrer(false);
  fil.textContent = "";
  $("cadre-objectif").textContent = p.objectif;
  $("cadre-depart").textContent = p.depuis_notions ? "Mes notions : ce que j'ai appris dans mes autres parcours." : p.depart;
  majNoeuds(p.noeuds);
  p.messages.forEach(afficherMessage);
  attendre(p.en_cours);
  fil.scrollTop = fil.scrollHeight;
  // Le tuteur répond sans qu'on suive sa réponse (la page vient d'être rouverte) : on redemande jusqu'à la fin.
  if (p.en_cours) setTimeout(() => { if (etat.courant === identifiant && etat.occupe) void resynchroniser(identifiant); }, 2500);
  else if (avertissement) bulle("erreur", avertissement);
}

/** Relit l'état d'un parcours après une liaison perdue, et réessaie tant que le serveur est injoignable. */
async function resynchroniser(parcours: string, avertissement?: string): Promise<void> {
  if (parcours !== etat.courant) return;
  try {
    await ouvrir(parcours, avertissement);
  } catch (e) {
    if (e instanceof Refus) {
      attendre(false);
      bulle("erreur", e.message);
    } else setTimeout(() => void resynchroniser(parcours, avertissement), 3000);
  }
}

/** Qui est connecté, et ce qu'il peut encore faire ce mois-ci. */
export async function lireCompte(): Promise<void> {
  const moi = await api<Moi>("api/moi");
  etat.bloquee = moi.bloquee;
  $("limite").hidden = !moi.bloquee;
  $("limite").textContent = moi.message || "";
  majEnvoyer();
  micro.hidden = moi.bloquee || !moi.dictee || !navigator.mediaDevices || !window.MediaRecorder;
  // Seul sur sa machine, sans portier, il n'y a ni compte à montrer ni gestion à faire.
  $("moi").hidden = !moi.deconnexion;
  $("moi-adresse").textContent = moi.email;
  $("moi-gestion").hidden = !moi.proprietaire;
  $("moi-dictee").hidden = !moi.message_dictee;
  $("moi-dictee").textContent = moi.message_dictee || "";
  $("moi-sortie").hidden = !moi.deconnexion;
  if (moi.deconnexion) $<HTMLAnchorElement>("moi-sortie").href = moi.deconnexion;
}

// Pendant une réponse, le serveur donne un signe de vie au moins toutes les 5 secondes. Passé ce délai
// sans rien recevoir (téléphone verrouillé, changement de réseau : la liaison meurt sans prévenir),
// la page la tient pour morte.
const SILENCE_MAX = 12_000; // millisecondes
const REPRISES_MAX = 20; // tentatives de suite sans rien recevoir avant de renoncer à reprendre le fil
/** La liaison de la réponse en cours. */
let flux: { liaison: AbortController; dernierSigne: number } | null = null;

// Au retour sur la page ou du réseau, on n'attend pas le délai : si la liaison ne donne plus signe
// de vie, on la coupe, et la réponse reprend aussitôt là où elle s'était arrêtée.
function reveiller(): void {
  if (flux && document.visibilityState === "visible" && Date.now() - flux.dernierSigne > 2000) flux.liaison.abort();
}
document.addEventListener("visibilitychange", reveiller);
window.addEventListener("online", reveiller);

/** Envoie un message au tuteur et affiche sa réponse à mesure qu'elle arrive. */
export async function envoyer(texte: string): Promise<void> {
  const parcours = etat.courant;
  if (!parcours) return;
  bulle("eleve", texte);
  fil.scrollTop = fil.scrollHeight;
  attendre(true);
  let enCours: HTMLDivElement | null = null; // la bulle du tuteur en train de s'écrire
  let ecrit = "";
  let dessin = 0;
  let termine = false; // le serveur a dit que le tour était fini
  const traiter = (e: Evenement): void => {
    if (e.type === "termine") termine = true;
    if (parcours !== etat.courant) return;
    if (e.type === "texte") {
      ecrit += e.texte;
      enCours = enCours || bulle("tuteur", "");
      // Au plus un rendu par image : le texte arrive par petits morceaux.
      dessin = dessin || requestAnimationFrame(() => {
        dessin = 0;
        if (!enCours) return;
        const suivre = presDuBas();
        rendre(enCours, ecrit);
        if (suivre) fil.scrollTop = fil.scrollHeight;
      });
    } else if (e.type === "message") {
      rendre(enCours || bulle("tuteur", ""), e.texte);
      enCours = null;
      ecrit = "";
    } else if (e.type === "outil") {
      if (e.noeuds) majNoeuds(e.noeuds);
      pastille(e.outil, e.entree || {});
    } else if (e.type === "erreur") {
      bulle("erreur", e.message);
    }
  };

  // Chaque événement de la réponse porte un numéro. Si la liaison se perd, le tour continue sur le
  // serveur : on en rouvre une en demandant la suite à partir du dernier numéro reçu, et le texte
  // reprend où il s'était arrêté, sans rien perdre ni répéter.
  let suivant = 0; // le numéro du prochain événement attendu
  let envoye = false; // le serveur a reçu le message
  let essais = 0;
  let refuse: string | undefined; // ce que le serveur a refusé, à montrer
  while (!termine && parcours === etat.courant) {
    const liaison = new AbortController();
    const ici = (flux = { liaison, dernierSigne: Date.now() });
    const veille = setInterval(() => { if (Date.now() - ici.dernierSigne > SILENCE_MAX) liaison.abort(); }, 1000);
    try {
      const reponse = envoye
        ? await fetch(`api/parcours/${parcours}/flux?depuis=${suivant}`, { signal: liaison.signal })
        : await fetch(`api/parcours/${parcours}/messages`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ texte }),
            signal: liaison.signal,
          });
      if (reponse.status === 204) break; // plus de réponse en cours : elle est finie, on relira le parcours
      if (!reponse.ok) throw await refus(reponse);
      envoye = true;
      const lecteur = reponse.body!.getReader();
      const decodeur = new TextDecoder();
      let tampon = "";
      for (;;) {
        const { value, done } = await lecteur.read();
        if (done) break;
        ici.dernierSigne = Date.now();
        essais = 0;
        tampon += decodeur.decode(value, { stream: true });
        let coupe: number;
        while ((coupe = tampon.indexOf("\n\n")) >= 0) {
          const bloc = tampon.slice(0, coupe);
          tampon = tampon.slice(coupe + 2);
          let numero: number | null = null;
          for (const ligne of bloc.split("\n")) {
            if (ligne.startsWith("id: ")) numero = Number(ligne.slice(4));
            else if (ligne.startsWith("data: ")) {
              traiter(JSON.parse(ligne.slice(6)) as Evenement);
              if (numero !== null) suivant = numero + 1;
            }
          }
        }
      }
      // Un flux qui s'arrête sans que le serveur ait dit « terminé » a été coupé en route : on reprend.
    } catch (e) {
      if (e instanceof Refus) {
        refuse = e.message;
        break;
      }
      if (!envoye) {
        // Parti on ne sait où avant toute réponse : on relit le parcours, et on le dit si ce n'est pas nous qui avons coupé.
        if (!liaison.signal.aborted) refuse = (e as Error).message;
        break;
      }
    } finally {
      clearInterval(veille);
    }
    if (termine || ++essais > REPRISES_MAX) break;
    await new Promise((suite) => setTimeout(suite, Math.min(300 * essais, 3000)));
  }
  flux = null;
  if (parcours === etat.courant) {
    if (termine) attendre(false);
    else await resynchroniser(parcours, refuse); // refusée, finie sans nous, ou fil perdu : on relit tout
  }
  lireCompte().catch(() => {}); // ce tour a pu faire atteindre la limite du mois
}
