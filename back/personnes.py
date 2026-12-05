"""Les personnes qui se servent de l'appli, ce qu'elles consomment, et leurs limites.

Ce n'est pas une authentification : qui a le droit d'entrer, c'est portier qui le
sait (voir identite.py). Ici, on donne à chaque adresse un identifiant à nous, à
sa première visite, pour ranger ses parcours et compter ce qu'elle consomme.

Deux choses se comptent, chacune avec sa limite par mois, remise à zéro le 1er :

  - le tuteur, en dollars : le prix que ses réponses et les résumés de sa session
    coûteraient par l'API (Claude Code le donne à la fin de chaque tour). Avec un
    abonnement Claude, ce n'est pas une facture : c'est la mesure de ce que chacun
    prend sur le compte commun ;
  - la dictée, en minutes de voix transcrites par Gemini, qui, elle, se paie.

Le propriétaire n'a aucune limite.

    personnes.json       les deux limites par défaut, et pour chaque identifiant : l'adresse,
                         la date d'arrivée, des limites à elle s'il y en a
    consommation.jsonl   une ligne par dépense : quand, qui, quel parcours, quoi, et
                         combien (`dollars` pour le tuteur, `secondes` pour la dictée)
"""

import json
import os
import secrets
import threading
import time

from parcours import _ecrire_json, _lire_json, maintenant

# Les limites par mois et par personne, tant que le propriétaire n'a rien réglé, et le plus qu'il peut régler.
LIMITES = {"limite": 5.0, "limite_dictee": 60.0}  # dollars de tuteur, minutes de dictée
MAXIMUMS = {"limite": 10_000, "limite_dictee": 100_000}
MOIS = ("janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre")


def mois_courant():
    """Le mois en cours, à l'heure de la machine : « 2026-12 »."""
    return time.strftime("%Y-%m")


def reprise(mois=None):
    """Le jour où les limites repartent de zéro, en toutes lettres : « 1er janvier »."""
    numero = int((mois or mois_courant())[5:])
    return f"1er {MOIS[numero % 12]}"


def limite_valide(champ, valeur):
    """Une limite acceptable, ou une ValueError faite pour être montrée."""
    if isinstance(valeur, bool) or not isinstance(valeur, (int, float)) or not 0 <= valeur <= MAXIMUMS[champ]:
        raise ValueError(f"Une limite est un nombre entre 0 et {MAXIMUMS[champ]}.")
    return round(float(valeur), 2)


class Personnes:
    def __init__(self, donnees):
        donnees = os.path.abspath(donnees)
        self.fichier = os.path.join(donnees, "personnes.json")
        self.journal = os.path.join(donnees, "consommation.jsonl")
        self._verrou = threading.Lock()
        self._etat = {**LIMITES, "personnes": {}, **_lire_json(self.fichier, {})}
        self._par_adresse = {p["email"]: i for i, p in self._etat["personnes"].items()}
        self._totaux = {}  # (identifiant, mois, "dollars" ou "secondes") → combien
        try:
            with open(self.journal, encoding="utf-8") as f:
                for ligne in f:
                    try:
                        d = json.loads(ligne)
                        for unite in ("dollars", "secondes"):
                            if unite in d:
                                self._ajouter(d["personne"], d["mois"], unite, float(d[unite]))
                    except (ValueError, KeyError, TypeError):
                        continue  # une ligne abîmée ne doit pas empêcher le serveur de démarrer
        except FileNotFoundError:
            pass

    def _ajouter(self, identifiant, mois, unite, combien):
        self._totaux[(identifiant, mois, unite)] = self._totaux.get((identifiant, mois, unite), 0.0) + combien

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

    # Ce qui est consommé.

    def compter(self, identifiant, quoi, parcours=None, dollars=0.0, secondes=0.0):
        """Note une dépense : `quoi` vaut « tuteur » ou « compactage » (en dollars), ou « dictee » (en secondes)."""
        combien = {u: round(float(v), 6) for u, v in (("dollars", dollars), ("secondes", secondes)) if v and v > 0}
        if not identifiant or not combien:
            return
        mois = mois_courant()
        ligne = {"le": maintenant(), "mois": mois, "personne": identifiant, "parcours": parcours, "quoi": quoi, **combien}
        with self._verrou:
            with open(self.journal, "a", encoding="utf-8") as f:
                f.write(json.dumps(ligne, ensure_ascii=False) + "\n")
            for unite, valeur in combien.items():
                self._ajouter(identifiant, mois, unite, valeur)

    def dollars(self, identifiant):
        """Ce que le tuteur de cette personne a coûté ce mois-ci."""
        with self._verrou:
            return self._totaux.get((identifiant, mois_courant(), "dollars"), 0.0)

    def minutes(self, identifiant):
        """Ce que cette personne a dicté ce mois-ci."""
        with self._verrou:
            return self._totaux.get((identifiant, mois_courant(), "secondes"), 0.0) / 60

    # Les limites.

    def defaut(self, champ):
        return self._etat[champ]

    def limite(self, personne, champ="limite"):
        """La limite du mois pour cette personne (`limite` : dollars de tuteur ; `limite_dictee` : minutes).

        None pour le propriétaire, qui n'en a pas.
        """
        if personne.get("proprietaire"):
            return None
        propre = personne.get(champ)
        return self._etat[champ] if propre is None else propre

    def bloquee(self, personne):
        """Vrai quand la personne a atteint sa limite de tuteur : elle relit tout, mais n'envoie plus rien."""
        limite = self.limite(personne)
        return limite is not None and self.dollars(personne["id"]) >= limite

    def sans_dictee(self, personne):
        """Vrai quand la personne a dicté toutes ses minutes du mois."""
        limite = self.limite(personne, "limite_dictee")
        return limite is not None and self.minutes(personne["id"]) >= limite

    # Ce que règle le propriétaire.

    def toutes(self):
        with self._verrou:
            return [{"id": i, **p} for i, p in self._etat["personnes"].items()]

    def regler_defaut(self, champ, valeur):
        with self._verrou:
            self._etat[champ] = limite_valide(champ, valeur)
            self._enregistrer()

    def regler(self, identifiant, champ, valeur):
        """Donne à une personne une limite à elle ; None la remet à la limite par défaut."""
        with self._verrou:
            if identifiant not in self._etat["personnes"]:
                raise KeyError(identifiant)
            if valeur is None:
                self._etat["personnes"][identifiant].pop(champ, None)
            else:
                self._etat["personnes"][identifiant][champ] = limite_valide(champ, valeur)
            self._enregistrer()
