#!/usr/bin/env python3
"""Le back de learnAnything : sert le front, tient les parcours, fait parler le tuteur.

    GET  /                               le front
    GET  /api/moi                        la personne connectée, et si elle a atteint sa limite du mois
    GET  /api/parcours                   la liste de ses parcours
    POST /api/parcours                   {"nom", "objectif", "depart"} : crée un parcours
    GET  /api/parcours/<id>              sa conversation, ses nœuds, et s'il est en train de répondre
    POST /api/parcours/<id>/messages     {"texte": …} : envoie un message au tuteur ; la réponse arrive
                                         au fil de l'eau (text/event-stream : un événement en JSON par ligne
                                         « data: », précédée de son numéro, ligne « id: », si la page le
                                         demande par l'en-tête « X-Flux: numerote »)
    GET  /api/parcours/<id>/flux?depuis=N   reprend le fil de la réponse en cours à partir de l'événement N,
                                         après une liaison perdue ; 204 si le tuteur ne répond pas (ou plus)
    POST /api/parcours/<id>/transcription   un enregistrement de la voix (Content-Type: audio/…) : rend {"texte": …}

Pour le propriétaire seulement (les autres reçoivent un 404) :
    GET  /gestion                        la page de gestion : qui se sert de l'appli, combien, avec quelles limites
    GET  /api/gestion                    les mêmes données
    POST /api/gestion/limites            {"dollars": x, "minutes": y} : les limites par mois de tout le monde
                                         (dollars de tuteur, minutes de dictée) ; l'une, l'autre ou les deux
    POST /api/gestion/personnes/<id>/limites   pareil pour quelqu'un ; null : la limite de tout le monde

Réglages, par l'environnement :
    APPRENDRE_DONNEES   dossier des données (défaut : ./donnees)
    APPRENDRE_ECOUTE    adresse d'écoute (défaut : 127.0.0.1)
    APPRENDRE_PORT      port (défaut : 8420)
    APPRENDRE_MODELE    modèle du tuteur (défaut : opus)
    APPRENDRE_EFFORT    niveau de raisonnement du tuteur (low, medium, high…)
    APPRENDRE_GEMINI_CLE   clé d'API Gemini, pour la dictée (voir transcription.py) ; sans elle, pas de micro
    APPRENDRE_PORTIER, APPRENDRE_HOTE   d'où vient l'identité des personnes (voir identite.py)

Quand un parcours reste REPOS secondes sans message et que la session de son
tuteur est grosse, le back la fait compacter (voir tuteur.py) : elle est encore
dans le cache de Claude, qui se perd au bout d'une heure, et la reprise coûtera
ainsi bien moins cher.

Chaque personne a ses parcours, et deux limites par mois : des dollars de tuteur
et des minutes de dictée (voir personnes.py). Le serveur n'a pas de connexion à lui : il demande à portier, qui
garde la porte, à qui appartient chaque requête. Une requête sans identité est
refusée.

Aucune dépendance hors de la bibliothèque standard.
"""

import hashlib
import json
import os
import re
import sys
import threading
import time
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import identite as identites  # noqa: E402
import transcription  # noqa: E402
import tuteur  # noqa: E402
from parcours import Depot, Introuvable  # noqa: E402
from personnes import Personnes, limite_valide, mois_courant, reprise  # noqa: E402

FRONT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "front")
FICHIERS = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/app.js": ("app.js", "text/javascript; charset=utf-8"),
    "/style.css": ("style.css", "text/css; charset=utf-8"),
    "/gestion": ("gestion.html", "text/html; charset=utf-8"),
    "/gestion.js": ("gestion.js", "text/javascript; charset=utf-8"),
    "/vendor/katex/katex.min.js": ("vendor/katex/katex.min.js", "text/javascript; charset=utf-8"),
    "/vendor/katex/katex.min.css": ("vendor/katex/katex.min.css", "text/css; charset=utf-8"),
}
# Les fichiers du front qui changent d'une version à l'autre : chaque page les appelle par une adresse
# qui porte l'empreinte de leur contenu. Sans cela, un navigateur garde l'ancien script en mémoire
# et le fait tourner avec la nouvelle page et le nouveau back.
VERSIONNES = ("app.js", "gestion.js", "style.css")
POLICE = re.compile(r"/vendor/katex/fonts/([A-Za-z0-9_-]+\.woff2)")
TAILLE_MAX = 200_000  # octets : de quoi coller une offre entière, pas un livre
# Secondes de silence avant d'envoyer un signe de vie sur une réponse en cours. Il garde la liaison ouverte
# à travers les proxys, et c'est à son absence que la page reconnaît une liaison morte (voir app.js).
BATTEMENT = 5
REPOS = 45 * 60  # secondes sans message avant de compacter une grosse session
DICTEE_MAX = 10 * 60  # secondes : le front coupe le micro au bout de ce temps (voir app.js)
CACHE = 55 * 60  # au-delà, la session n'est plus dans le cache de Claude : la compacter ne rapporte plus rien


def message_limite():
    return f"Tu as atteint ta limite de ce mois-ci. Le tuteur revient le {reprise()} ; d'ici là, tu peux tout relire."


def message_dictee():
    return f"Tu as utilisé tes minutes de dictée de ce mois-ci. Le micro revient le {reprise()} ; d'ici là, tu peux écrire."


def dater(page):
    """Dans une page du front, ajoute à l'adresse de chaque script et feuille de style l'empreinte de son contenu."""
    for nom in VERSIONNES:
        with open(os.path.join(FRONT, nom), "rb") as f:
            empreinte = hashlib.sha256(f.read()).hexdigest()[:12]
        page = page.replace(f'"{nom}"'.encode(), f'"{nom}?v={empreinte}"'.encode())
    return page


class Tour:
    """Un tour de conversation en cours : ses événements, lisibles pendant qu'il avance."""

    def __init__(self):
        self.evenements = []
        self.fini = False
        self.condition = threading.Condition()

    def ajouter(self, evenement, fini=False):
        with self.condition:
            self.evenements.append(evenement)
            self.fini = self.fini or fini
            self.condition.notify_all()

    def suivre(self, battement=None, depuis=0):
        """Rend les événements au fil de l'eau, chacun avec son numéro : (numéro, événement).

        `depuis` : le numéro du premier événement voulu, pour reprendre un fil interrompu sans rien
        perdre ni répéter. Rend None quand rien n'est arrivé depuis `battement` secondes.
        """
        rang = max(depuis, 0)
        while True:
            with self.condition:
                if rang >= len(self.evenements) and not self.fini:
                    self.condition.wait(battement)
                nouveaux = self.evenements[rang:]
                fini = self.fini
            if not nouveaux and not fini:
                yield None
                continue
            yield from enumerate(nouveaux, rang)
            rang += len(nouveaux)
            if fini and not nouveaux:
                return


class Application:
    def __init__(self, donnees, repondre=tuteur.repondre, transcrire=None, compacter=tuteur.compacter,
                 repos=REPOS, seuil=tuteur.COMPACTAGE_AU_REPOS, identite=None):
        self.depot = Depot(donnees)
        self.personnes = Personnes(donnees)
        self.identite = identite or identites.Seule()
        self.repondre = repondre
        self.transcrire = transcrire  # None : pas de dictée sur cette installation
        self.compacter = compacter
        self.repos = repos
        self.seuil = seuil
        self.tours = {}  # parcours en train de répondre → Tour
        self.minuteurs = {}  # parcours → le minuteur qui le compactera s'il reste au repos
        self.compactages = {}  # parcours en train d'être compacté → l'événement qui dit quand c'est fini
        self.verrou = threading.Lock()
        # Les parcours d'avant les comptes : ils reviendront au propriétaire, à sa première visite.
        self.sans_personne = [i for i, a_qui in self.depot.proprietaires().items() if a_qui is None]
        # Au démarrage, les parcours quittés depuis peu retrouvent leur minuteur.
        for p in self.depot.lister():
            ecoule = time.time() - (self.depot.meta(p["id"]).get("dernier_tour") or 0)
            if ecoule < CACHE:
                self._attendre_le_repos(p["id"], max(self.repos - ecoule, 0))

    def personne(self, cookie):
        """La personne à qui appartient une requête, d'après son en-tête `Cookie` ; None s'il n'y a personne."""
        qui = self.identite.qui(cookie)
        if not qui:
            return None
        personne = self.personnes.venir(qui["email"], qui["proprietaire"])
        if personne["proprietaire"] and self.sans_personne:
            with self.verrou:
                a_rattacher, self.sans_personne = self.sans_personne, []
            for identifiant in a_rattacher:
                self.depot.noter(identifiant, personne=personne["id"])
        return personne

    def gestion(self):
        """Ce que voit le propriétaire : chaque personne, ce qu'elle a consommé ce mois-ci et sa limite."""
        parcours = list(self.depot.proprietaires().values())
        personnes = [
            {
                "id": p["id"],
                "email": p["email"],
                "proprietaire": p.get("proprietaire") is True,
                "arrivee_le": p.get("arrivee_le", ""),
                "parcours": parcours.count(p["id"]),
                "dollars": round(self.personnes.dollars(p["id"]), 2),
                "bloquee": self.personnes.bloquee(p),
                "limite": p.get("limite"),
                "minutes": round(self.personnes.minutes(p["id"]), 1),
                "sans_dictee": self.personnes.sans_dictee(p),
                "limite_dictee": p.get("limite_dictee"),
            }
            for p in self.personnes.toutes()
        ]
        return {
            "mois": mois_courant(),
            "reprise": reprise(),
            "limite": self.personnes.defaut("limite"),
            "limite_dictee": self.personnes.defaut("limite_dictee"),
            "personnes": sorted(personnes, key=lambda p: (not p["proprietaire"], p["arrivee_le"])),
            "portail": self.identite.portail(),
        }

    def en_cours(self, identifiant):
        with self.verrou:
            return identifiant in self.tours

    def tour(self, identifiant):
        """Le tour en cours sur ce parcours, ou None si le tuteur ne répond pas."""
        with self.verrou:
            return self.tours.get(identifiant)

    def envoyer(self, identifiant, texte):
        """Lance un tour et le rend, ou None si le tuteur répond déjà sur ce parcours."""
        dossier = self.depot.dossier(identifiant)
        with self.verrou:
            if identifiant in self.tours:
                return None
            tour = self.tours[identifiant] = Tour()
            minuteur = self.minuteurs.pop(identifiant, None)
            compactage = self.compactages.get(identifiant)
        if minuteur:
            minuteur.cancel()
        self.depot.ajouter_message(identifiant, {"role": "eleve", "texte": texte})
        # Le tour vit dans son propre fil : il va au bout même si le navigateur
        # se ferme en route, et la conversation enregistrée reste complète.
        threading.Thread(target=self._derouler, args=(identifiant, dossier, texte, tour, compactage), daemon=True).start()
        return tour

    def _derouler(self, identifiant, dossier, texte, tour, compactage=None):
        try:
            if compactage:
                compactage.wait()  # la session est en train d'être résumée : le message passe juste après
            meta = self.depot.meta(identifiant)
            for e in self.repondre(dossier, meta, texte):
                if e["type"] == "session":
                    self.depot.noter(identifiant, session=e["session"])
                    continue
                if e["type"] == "contexte":
                    self.depot.noter(identifiant, contexte=e["jetons"])
                    continue
                if e["type"] == "cout":
                    self.personnes.compter(meta.get("personne"), "tuteur", identifiant, dollars=e["dollars"])
                    continue
                if e["type"] == "message":
                    self.depot.ajouter_message(identifiant, {"role": "tuteur", "texte": e["texte"]})
                elif e["type"] == "outil":
                    self.depot.ajouter_message(identifiant, {"role": "outil", "outil": e["outil"], "entree": e["entree"]})
                    e = {**e, "noeuds": self.depot.noeuds(identifiant)}
                elif e["type"] == "erreur":
                    self.depot.ajouter_message(identifiant, {"role": "erreur", "texte": e["message"]})
                tour.ajouter(e)
        except Exception as e:  # le fil ne doit jamais laisser un parcours bloqué « en cours »
            message = f"Erreur interne : {e!r}"
            self.depot.ajouter_message(identifiant, {"role": "erreur", "texte": message})
            tour.ajouter({"type": "erreur", "message": message})
        finally:
            with self.verrou:
                self.tours.pop(identifiant, None)
            tour.ajouter({"type": "termine"}, fini=True)
            try:
                self.depot.noter(identifiant, dernier_tour=time.time())
                self._attendre_le_repos(identifiant, self.repos)
            except Introuvable:
                pass

    def _attendre_le_repos(self, identifiant, delai):
        minuteur = threading.Timer(delai, self._compacter_au_repos, [identifiant])
        minuteur.daemon = True
        with self.verrou:
            ancien, self.minuteurs[identifiant] = self.minuteurs.get(identifiant), minuteur
        if ancien:
            ancien.cancel()
        minuteur.start()

    def _compacter_au_repos(self, identifiant):
        """La personne s'est arrêtée : si la session du tuteur est grosse, on la fait résumer tant qu'elle est en cache."""
        with self.verrou:
            self.minuteurs.pop(identifiant, None)
            if identifiant in self.tours or identifiant in self.compactages:
                return
            fini = self.compactages[identifiant] = threading.Event()
        try:
            meta = self.depot.meta(identifiant)
            if (meta.get("contexte") or 0) > self.seuil:
                jetons, dollars = self.compacter(self.depot.dossier(identifiant), meta)
                if jetons is not None:
                    self.depot.noter(identifiant, contexte=jetons)
                self.personnes.compter(meta.get("personne"), "compactage", identifiant, dollars=dollars)
                sys.stderr.write(f"compactage au repos de {identifiant} : {meta.get('contexte')} -> {jetons} jetons\n")
        except Exception as e:  # un compactage raté ne doit rien bloquer : la session reste telle quelle
            sys.stderr.write(f"compactage au repos de {identifiant} : {e!r}\n")
        finally:
            with self.verrou:
                self.compactages.pop(identifiant, None)
            fini.set()


class Requete(BaseHTTPRequestHandler):
    application = None  # posée par servir()
    server_version = "learnAnything"

    def log_message(self, format, *args):
        sys.stderr.write("%s %s\n" % (self.log_date_time_string(), format % args))

    def json(self, code, donnees):
        corps = json.dumps(donnees, ensure_ascii=False).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(corps)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(corps)

    def erreur(self, code, message):
        self.json(code, {"erreur": message})

    def corps_json(self):
        """Le corps de la requête. Exiger du JSON déclaré empêche un autre site de poster ici par un formulaire."""
        if self.headers.get_content_type() != "application/json":
            raise ValueError("Le corps doit être du JSON (Content-Type: application/json).")
        taille = int(self.headers.get("Content-Length") or 0)
        if taille > TAILLE_MAX:
            raise ValueError("Message trop long.")
        donnees = json.loads(self.rfile.read(taille) or b"{}")
        if not isinstance(donnees, dict):
            raise ValueError("Un objet JSON est attendu.")
        return donnees

    def segments(self):
        return [s for s in self.path.split("?", 1)[0].split("/") if s]

    def qui(self):
        """La personne connectée. S'il n'y en a pas, la requête est refusée et on rend None."""
        try:
            personne = self.application.personne(self.headers.get("Cookie", ""))
        except identites.Injoignable as e:
            sys.stderr.write(f"portier ne répond pas : {e}\n")
            self.erreur(503, "Impossible de savoir qui est connecté pour le moment. Réessaie dans un instant.")
            return None
        if personne is None:
            # Jamais de personne par défaut : sans identité, on n'entre pas (une appli à comptes
            # réglée par erreur sur « ouverte à tous » chez portier arrive ici).
            self.erreur(401, "Tu n'es pas connecté. Recharge la page pour te connecter.")
        return personne

    def moi(self, personne):
        app = self.application
        bloquee = app.personnes.bloquee(personne)
        sans_dictee = app.transcrire is not None and app.personnes.sans_dictee(personne)
        return {
            "email": personne["email"],
            "proprietaire": personne["proprietaire"],
            "bloquee": bloquee,
            "message": message_limite() if bloquee else None,
            "deconnexion": app.identite.deconnexion,
            # Le micro : il faut que la dictée soit réglée sur ce serveur, et qu'il reste des minutes ce mois-ci.
            "dictee": app.transcrire is not None and not sans_dictee,
            "message_dictee": message_dictee() if sans_dictee else None,
        }

    def do_GET(self):
        chemin = self.path.split("?", 1)[0]
        app = self.application
        try:
            police = POLICE.fullmatch(chemin)
            if chemin.startswith("/gestion"):
                moi = self.qui()
                if not moi:
                    return
                if not moi["proprietaire"]:
                    return self.erreur(404, "Introuvable.")
            if chemin in FICHIERS or police:
                nom, genre = FICHIERS[chemin] if chemin in FICHIERS else (f"vendor/katex/fonts/{police[1]}", "font/woff2")
                try:
                    with open(os.path.join(FRONT, nom), "rb") as f:
                        corps = dater(f.read()) if nom.endswith(".html") else f.read()
                except FileNotFoundError:
                    return self.erreur(404, "Introuvable.")
                self.send_response(200)
                self.send_header("Content-Type", genre)
                self.send_header("Content-Length", str(len(corps)))
                self.send_header("Cache-Control", "max-age=31536000, immutable" if "/vendor/" in chemin else "no-cache")
                self.end_headers()
                self.wfile.write(corps)
                return
            s = self.segments()
            if s[:1] != ["api"]:
                return self.erreur(404, "Introuvable.")
            moi = self.qui()
            if not moi:
                return
            if s == ["api", "moi"]:
                return self.json(200, self.moi(moi))
            if s == ["api", "gestion"] and moi["proprietaire"]:
                return self.json(200, app.gestion())
            if s == ["api", "parcours"]:
                return self.json(200, {"parcours": app.depot.lister(moi["id"])})
            if len(s) == 4 and s[:2] == ["api", "parcours"] and s[3] == "flux":
                app.depot.dossier(s[2], moi["id"])
                tour = app.tour(s[2])
                if tour is None:  # le tuteur a fini (ou n'a rien en cours) : la page relira le parcours
                    self.send_response(204)
                    self.send_header("Cache-Control", "no-store")
                    self.end_headers()
                    return
                requete = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                try:
                    depuis = int(requete.get("depuis", ["0"])[0])
                except ValueError:
                    return self.erreur(400, "« depuis » est un numéro d'événement.")
                return self.diffuser(tour, depuis)
            if len(s) == 3 and s[:2] == ["api", "parcours"]:
                app.depot.dossier(s[2], moi["id"])
                return self.json(
                    200,
                    {
                        **app.depot.resume(s[2]),
                        "messages": app.depot.messages(s[2]),
                        "noeuds": app.depot.noeuds(s[2]),
                        "en_cours": app.en_cours(s[2]),
                    },
                )
            self.erreur(404, "Introuvable.")
        except Introuvable:
            self.erreur(404, "Ce parcours n'existe pas.")

    def do_POST(self):
        app = self.application
        s = self.segments()
        try:
            moi = self.qui()
            if not moi:
                return
            if s[:2] == ["api", "gestion"] and moi["proprietaire"]:
                return self.gerer(s[2:])
            if s == ["api", "parcours"]:
                corps = self.corps_json()
                identifiant = app.depot.creer(
                    str(corps.get("nom", "")), str(corps.get("objectif", "")), str(corps.get("depart", "")), moi["id"]
                )
                return self.json(201, app.depot.resume(identifiant))
            if len(s) == 4 and s[:2] == ["api", "parcours"] and s[3] in ("messages", "transcription"):
                app.depot.dossier(s[2], moi["id"])
                if app.personnes.bloquee(moi):
                    return self.erreur(429, message_limite())
                if s[3] == "transcription":
                    if app.personnes.sans_dictee(moi):
                        return self.erreur(429, message_dictee())
                    return self.dicter(s[2], moi)
                texte = str(self.corps_json().get("texte", "")).strip()
                if not texte:
                    return self.erreur(400, "Le message est vide.")
                tour = app.envoyer(s[2], texte)
                if tour is None:
                    return self.erreur(409, "Le tuteur est déjà en train de répondre.")
                # Une page ouverte avant que les événements soient numérotés ne sait pas lire les
                # lignes « id: » : seule la page qui les demande les reçoit.
                return self.diffuser(tour, numeros=self.headers.get("X-Flux") == "numerote")
            self.erreur(404, "Introuvable.")
        except Introuvable:
            self.erreur(404, "Ce parcours n'existe pas.")
        except ValueError as e:
            self.erreur(400, str(e))

    def gerer(self, s):
        """Les réglages du propriétaire : les limites de tout le monde, ou celles d'une personne."""
        personnes = self.application.personnes
        corps = self.corps_json()
        # Ce que le front appelle « dollars » et « minutes » : la limite de tuteur et celle de dictée.
        limites = [(champ, corps[nom]) for nom, champ in (("dollars", "limite"), ("minutes", "limite_dictee")) if nom in corps]
        if not limites:
            raise ValueError("Il faut « dollars », « minutes », ou les deux.")
        for champ, valeur in limites:  # tout est vérifié avant de rien régler
            if valeur is not None or s == ["limites"]:
                limite_valide(champ, valeur)
        if s == ["limites"]:
            for champ, valeur in limites:
                personnes.regler_defaut(champ, valeur)
        elif len(s) == 3 and s[0] == "personnes" and s[2] == "limites":
            try:
                for champ, valeur in limites:
                    personnes.regler(s[1], champ, valeur)
            except KeyError:
                return self.erreur(404, "Cette personne n'existe pas.")
        else:
            return self.erreur(404, "Introuvable.")
        self.json(200, self.application.gestion())

    def dicter(self, identifiant, moi):
        """Transcrit l'enregistrement reçu. Les titres des nœuds du parcours servent de vocabulaire attendu."""
        app = self.application
        if app.transcrire is None:
            return self.erreur(503, "La dictée n'est pas réglée sur ce serveur.")
        titres = [n["titre"] for n in app.depot.noeuds(identifiant)]
        # Un type audio/… déclaré, comme le JSON ailleurs : un autre site ne peut pas poster ici.
        genre = transcription.genre_connu(self.headers.get("Content-Type"))
        if not genre:
            return self.erreur(415, "Cet enregistrement n'est pas dans un format accepté.")
        taille = int(self.headers.get("Content-Length") or 0)
        if taille > transcription.TAILLE_MAX:
            return self.erreur(413, "L'enregistrement est trop long.")
        audio = self.rfile.read(taille)
        if not audio:
            return self.erreur(400, "L'enregistrement est vide.")
        try:
            texte, secondes = app.transcrire(audio, genre, titres)
        except transcription.Echec as e:
            return self.erreur(502, str(e))
        if secondes is None:
            # Gemini n'a pas dit ce qu'il a écouté : à défaut, la durée mesurée par le navigateur.
            try:
                secondes = min(max(float(self.headers.get("X-Duree", "")), 0.0), DICTEE_MAX)
            except ValueError:
                secondes = 0.0
            sys.stderr.write(f"dictée : durée non donnée par Gemini, {secondes:.0f} s d'après le navigateur\n")
        app.personnes.compter(moi["id"], "dictee", identifiant, secondes=secondes)
        return self.json(200, {"texte": texte})

    def diffuser(self, tour, depuis=0, numeros=True):
        """Envoie les événements d'un tour au fil de l'eau, à partir du numéro `depuis`."""
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Accel-Buffering", "no")
        self.end_headers()
        try:
            for numerote in tour.suivre(BATTEMENT, depuis):
                if numerote is None:
                    # Un commentaire SSE pendant que le tuteur réfléchit : sans lui, un proxy
                    # (Cloudflare coupe après 100 s de silence) fermerait la liaison.
                    self.wfile.write(b": le tuteur reflechit\n\n")
                else:
                    numero, evenement = numerote
                    rang = f"id: {numero}\n".encode() if numeros else b""
                    self.wfile.write(rang + b"data: " + json.dumps(evenement, ensure_ascii=False).encode() + b"\n\n")
                self.wfile.flush()
        except OSError:
            pass  # le navigateur est parti : le tour continue sans lui


def servir(donnees, ecoute, port, repondre=tuteur.repondre, transcrire=None, **reglages):
    application = Application(donnees, repondre, transcrire, **reglages)
    serveur = ThreadingHTTPServer((ecoute, port), type("Requete", (Requete,), {"application": application}))
    serveur.daemon_threads = True
    return serveur


def main():
    donnees = os.environ.get("APPRENDRE_DONNEES", "donnees")
    ecoute = os.environ.get("APPRENDRE_ECOUTE", "127.0.0.1")
    port = int(os.environ.get("APPRENDRE_PORT", "8420"))
    dictee = transcription.transcrire if transcription.configuree() else None
    portier, hote = os.environ.get("APPRENDRE_PORTIER"), os.environ.get("APPRENDRE_HOTE")
    if portier and not hote:
        sys.exit("APPRENDRE_PORTIER est réglé : il faut aussi APPRENDRE_HOTE, le nom d'hôte de l'appli.")
    identite = identites.Portier(portier, hote) if portier else identites.Seule()
    serveur = servir(donnees, ecoute, port, transcrire=dictee, identite=identite)
    print(
        f"learnAnything écoute sur http://{ecoute}:{port} (données : {os.path.abspath(donnees)} ; "
        f"dictée : {'oui' if dictee else 'non, pas de clé Gemini'} ; "
        f"comptes : {f'portier, pour {hote}' if portier else 'non, une seule personne (pas de portier)'})",
        flush=True,
    )
    try:
        serveur.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
