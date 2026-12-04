#!/usr/bin/env python3
"""Serveur MCP « noeuds » : les notions que la personne a apprises.

Un nœud est une notion apprise : un titre, et l'explication que le tuteur en a
donnée, pour qu'elle puisse la relire plus tard. Les nœuds tiennent dans un
fichier JSON, dont le chemin est donné en argument :

    python3 noeuds.py /chemin/vers/noeuds.json

Aucune dépendance : le protocole MCP (JSON-RPC, une ligne par message, sur
l'entrée et la sortie standard) est écrit ici, pour que n'importe quel client MCP
puisse lancer le serveur avec le seul Python du système.
"""

import json
import os
import sys
import tempfile
import unicodedata
from datetime import datetime, timezone


class Refus(Exception):
    """Une demande refusée ; le message est rendu tel quel au modèle."""


def cle(titre):
    """Forme de comparaison d'un titre : sans accents, sans casse, espaces réduits."""
    sans_accents = "".join(
        c for c in unicodedata.normalize("NFKD", titre) if not unicodedata.combining(c)
    )
    return " ".join(sans_accents.casefold().split())


def lire(chemin):
    """Les nœuds du fichier, dans l'ordre où ils ont été créés."""
    if not os.path.exists(chemin):
        return []
    with open(chemin, encoding="utf-8") as f:
        return json.load(f)["noeuds"]


def enregistrer(chemin, noeuds):
    dossier = os.path.dirname(os.path.abspath(chemin))
    os.makedirs(dossier, exist_ok=True)
    # Écriture dans un fichier voisin puis renommage : une coupure au mauvais
    # moment ne laisse jamais un fichier à moitié écrit.
    fd, provisoire = tempfile.mkstemp(dir=dossier, prefix=".noeuds-", suffix=".json")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump({"version": 1, "noeuds": noeuds}, f, ensure_ascii=False, indent=2)
        f.write("\n")
    os.replace(provisoire, chemin)


def lister_noeuds(chemin, avec_explications=False):
    noeuds = lire(chemin)
    if not noeuds:
        return "Aucun nœud pour l'instant : la personne n'a encore appris aucune notion ici."
    lignes = [f"Notions apprises ({len(noeuds)}), dans l'ordre :"]
    for rang, n in enumerate(noeuds, 1):
        lignes.append(f"{rang}. {n['titre']}")
        if avec_explications:
            lignes += ["", n["explication"], ""]
    return "\n".join(lignes)


def creer_noeud(chemin, titre, explication):
    titre = " ".join(titre.split())
    explication = explication.strip()
    if not titre:
        raise Refus("Le titre est vide.")
    if not explication:
        raise Refus("L'explication est vide : mets-y l'explication que tu as donnée à la personne.")
    noeuds = lire(chemin)
    existant = next((n for n in noeuds if cle(n["titre"]) == cle(titre)), None)
    if existant:
        raise Refus(f"Le nœud « {existant['titre']} » existe déjà.")
    noeuds.append(
        {
            "id": max((n["id"] for n in noeuds), default=0) + 1,
            "titre": titre,
            "explication": explication,
            "cree_le": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        }
    )
    enregistrer(chemin, noeuds)
    return f"Nœud « {titre} » créé ({len(noeuds)} notions apprises)."


OUTILS = [
    {
        "name": "lister_noeuds",
        "description": (
            "Rend les titres des notions que la personne a apprises, dans l'ordre. C'est la "
            "référence de ce qu'elle sait. Avec avec_explications=true, rend aussi "
            "l'explication enregistrée pour chacune, pour reprendre les mêmes mots et la "
            "même notation."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {"avec_explications": {"type": "boolean"}},
            "additionalProperties": False,
        },
    },
    {
        "name": "creer_noeud",
        "description": (
            "Enregistre une notion que la personne vient d'apprendre. Elle pourra rouvrir ce "
            "nœud plus tard pour relire l'explication si elle a oublié la notion."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "titre": {
                    "type": "string",
                    "description": "Le nom court de la notion : « Multiplication », « Symbole Σ », « Moyenne arithmétique ».",
                },
                "explication": {
                    "type": "string",
                    "description": (
                        "L'explication telle que tu l'as donnée à la personne et qu'elle a "
                        "comprise, exemple compris, en Markdown. Elle doit se suffire à "
                        "elle-même : quelqu'un qui la relit seule doit retrouver la notion."
                    ),
                },
            },
            "required": ["titre", "explication"],
            "additionalProperties": False,
        },
    },
]

VERSIONS_MCP = ("2025-06-18", "2025-03-26", "2024-11-05")


def appeler(chemin, nom, arguments):
    if nom == "lister_noeuds":
        return lister_noeuds(chemin, arguments.get("avec_explications") is True)
    if nom == "creer_noeud":
        return creer_noeud(chemin, str(arguments.get("titre", "")), str(arguments.get("explication", "")))
    raise Refus(f"Outil inconnu : {nom}")


def repondre(chemin, message):
    """La réponse JSON-RPC à un message, ou None s'il n'en attend pas (notification)."""
    methode = message.get("method")
    identifiant = message.get("id")
    if identifiant is None:
        return None

    def resultat(r):
        return {"jsonrpc": "2.0", "id": identifiant, "result": r}

    if methode == "initialize":
        demandee = (message.get("params") or {}).get("protocolVersion")
        return resultat(
            {
                "protocolVersion": demandee if demandee in VERSIONS_MCP else VERSIONS_MCP[0],
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "noeuds", "version": "1.0.0"},
            }
        )
    if methode == "ping":
        return resultat({})
    if methode == "tools/list":
        return resultat({"tools": OUTILS})
    if methode == "tools/call":
        params = message.get("params") or {}
        try:
            texte, erreur = appeler(chemin, params.get("name"), params.get("arguments") or {}), False
        except Refus as refus:
            texte, erreur = str(refus), True
        except (OSError, ValueError, KeyError, TypeError) as e:
            texte, erreur = f"Le fichier des nœuds est illisible ou abîmé ({chemin}) : {e!r}", True
        return resultat({"content": [{"type": "text", "text": texte}], "isError": erreur})
    return {
        "jsonrpc": "2.0",
        "id": identifiant,
        "error": {"code": -32601, "message": f"Méthode inconnue : {methode}"},
    }


def main():
    if len(sys.argv) != 2:
        sys.exit("usage : noeuds.py <fichier des nœuds (.json)>")
    chemin = sys.argv[1]
    for ligne in sys.stdin:
        ligne = ligne.strip()
        if not ligne:
            continue
        try:
            message = json.loads(ligne)
        except ValueError:
            reponse = {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "JSON invalide"}}
        else:
            reponse = repondre(chemin, message) if isinstance(message, dict) else None
        if reponse is not None:
            sys.stdout.write(json.dumps(reponse, ensure_ascii=False) + "\n")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
