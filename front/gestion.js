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

function afficher(g) {
  $("reprise").textContent = g.reprise;
  $("defaut-dollars").value = g.limite;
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
    const depense = rang.insertCell();
    depense.textContent = dollars(p.consomme);
    if (p.bloquee) {
      depense.append(" ");
      const atteinte = depense.appendChild(document.createElement("span"));
      atteinte.className = "atteinte";
      atteinte.textContent = "limite atteinte";
    }
    const reglage = rang.insertCell();
    if (p.proprietaire) {
      reglage.textContent = "Sans limite";
      continue;
    }
    const formulaire = reglage.appendChild(document.createElement("form"));
    formulaire.className = "ligne";
    const champ = formulaire.appendChild(document.createElement("input"));
    Object.assign(champ, { type: "number", min: "0", step: "0.5", inputMode: "decimal", id: `limite-${p.id}` });
    champ.placeholder = g.limite;
    champ.value = p.limite ?? "";
    champ.setAttribute("aria-label", `Limite de ${p.email}, en dollars par mois`);
    const bouton = formulaire.appendChild(document.createElement("button"));
    bouton.type = "submit";
    bouton.textContent = "OK";
    formulaire.addEventListener("submit", (e) => {
      e.preventDefault();
      regler(`api/gestion/personnes/${p.id}/limite`, { dollars: champ.value === "" ? null : Number(champ.value) });
    });
  }
}

$("defaut").addEventListener("submit", (e) => {
  e.preventDefault();
  regler("api/gestion/limite", { dollars: Number($("defaut-dollars").value) });
});

api("api/gestion").then(afficher).catch(panne);
