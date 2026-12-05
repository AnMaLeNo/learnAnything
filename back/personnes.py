"""Les personnes qui se servent de l'appli, ce qu'elles consomment, et leur limite.

Ce n'est pas une authentification : qui a le droit d'entrer, c'est portier qui le
sait (voir identite.py). Ici, on donne à chaque adresse un identifiant à nous, à
sa première visite, pour ranger ses parcours et compter ce qu'elle dépense.

Ce qu'une personne consomme se compte en dollars : le prix que chaque réponse du
tuteur coûterait par l'API (Claude Code le donne à la fin de chaque tour), plus les
résumés de sa session et la dictée. Avec un abonnement Claude, ce n'est pas une
facture : c'est la mesure de ce que chacun prend sur le compte commun. Chaque
personne a une limite par mois, remise à zéro le 1er ; le propriétaire n'en a pas.

    personnes.json       la limite par défaut, et pour chaque identifiant : l'adresse,
                         la date d'arrivée, une limite à elle s'il y en a une
    consommation.jsonl   une ligne par dépense : quand, qui, quel parcours, quoi, combien
"""

import json
import os
import secrets
import threading
import time

from parcours import _ecrire_json, _lire_json, maintenant

LIMITE = 5.0  # dollars par mois et par personne, tant que le propriétaire n'a rien réglé
LIMITE_MAX = 10_000
MOIS = ("janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre")


def mois_courant():
    """Le mois en cours, à l'heure de la machine : « 2026-12 »."""
    return time.strftime("%Y-%m")


def reprise(mois=None):
    """Le jour où les limites repartent de zéro, en toutes lettres : « 1er janvier »."""
    numero = int((mois or mois_courant())[5:])
    return f"1er {MOIS[numero % 12]}"


def dollars_valides(valeur):
    """Un montant de limite acceptable, ou une ValueError faite pour être montrée."""
    if isinstance(valeur, bool) or not isinstance(valeur, (int, float)) or not 0 <= valeur <= LIMITE_MAX:
        raise ValueError(f"Une limite est un nombre de dollars entre 0 et {LIMITE_MAX}.")
    return round(float(valeur), 2)


class Personnes:
    def __init__(self, donnees):
        donnees = os.path.abspath(donnees)
        self.fichier = os.path.join(donnees, "personnes.json")
        self.journal = os.path.join(donnees, "consommation.jsonl")
        self._verrou = threading.Lock()
        self._etat = {"limite": LIMITE, "personnes": {}, **_lire_json(self.fichier, {})}
        self._par_adresse = {p["email"]: i for i, p in self._etat["personnes"].items()}
        self._totaux = {}  # (identifiant, mois) → dollars
        try:
            with open(self.journal, encoding="utf-8") as f:
                for ligne in f:
                    try:
                        d = json.loads(ligne)
                        cle = (d["personne"], d["mois"])
                        self._totaux[cle] = self._totaux.get(cle, 0.0) + float(d["dollars"])
                    except (ValueError, KeyError, TypeError):
                        continue  # une ligne abîmée ne doit pas empêcher le serveur de démarrer
        except FileNotFoundError:
            pass

    def _enregistrer(self):
        _ecrire_json(self.fichier, self._etat)

    def venir(self, email, proprietaire):
        """La personne de cette adresse, créée à sa première visite : {"id", "email", "proprietaire", …}."""
        with self._verrou:
            identifiant = self._par_adresse.get(email)
            if identifiant is None:
                identifiant = secrets.token_hex(4)
                while identifiant in self._etat["personnes"]:
                    identifiant = secrets.token_hex(4)
                self._etat["personnes"][identifiant] = {"email": email, "arrivee_le": maintenant(), "proprietaire": proprietaire}
                self._par_adresse[email] = identifiant
                self._enregistrer()
            elif self._etat["personnes"][identifiant].get("proprietaire") != proprietaire:
                self._etat["personnes"][identifiant]["proprietaire"] = proprietaire
                self._enregistrer()
            return {"id": identifiant, **self._etat["personnes"][identifiant]}

    def limite_par_defaut(self):
        return self._etat["limite"]

    def limite(self, personne):
        """La limite du mois pour cette personne, en dollars ; None pour le propriétaire, qui n'en a pas."""
        if personne.get("proprietaire"):
            return None
        propre = personne.get("limite")
        return self._etat["limite"] if propre is None else propre

    def consomme(self, identifiant, mois=None):
        with self._verrou:
            return self._totaux.get((identifiant, mois or mois_courant()), 0.0)

    def bloquee(self, personne):
        """Vrai quand la personne a atteint sa limite du mois : elle relit tout, mais n'envoie plus rien."""
        limite = self.limite(personne)
        return limite is not None and self.consomme(personne["id"]) >= limite

    def compter(self, identifiant, quoi, dollars, parcours=None):
        """Note une dépense : `quoi` vaut « tuteur », « compactage » ou « dictee »."""
        if not identifiant or not dollars or dollars <= 0:
            return
        mois = mois_courant()
        ligne = {"le": maintenant(), "mois": mois, "personne": identifiant, "parcours": parcours,
                 "quoi": quoi, "dollars": round(float(dollars), 6)}
        with self._verrou:
            with open(self.journal, "a", encoding="utf-8") as f:
                f.write(json.dumps(ligne, ensure_ascii=False) + "\n")
            self._totaux[(identifiant, mois)] = self._totaux.get((identifiant, mois), 0.0) + ligne["dollars"]

    # Ce que règle le propriétaire.

    def toutes(self):
        with self._verrou:
            return [{"id": i, **p} for i, p in self._etat["personnes"].items()]

    def regler_limite_par_defaut(self, dollars):
        with self._verrou:
            self._etat["limite"] = dollars_valides(dollars)
            self._enregistrer()

    def regler_limite(self, identifiant, dollars):
        """Donne à une personne une limite à elle ; None la remet à la limite par défaut."""
        with self._verrou:
            if identifiant not in self._etat["personnes"]:
                raise KeyError(identifiant)
            if dollars is None:
                self._etat["personnes"][identifiant].pop("limite", None)
            else:
                self._etat["personnes"][identifiant]["limite"] = dollars_valides(dollars)
            self._enregistrer()
