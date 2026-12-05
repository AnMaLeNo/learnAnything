"""Qui est là : l'identité vient de portier, le back n'a pas de connexion à lui.

En production, l'appli est derrière un proxy qui demande à portier, avant chaque
requête, si elle peut passer (https://github.com/AnMaLeNo/portier). Portier fait
la connexion Google et les invitations ; ici, on lui demande seulement à qui
appartient la session d'une requête reçue, en lui montrant son en-tête `Cookie`
(`POST /session` de son API locale, sur un socket Unix). On ne se fie pas à
l'en-tête `X-Portier-Email` : un programme de la machine peut joindre le back
sans passer par le proxy et l'inventer, alors que le cookie ne s'invente pas.

Réglages, par l'environnement :
    APPRENDRE_PORTIER   le socket de l'API locale de portier ; sans lui, le serveur est
                        à une seule personne (voir `Seule`)
    APPRENDRE_HOTE      le nom d'hôte sous lequel l'appli est servie (learn.exemple.com).
                        Il est fixé ici, jamais lu dans la requête.
"""

import hashlib
import http.client
import json
import socket
import threading
import time

DECONNEXION = "/_portier/deconnexion"  # servi par portier, sur l'hôte de l'appli


class Injoignable(Exception):
    """Portier ne répond pas : on ne sait pas qui est là, donc personne n'entre."""


class Seule:
    """Sans portier : le serveur est à une seule personne, qui en est la propriétaire."""

    deconnexion = None

    def qui(self, cookie):
        return {"email": "local", "proprietaire": True}

    def portail(self):
        return None


class _Liaison(http.client.HTTPConnection):
    """HTTP sur un socket Unix."""

    def __init__(self, chemin, delai):
        super().__init__("portier", timeout=delai)
        self.chemin = chemin

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.chemin)


class Portier:
    deconnexion = DECONNEXION

    def __init__(self, chemin, hote, memoire=60, delai=5):
        self.chemin = chemin
        self.hote = hote
        self.memoire = memoire  # secondes pendant lesquelles une réponse de portier est gardée
        self.delai = delai
        self._connus = {}  # empreinte de l'en-tête Cookie → (échéance, identité)
        self._portail = None
        self._verrou = threading.Lock()

    def _appeler(self, methode, chemin, corps=None):
        liaison = _Liaison(self.chemin, self.delai)
        try:
            liaison.request(
                methode,
                chemin,
                body=None if corps is None else json.dumps(corps),
                headers={"Content-Type": "application/json"},
            )
            reponse = liaison.getresponse()
            return reponse.status, json.loads(reponse.read() or b"{}")
        except (OSError, ValueError, http.client.HTTPException) as e:
            raise Injoignable(str(e)) from None
        finally:
            liaison.close()

    def qui(self, cookie):
        """{"email", "proprietaire"} pour la session que porte cet en-tête `Cookie`, ou None s'il n'y en a pas."""
        if not cookie:
            return None
        cle = hashlib.sha256(cookie.encode()).hexdigest()
        maintenant = time.monotonic()
        with self._verrou:
            connu = self._connus.get(cle)
            if connu and connu[0] > maintenant:
                return connu[1]
        code, reponse = self._appeler("POST", "/session", {"hote": self.hote, "cookie": cookie})
        if code == 401:
            return None
        if code != 200 or not isinstance(reponse.get("email"), str) or not reponse["email"]:
            raise Injoignable(f"réponse inattendue de portier ({code})")
        identite = {"email": reponse["email"].lower(), "proprietaire": reponse.get("proprietaire") is True}
        with self._verrou:
            if len(self._connus) > 1000:
                self._connus = {c: v for c, v in self._connus.items() if v[0] > maintenant}
            self._connus[cle] = (maintenant + self.memoire, identite)
        return identite

    def portail(self):
        """L'adresse de la page où le propriétaire invite des gens, ou None si portier ne la donne pas."""
        if self._portail is None:
            try:
                code, reponse = self._appeler("GET", "/sante")
            except Injoignable:
                return None
            adresse = reponse.get("front") or reponse.get("adresse") if code == 200 else None
            if isinstance(adresse, str) and adresse.startswith("https://"):
                self._portail = adresse
        return self._portail
