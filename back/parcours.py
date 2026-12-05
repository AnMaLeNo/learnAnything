"""Les parcours d'apprentissage sur le disque.

Un parcours, c'est un objectif, un point de départ, les nœuds (les notions
apprises) et une conversation avec le tuteur. Chacun a son dossier sous
`<données>/parcours/<id>/` :

    parcours.json    son nom, son objectif, son point de départ, la session du tuteur,
                     la taille de cette session (en jetons) et l'heure du dernier tour
    noeuds.json      les nœuds (écrit par le serveur MCP `noeuds` seulement)
    messages.jsonl   la conversation telle qu'elle s'affiche, une ligne par élément
"""

import json
import os
import re
import threading
import unicodedata
from datetime import datetime, timezone

ID_VALIDE = re.compile(r"[a-z0-9][a-z0-9-]{0,63}")


class Introuvable(Exception):
    pass


def maintenant():
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def _ecrire_json(chemin, donnees):
    provisoire = f"{chemin}.provisoire"
    with open(provisoire, "w", encoding="utf-8") as f:
        json.dump(donnees, f, ensure_ascii=False, indent=2)
        f.write("\n")
    os.replace(provisoire, chemin)


def _lire_json(chemin, defaut):
    try:
        with open(chemin, encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return defaut


class Depot:
    """Tous les parcours d'un dossier de données."""

    def __init__(self, donnees):
        self.racine = os.path.join(os.path.abspath(donnees), "parcours")
        os.makedirs(self.racine, exist_ok=True)
        self._verrou = threading.Lock()

    def dossier(self, identifiant):
        """Le dossier d'un parcours existant. L'identifiant vient de l'URL : il est validé ici."""
        if not ID_VALIDE.fullmatch(identifiant or ""):
            raise Introuvable(identifiant)
        dossier = os.path.join(self.racine, identifiant)
        if not os.path.isfile(os.path.join(dossier, "parcours.json")):
            raise Introuvable(identifiant)
        return dossier

    def creer(self, nom, objectif, depart):
        nom = " ".join(nom.split())[:80]
        objectif, depart = objectif.strip(), depart.strip()
        if not nom:
            raise ValueError("Le nom du parcours est vide.")
        if not objectif:
            raise ValueError("L'objectif est vide.")
        if not depart:
            raise ValueError("Le point de départ est vide.")
        sans_accents = unicodedata.normalize("NFKD", nom).encode("ascii", "ignore").decode()
        base = re.sub(r"[^a-z0-9]+", "-", sans_accents.lower()).strip("-")[:40].strip("-") or "parcours"
        with self._verrou:
            identifiant, n = base, 1
            while os.path.exists(os.path.join(self.racine, identifiant)):
                n += 1
                identifiant = f"{base}-{n}"
            dossier = os.path.join(self.racine, identifiant)
            os.makedirs(dossier)
            _ecrire_json(
                os.path.join(dossier, "parcours.json"),
                {"nom": nom, "objectif": objectif, "depart": depart, "cree_le": maintenant(), "session": None},
            )
        return identifiant

    def lister(self):
        parcours = []
        for identifiant in os.listdir(self.racine):
            try:
                parcours.append(self.resume(identifiant))
            except Introuvable:
                continue
        return sorted(parcours, key=lambda p: (p["cree_le"], p["id"]))

    def meta(self, identifiant):
        return _lire_json(os.path.join(self.dossier(identifiant), "parcours.json"), {})

    def resume(self, identifiant):
        meta = self.meta(identifiant)
        return {
            "id": identifiant,
            "nom": meta.get("nom", identifiant),
            "objectif": meta.get("objectif", ""),
            "depart": meta.get("depart", ""),
            "cree_le": meta.get("cree_le", ""),
            "noeuds": len(self.noeuds(identifiant)),
        }

    def noter(self, identifiant, **champs):
        """Note dans parcours.json ce que le back suit du tuteur : session, contexte, dernier_tour."""
        chemin = os.path.join(self.dossier(identifiant), "parcours.json")
        with self._verrou:
            _ecrire_json(chemin, {**_lire_json(chemin, {}), **champs})

    def noeuds(self, identifiant):
        return _lire_json(os.path.join(self.dossier(identifiant), "noeuds.json"), {}).get("noeuds", [])

    def messages(self, identifiant):
        chemin = os.path.join(self.dossier(identifiant), "messages.jsonl")
        try:
            with open(chemin, encoding="utf-8") as f:
                return [json.loads(ligne) for ligne in f if ligne.strip()]
        except FileNotFoundError:
            return []

    def ajouter_message(self, identifiant, message):
        """Ajoute un élément à la conversation affichée : {"role": "eleve" | "tuteur" | "outil" | "erreur", …}."""
        message = {**message, "le": maintenant()}
        chemin = os.path.join(self.dossier(identifiant), "messages.jsonl")
        with self._verrou, open(chemin, "a", encoding="utf-8") as f:
            f.write(json.dumps(message, ensure_ascii=False) + "\n")
        return message
