"use strict";
// La page de gestion, pour le propriétaire : qui se sert de l'appli, combien, et avec quelle limite.

const $ = (id) => document.getElementById(id);
const dollars = (x) => x.toLocaleString("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 }) + " $";

async function api(chemin, corps) {
  const reponse = await fetch(chemin, corps === undefined ? {} : {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(corps),
  });
  const donnees = await reponse.json();
  if (!reponse.ok) throw new Error(donnees.erreur || `Erreur ${reponse.status}`);
  return donnees;
}

function panne(e) {
  $("panne").hidden = !e;
  $("panne").textContent = e ? e.message : "";
}

// Envoie un réglage, puis redessine la page avec ce que le serveur a retenu.
async function regler(chemin, corps) {
  try {
    afficher(await api(chemin, corps));
    panne(null);
  } catch (e) {
    panne(e);
  }
}

const minutes = (x) => x.toLocaleString("fr-FR", { maximumFractionDigits: 1 }) + " min";
const nombre = (champ) => (champ.value === "" ? null : Number(champ.value));

// Une case : ce qui a été consommé, et « limite atteinte » quand c'est le cas.
function consomme(cellule, texte, atteinte) {
  cellule.textContent = texte;
  if (!atteinte) return;
  cellule.append(" ");
  const marque = cellule.appendChild(document.createElement("span"));
  marque.className = "atteinte";
  marque.textContent = "limite atteinte";
}

function afficher(g) {
  $("reprise").textContent = g.reprise;
  $("defaut-dollars").value = g.limite;
  $("defaut-minutes").value = g.limite_dictee;
  $("mois").textContent = "· " + new Date(g.mois + "-01").toLocaleDateString("fr-FR", { month: "long", year: "numeric" });
  $("portail").hidden = !g.portail;
  if (g.portail) {
    $("portail-lien").href = g.portail;
    $("portail-lien").textContent = g.portail.replace(/^https:\/\//, "");
  }
  const corps = $("personnes");
  corps.textContent = "";
  for (const p of g.personnes) {
    const rang = corps.insertRow();
    rang.insertCell().textContent = p.email;
    rang.insertCell().textContent = p.parcours;
    consomme(rang.insertCell(), dollars(p.dollars), p.bloquee);
    if (p.proprietaire) {
      rang.insertCell().textContent = "Sans limite";
      consomme(rang.insertCell(), minutes(p.minutes), false);
      rang.insertCell().textContent = "Sans limite";
      rang.insertCell();
      continue;
    }
    // Les deux champs de la ligne appartiennent au formulaire de sa dernière case.
    const champ = (cellule, valeur, defaut, pas, nom) => {
      const c = cellule.appendChild(document.createElement("input"));
      Object.assign(c, { type: "number", min: "0", step: pas, inputMode: "decimal", id: `${nom}-${p.id}` });
      c.setAttribute("form", `limites-${p.id}`);
      c.placeholder = defaut;
      c.value = valeur ?? "";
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
    formulaire.addEventListener("submit", (e) => {
      e.preventDefault();
      regler(`api/gestion/personnes/${p.id}/limites`, { dollars: nombre(enDollars), minutes: nombre(enMinutes) });
    });
  }
}

$("defaut").addEventListener("submit", (e) => {
  e.preventDefault();
  regler("api/gestion/limites", { dollars: nombre($("defaut-dollars")), minutes: nombre($("defaut-minutes")) });
});

api("api/gestion").then(afficher).catch(panne);
