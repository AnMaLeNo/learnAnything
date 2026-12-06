"use strict";
// Le front de learnAnything : une discussion avec le tuteur, et les nœuds (les notions apprises).
// Le rendu du Markdown est écrit ici ; les formules sont affichées par KaTeX (front/vendor/katex).

const $ = (id) => document.getElementById(id);
const fil = $("fil");
let courant = null; // identifiant du parcours ouvert
let noeuds = []; // ses nœuds
let occupe = false; // le tuteur est en train de répondre
let bloquee = false; // la personne a atteint sa limite du mois : elle relit, mais n'envoie plus rien
let envoiApresDictee = false; // « Envoyer » a été demandé pendant une dictée : le message part dès qu'elle est transcrite
const majEnvoyer = () => { $("envoyer").disabled = occupe || bloquee || envoiApresDictee; };

// ---------------------------------------------------------------- Markdown

const echapper = (s) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function formule(tex, bloc) {
  if (!window.katex) return echapper(bloc ? `$$${tex}$$` : `$${tex}$`);
  const html = window.katex.renderToString(tex.trim(), { displayMode: bloc, throwOnError: false });
  return bloc ? `<span class="formule">${html}</span>` : html;
}

function enLigne(brut, formules) {
  const codes = [];
  let s = echapper(brut).replace(/`([^`]+)`/g, (_, c) => {
    codes.push(c);
    return `\u0000${codes.length - 1}\u0000`;
  });
  s = s
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*\w])\*([^*\s][^*]*?)\*(?!\w)/g, "$1<em>$2</em>");
  return s
    .replace(/\u0000(\d+)\u0000/g, (_, i) => `<code>${codes[i]}</code>`)
    .replace(/\u0001(\d+)\u0001/g, (_, i) => formules[i]);
}

const PUCE = /^\s*[-*•]\s+(.*)$/;
const NUMERO = /^\s*(\d+)[.)]\s+(.*)$/;
const cellules = (ligne) => ligne.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());

function blocs(lignes, f) {
  const html = [];
  let i = 0;
  while (i < lignes.length) {
    const ligne = lignes[i];
    if (!ligne.trim()) { i++; continue; }
    if (/^\s*```/.test(ligne)) {
      const code = [];
      for (i++; i < lignes.length && !/^\s*```/.test(lignes[i]); i++) code.push(lignes[i]);
      i++;
      html.push(`<pre><code>${echapper(code.join("\n"))}</code></pre>`);
      continue;
    }
    const titre = /^(#{1,6})\s+(.*)$/.exec(ligne);
    if (titre) {
      const rang = Math.min(titre[1].length + 1, 4);
      html.push(`<h${rang}>${enLigne(titre[2], f)}</h${rang}>`);
      i++;
      continue;
    }
    if (/^\s*([-*_])\1{2,}\s*$/.test(ligne)) { html.push("<hr>"); i++; continue; }
    if (/^\s*>/.test(ligne)) {
      const cite = [];
      for (; i < lignes.length && /^\s*>/.test(lignes[i]); i++) cite.push(lignes[i].replace(/^\s*>\s?/, ""));
      html.push(`<blockquote>${blocs(cite, f)}</blockquote>`);
      continue;
    }
    if (/^\s*\|/.test(ligne) && /^\s*\|?[\s:|-]+\|[\s:|-]*$/.test(lignes[i + 1] || "")) {
      const tete = cellules(ligne);
      const rangs = [];
      for (i += 2; i < lignes.length && /^\s*\|/.test(lignes[i]); i++) rangs.push(cellules(lignes[i]));
      html.push(
        `<table><thead><tr>${tete.map((c) => `<th>${enLigne(c, f)}</th>`).join("")}</tr></thead><tbody>` +
          rangs.map((r) => `<tr>${r.map((c) => `<td>${enLigne(c, f)}</td>`).join("")}</tr>`).join("") +
          "</tbody></table>"
      );
      continue;
    }
    const liste = PUCE.test(ligne) ? PUCE : NUMERO.test(ligne) ? NUMERO : null;
    if (liste) {
      const debut = liste === NUMERO ? NUMERO.exec(ligne)[1] : null;
      const elements = [];
      for (; i < lignes.length; i++) {
        const m = liste.exec(lignes[i]);
        if (m) elements.push(m[m.length - 1]);
        else if (lignes[i].trim() && /^\s+/.test(lignes[i])) elements[elements.length - 1] += "\n" + lignes[i].trim();
        else if (!lignes[i].trim() && liste.test(lignes[i + 1] || "")) continue;
        else break;
      }
      const corps = elements.map((e) => `<li>${enLigne(e, f).replace(/\n/g, "<br>")}</li>`).join("");
      html.push(debut ? `<ol start="${debut}">${corps}</ol>` : `<ul>${corps}</ul>`);
      continue;
    }
    const paragraphe = [];
    for (; i < lignes.length && lignes[i].trim(); i++) {
      const l = lignes[i];
      if (paragraphe.length && (/^\s*(```|#{1,6}\s|>|\|)/.test(l) || PUCE.test(l) || NUMERO.test(l))) break;
      paragraphe.push(l);
    }
    html.push(`<p>${paragraphe.map((l) => enLigne(l, f)).join("<br>")}</p>`);
  }
  return html.join("");
}

function markdown(texte) {
  // Les formules sont mises de côté avant tout le reste, pour que leurs symboles
  // (*, _, |, <) ne soient pas pris pour du Markdown ou du HTML.
  const formules = [];
  const garder = (tex, bloc) => {
    formules.push(formule(tex, bloc));
    return `\u0001${formules.length - 1}\u0001`;
  };
  const source = texte
    .replace(/\r/g, "")
    .replace(/\$\$([\s\S]+?)\$\$/g, (_, t) => garder(t, true))
    .replace(/\\\[([\s\S]+?)\\\]/g, (_, t) => garder(t, true))
    .replace(/\\\(([\s\S]+?)\\\)/g, (_, t) => garder(t, false))
    .replace(/\$(?!\s)([^$\n]+?)(?<!\s)\$/g, (_, t) => garder(t, false));
  return blocs(source.split("\n"), formules);
}

// Dans un texte rendu, le nom de chaque notion apprise devient un bouton qui rouvre son explication.
function relier(element) {
  element.querySelectorAll("button.notion").forEach((b) => b.replaceWith(b.textContent));
  element.normalize();
  if (!noeuds.length) return;
  const parTitre = new Map(noeuds.map((n) => [n.titre.toLowerCase(), n]));
  const titres = [...parTitre.keys()].sort((a, b) => b.length - a.length);
  const motif = new RegExp(
    `(?<![\\p{L}\\p{N}])(${titres.map((t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})(s?)(?![\\p{L}\\p{N}])`,
    "giu"
  );
  const marcheur = document.createTreeWalker(element, NodeFilter.SHOW_TEXT, {
    acceptNode: (t) => (t.parentElement.closest("code, pre, .katex, button") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const textes = [];
  while (marcheur.nextNode()) textes.push(marcheur.currentNode);
  for (const t of textes) {
    const morceaux = [];
    let fin = 0;
    for (const m of t.data.matchAll(motif)) {
      morceaux.push(t.data.slice(fin, m.index));
      const bouton = document.createElement("button");
      bouton.type = "button";
      bouton.className = "notion";
      bouton.dataset.noeud = parTitre.get(m[1].toLowerCase()).id;
      bouton.textContent = m[0];
      morceaux.push(bouton);
      fin = m.index + m[0].length;
    }
    if (morceaux.length) t.replaceWith(...morceaux, t.data.slice(fin));
  }
}

function rendre(element, texte) {
  element.innerHTML = markdown(texte);
  relier(element);
}

// ------------------------------------------------------------------ Nœuds

function ouvrirFiche(id) {
  const n = noeuds.find((x) => String(x.id) === String(id));
  if (!n) return;
  $("fiche-titre").textContent = n.titre;
  rendre($("fiche-explication"), n.explication);
  // Dans la fiche d'une notion, son propre nom n'a pas à renvoyer vers elle-même.
  $("fiche-explication").querySelectorAll(`button.notion[data-noeud="${n.id}"]`).forEach((b) => b.replaceWith(b.textContent));
  if (!$("fiche").open) $("fiche").showModal();
  $("fiche").scrollTop = 0;
}

function majNoeuds(nouveaux) {
  noeuds = nouveaux;
  $("compte").textContent = noeuds.length ? `(${noeuds.length})` : "";
  $("aucun").hidden = noeuds.length > 0;
  const liste = $("liste");
  liste.textContent = "";
  for (const n of noeuds) {
    const bouton = document.createElement("button");
    bouton.type = "button";
    bouton.dataset.noeud = n.id;
    bouton.textContent = n.titre;
    liste.appendChild(document.createElement("li")).appendChild(bouton);
  }
  fil.querySelectorAll(".bulle.tuteur").forEach(relier);
}

document.addEventListener("click", (e) => {
  const cible = e.target.closest("[data-noeud]");
  if (cible) ouvrirFiche(cible.dataset.noeud);
});
$("fiche-fermer").addEventListener("click", () => $("fiche").close());
$("fiche").addEventListener("click", (e) => { if (e.target === $("fiche")) $("fiche").close(); });

// -------------------------------------------------------------- Discussion

const presDuBas = () => fil.scrollHeight - fil.scrollTop - fil.clientHeight < 120;

function poser(element) {
  const suivre = presDuBas();
  const attente = fil.querySelector(".attente");
  if (attente) fil.insertBefore(element, attente);
  else fil.appendChild(element);
  if (suivre) fil.scrollTop = fil.scrollHeight;
  return element;
}

function bulle(role, texte) {
  const div = document.createElement("div");
  div.className = `bulle ${role}` + (role === "tuteur" ? " rendu" : "");
  if (role === "tuteur") rendre(div, texte);
  else div.textContent = texte;
  return poser(div);
}

function pastille(outil, entree) {
  if (outil !== "creer_noeud") return;
  const bouton = document.createElement("button");
  bouton.type = "button";
  bouton.className = "pastille";
  bouton.textContent = "＋ " + (entree.titre || "");
  const n = noeuds.find((x) => x.titre === entree.titre);
  if (n) bouton.dataset.noeud = n.id;
  poser(bouton);
}

function afficherMessage(m) {
  if (m.role === "eleve" || m.role === "tuteur" || m.role === "erreur") bulle(m.role, m.texte);
  else if (m.role === "outil") pastille(m.outil, m.entree || {});
}

function attendre(oui) {
  occupe = oui;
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

// Pendant une réponse, le serveur donne un signe de vie au moins toutes les 5 secondes. Passé ce délai
// sans rien recevoir (téléphone verrouillé, changement de réseau : la liaison meurt sans prévenir),
// la page la tient pour morte.
const SILENCE_MAX = 12_000; // millisecondes
const REPRISES_MAX = 20; // tentatives de suite sans rien recevoir avant de renoncer à reprendre le fil
let flux = null; // la liaison de la réponse en cours : { liaison, dernierSigne }

class Refus extends Error {} // le serveur a répondu, et c'est non : inutile de réessayer

// Au retour sur la page ou du réseau, on n'attend pas le délai : si la liaison ne donne plus signe
// de vie, on la coupe, et la réponse reprend aussitôt là où elle s'était arrêtée.
function reveiller() {
  if (flux && document.visibilityState === "visible" && Date.now() - flux.dernierSigne > 2000) flux.liaison.abort();
}
document.addEventListener("visibilitychange", reveiller);
window.addEventListener("online", reveiller);

async function envoyer(texte) {
  const parcours = courant;
  bulle("eleve", texte);
  fil.scrollTop = fil.scrollHeight;
  attendre(true);
  let enCours = null; // la bulle du tuteur en train de s'écrire
  let ecrit = "";
  let dessin = 0;
  let termine = false; // le serveur a dit que le tour était fini
  const traiter = (e) => {
    if (e.type === "termine") termine = true;
    if (parcours !== courant) return;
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
  while (!termine && parcours === courant) {
    const liaison = new AbortController();
    flux = { liaison, dernierSigne: Date.now() };
    const ici = flux;
    const veille = setInterval(() => { if (Date.now() - ici.dernierSigne > SILENCE_MAX) liaison.abort(); }, 1000);
    try {
      const reponse = envoye
        ? await fetch(`api/parcours/${parcours}/flux?depuis=${suivant}`, { signal: liaison.signal })
        : await fetch(`api/parcours/${parcours}/messages`, {
            method: "POST",
            headers: { "Content-Type": "application/json", "X-Flux": "numerote" },
            body: JSON.stringify({ texte }),
            signal: liaison.signal,
          });
      if (reponse.status === 204) break; // plus de réponse en cours : elle est finie, on relira le parcours
      if (!reponse.ok) throw new Refus((await reponse.json()).erreur || `Erreur ${reponse.status}`);
      envoye = true;
      const lecteur = reponse.body.getReader();
      const decodeur = new TextDecoder();
      let tampon = "";
      for (;;) {
        const { value, done } = await lecteur.read();
        if (done) break;
        ici.dernierSigne = Date.now();
        essais = 0;
        tampon += decodeur.decode(value, { stream: true });
        let coupe;
        while ((coupe = tampon.indexOf("\n\n")) >= 0) {
          const bloc = tampon.slice(0, coupe);
          tampon = tampon.slice(coupe + 2);
          let numero = null;
          for (const ligne of bloc.split("\n")) {
            if (ligne.startsWith("id: ")) numero = Number(ligne.slice(4));
            else if (ligne.startsWith("data: ")) {
              traiter(JSON.parse(ligne.slice(6)));
              if (numero !== null) suivant = numero + 1;
            }
          }
        }
      }
      // Un flux qui s'arrête sans que le serveur ait dit « terminé » a été coupé en route : on reprend.
    } catch (e) {
      if (e instanceof Refus || (!envoye && !liaison.signal.aborted)) {
        // Refusé, ou parti on ne sait où avant toute réponse : on relit l'état du serveur et on le dit.
        clearInterval(veille);
        flux = null;
        await resynchroniser(parcours, e.message);
        lireCompte().catch(() => {});
        return;
      }
      if (!envoye) break; // coupé par nous avant toute réponse : on relit le parcours
    } finally {
      clearInterval(veille);
    }
    if (termine) break;
    if (++essais > REPRISES_MAX) break;
    await new Promise((suite) => setTimeout(suite, Math.min(300 * essais, 3000)));
  }
  flux = null;
  if (parcours === courant) {
    if (termine) attendre(false);
    else await resynchroniser(parcours); // la réponse a fini sans nous, ou le fil est perdu : on relit tout
  }
  lireCompte().catch(() => {}); // ce tour a pu faire atteindre la limite du mois
}

// ---------------------------------------------------------------- Parcours

async function api(chemin, corps) {
  const reponse = await fetch(chemin, corps === undefined ? {} : {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(corps),
  });
  const donnees = await reponse.json();
  // Un 401 peut venir du proxy, quand la session a expiré : recharger la page ramène à la connexion.
  if (!reponse.ok) throw new Error(donnees.erreur || (reponse.status === 401 ? "Tu n'es plus connecté : recharge la page." : `Erreur ${reponse.status}`));
  return donnees;
}

function montrer(creation) {
  $("creation").hidden = !creation;
  $("vues").hidden = creation;
  $("onglets").hidden = creation;
}

async function ouvrir(identifiant, avertissement) {
  courant = identifiant;
  localStorage.setItem("parcours", identifiant);
  $("choix").value = identifiant;
  const p = await api(`api/parcours/${identifiant}`);
  if (courant !== identifiant) return;
  montrer(false);
  fil.textContent = "";
  $("cadre-objectif").textContent = p.objectif;
  $("cadre-depart").textContent = p.depart;
  majNoeuds(p.noeuds);
  p.messages.forEach(afficherMessage);
  attendre(p.en_cours);
  fil.scrollTop = fil.scrollHeight;
  if (p.en_cours) setTimeout(() => { if (courant === identifiant && occupe) resynchroniser(identifiant); }, 2500);
  else if (avertissement) bulle("erreur", avertissement);
  return p;
}

// Qui est connecté, et ce qu'il peut encore faire ce mois-ci.
async function lireCompte() {
  const moi = await api("api/moi");
  bloquee = moi.bloquee;
  $("limite").hidden = !bloquee;
  $("limite").textContent = moi.message || "";
  majEnvoyer();
  micro.hidden = bloquee || !moi.dictee || !navigator.mediaDevices || !window.MediaRecorder;
  // Seul sur sa machine, sans portier, il n'y a ni compte à montrer ni gestion à faire.
  $("moi").hidden = !moi.deconnexion;
  $("moi-adresse").textContent = moi.email;
  $("moi-gestion").hidden = !moi.proprietaire;
  $("moi-dictee").hidden = !moi.message_dictee;
  $("moi-dictee").textContent = moi.message_dictee || "";
  $("moi-sortie").hidden = !moi.deconnexion;
  if (moi.deconnexion) $("moi-sortie").href = moi.deconnexion;
}

// Relit l'état d'un parcours après une liaison perdue, et réessaie tant que le serveur est injoignable.
async function resynchroniser(parcours, avertissement) {
  if (parcours !== courant) return;
  try {
    await ouvrir(parcours, avertissement);
  } catch (e) {
    if (e instanceof TypeError) setTimeout(() => resynchroniser(parcours, avertissement), 3000);
    else {
      attendre(false);
      bulle("erreur", e.message);
    }
  }
}

async function demarrer() {
  await lireCompte();
  const { parcours } = await api("api/parcours");
  const choix = $("choix");
  choix.textContent = "";
  for (const p of parcours) choix.add(new Option(p.nom, p.id));
  choix.hidden = !parcours.length;
  $("annuler").hidden = !parcours.length;
  if (!parcours.length) return montrer(true);
  const memoire = localStorage.getItem("parcours");
  await ouvrir(parcours.some((p) => p.id === memoire) ? memoire : parcours[parcours.length - 1].id);
}

$("choix").addEventListener("change", (e) => ouvrir(e.target.value));
$("nouveau").addEventListener("click", () => { montrer(true); $("nom").focus(); });
$("annuler").addEventListener("click", () => montrer(false));
$("creation").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("creation-erreur").hidden = true;
  try {
    const cree = await api("api/parcours", {
      nom: $("nom").value,
      objectif: $("objectif").value,
      depart: $("depart").value,
    });
    localStorage.setItem("parcours", cree.id);
    await demarrer();
    // Le tuteur ouvre la marche : il commence par le point de départ.
    envoyer("Commençons.");
  } catch (erreur) {
    $("creation-erreur").textContent = erreur.message;
    $("creation-erreur").hidden = false;
  }
});

for (const bouton of document.querySelectorAll("#onglets button")) {
  bouton.addEventListener("click", () => {
    $("vues").dataset.vue = bouton.dataset.vue;
    for (const b of document.querySelectorAll("#onglets button")) b.classList.toggle("actif", b === bouton);
  });
}

const saisie = $("texte");
const ajuster = () => { saisie.style.height = "auto"; saisie.style.height = saisie.scrollHeight + 2 + "px"; };
saisie.addEventListener("input", ajuster);
// Entrée va toujours à la ligne : seul le bouton envoie, pour qu'un message ne parte pas par réflexe.
function envoyerSaisie() {
  const texte = saisie.value.trim();
  if (!texte || occupe || bloquee || !courant) return;
  saisie.value = "";
  ajuster();
  envoyer(texte);
}
$("saisie").addEventListener("submit", (e) => {
  e.preventDefault();
  if (occupe || bloquee || !courant) return;
  // Pendant une dictée, « Envoyer » arrête le micro, attend la transcription, puis envoie le tout.
  if (prise || micro.dataset.etat === "transcrit") {
    envoiApresDictee = true;
    majEnvoyer();
    if (prise) prise.enregistreur.stop();
    return;
  }
  envoyerSaisie();
});

// ------------------------------------------------------------------ Dictée
// Le micro enregistre la voix, le back la fait transcrire, et le texte se pose dans la zone de
// saisie : on le relit avant de l'envoyer. Un clic pour commencer, un clic pour finir.

const micro = $("micro");
const DICTEE_MAX = 10 * 60; // secondes : un micro oublié s'arrête tout seul
let prise = null; // l'enregistrement en cours : { enregistreur, minuteur }

function noteDictee(message) {
  $("dictee-note").hidden = !message;
  $("dictee-note").textContent = message || "";
}

function etatMicro(etat, temps) {
  micro.dataset.etat = etat; // repos, ecoute ou transcrit
  micro.disabled = etat === "transcrit";
  micro.title = etat === "ecoute" ? "Arrêter et transcrire" : etat === "transcrit" ? "Transcription…" : "Dicter";
  micro.setAttribute("aria-label", micro.title);
  $("micro-temps").textContent = temps || "";
}

async function commencerDictee() {
  noteDictee("");
  micro.disabled = true; // le temps que le navigateur demande l'accord et ouvre le micro
  let flux;
  try {
    flux = await navigator.mediaDevices.getUserMedia({ audio: true });
  } catch (e) {
    micro.disabled = false;
    return noteDictee(e.name === "NotAllowedError"
      ? "Le micro est refusé pour ce site : autorise-le dans les réglages du navigateur."
      : `Pas de micro utilisable : ${e.message}`);
  }
  const genre = ["audio/webm;codecs=opus", "audio/ogg;codecs=opus", "audio/mp4"].find((g) => MediaRecorder.isTypeSupported(g));
  const enregistreur = new MediaRecorder(flux, genre ? { mimeType: genre } : {});
  const morceaux = [];
  const debut = Date.now();
  enregistreur.addEventListener("dataavailable", (e) => { if (e.data.size) morceaux.push(e.data); });
  enregistreur.addEventListener("stop", () => {
    flux.getTracks().forEach((piste) => piste.stop()); // rend le micro : le témoin du navigateur s'éteint
    clearInterval(prise.minuteur);
    prise = null;
    transcrireDictee(new Blob(morceaux, { type: enregistreur.mimeType || genre || "audio/webm" }), (Date.now() - debut) / 1000);
  });
  const minuteur = setInterval(() => {
    const s = Math.floor((Date.now() - debut) / 1000);
    if (s >= DICTEE_MAX) {
      // Ce qui a été dit jusque-là est transcrit, comme après un clic.
      noteDictee("Le micro s'est arrêté tout seul au bout de 10 minutes.");
      return enregistreur.stop(); // transcrit, mais pas envoyé : personne ne l'a demandé
    }
    etatMicro("ecoute", `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`);
  }, 500);
  prise = { enregistreur, minuteur };
  etatMicro("ecoute", "0:00");
  enregistreur.start();
}

async function transcrireDictee(audio, duree) {
  let transcrite = !audio.size; // un enregistrement vide n'a rien à transcrire
  if (audio.size && courant) {
    etatMicro("transcrit");
    try {
      const reponse = await fetch(`api/parcours/${courant}/transcription`, {
        method: "POST",
        headers: { "Content-Type": audio.type, "X-Duree": duree.toFixed(1) },
        body: audio,
      });
      const donnees = await reponse.json();
      if (reponse.status === 429) noteDictee(donnees.erreur); // une limite du mois est atteinte
      else {
        if (!reponse.ok) throw new Error(donnees.erreur || `Erreur ${reponse.status}`);
        transcrite = true;
        const dit = (donnees.texte || "").trim();
        if (!dit) noteDictee("Je n'ai rien entendu.");
        else {
          const avant = saisie.value.trimEnd();
          saisie.value = avant ? `${avant} ${dit}` : dit;
          ajuster();
          if (!matchMedia("(pointer: coarse)").matches) saisie.focus();
        }
      }
    } catch (e) {
      noteDictee(`La transcription a échoué : ${e.message}`);
    }
  }
  etatMicro("repos");
  // « Envoyer » avait été demandé pendant la dictée : le message part maintenant. Si la transcription
  // a échoué, il reste dans la zone de saisie : ce qui a été dit ne doit pas se perdre sans qu'on le voie.
  const envoyerMaintenant = envoiApresDictee && transcrite;
  envoiApresDictee = false;
  majEnvoyer();
  if (envoyerMaintenant) envoyerSaisie();
  lireCompte().catch(() => {}); // cette dictée a pu finir les minutes du mois
}

micro.addEventListener("click", () => {
  if (prise) prise.enregistreur.stop();
  else if (micro.dataset.etat === "repos") commencerDictee();
});

document.addEventListener("click", (e) => {
  if (!e.target.closest("#moi")) $("moi").open = false;
});

demarrer().catch((e) => {
  $("panne").hidden = false;
  // Une erreur du navigateur (TypeError) : le serveur est injoignable. Sinon, c'est lui qui dit ce qui ne va pas.
  $("panne").textContent = e instanceof TypeError ? `Le serveur ne répond pas : ${e.message}` : e.message;
});
