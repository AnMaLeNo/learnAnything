#!/usr/bin/env python3
"""Le back de learnAnything : sert le front, tient les parcours, fait parler le tuteur.

    GET  /                               le front
    GET  /api/parcours                   la liste des parcours
    POST /api/parcours                   {"nom", "objectif", "depart"} : crée un parcours
    GET  /api/parcours/<id>              sa conversation, ses nœuds, et s'il est en train de répondre
    POST /api/parcours/<id>/messages     {"texte": …} : envoie un message au tuteur ; la réponse arrive
                                         au fil de l'eau (text/event-stream, un événement JSON par ligne « data: »)
    POST /api/parcours/<id>/transcription   un enregistrement de la voix (Content-Type: audio/…) : rend {"texte": …}

Réglages, par l'environnement :
    APPRENDRE_DONNEES   dossier des données (défaut : ./donnees)
    APPRENDRE_ECOUTE    adresse d'écoute (défaut : 127.0.0.1)
    APPRENDRE_PORT      port (défaut : 8420)
    APPRENDRE_MODELE    modèle du tuteur (défaut : opus)
    APPRENDRE_EFFORT    niveau de raisonnement du tuteur (low, medium, high…)
    APPRENDRE_GEMINI_CLE   clé d'API Gemini, pour la dictée (voir transcription.py) ; sans elle, pas de micro

Quand un parcours reste REPOS secondes sans message et que la session de son
tuteur est grosse, le back la fait compacter (voir tuteur.py) : elle est encore
dans le cache de Claude, qui se perd au bout d'une heure, et la reprise coûtera
ainsi bien moins cher.

Aucune dépendance hors de la bibliothèque standard. Le serveur ne gère pas de
comptes : il est fait pour une personne, derrière un proxy qui garde la porte.
"""

import json
import os
import re
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import transcription  # noqa: E402
import tuteur  # noqa: E402
from parcours import Depot, Introuvable  # noqa: E402

FRONT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "front")
FICHIERS = {
    "/": ("index.html", "text/html; charset=utf-8"),
    "/app.js": ("app.js", "text/javascript; charset=utf-8"),
    "/style.css": ("style.css", "text/css; charset=utf-8"),
    "/vendor/katex/katex.min.js": ("vendor/katex/katex.min.js", "text/javascript; charset=utf-8"),
    "/vendor/katex/katex.min.css": ("vendor/katex/katex.min.css", "text/css; charset=utf-8"),
}
POLICE = re.compile(r"/vendor/katex/fonts/([A-Za-z0-9_-]+\.woff2)")
TAILLE_MAX = 200_000  # octets : de quoi coller une offre entière, pas un livre
BATTEMENT = 15  # secondes de silence avant d'envoyer un signe de vie sur une réponse en cours
REPOS = 45 * 60  # secondes sans message avant de compacter une grosse session
CACHE = 55 * 60  # au-delà, la session n'est plus dans le cache de Claude : la compacter ne rapporte plus rien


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

    def suivre(self, battement=None):
        """Rend les événements au fil de l'eau ; None quand rien n'est arrivé depuis `battement` secondes."""
        rang = 0
        while True:
            with self.condition:
                if rang >= len(self.evenements) and not self.fini:
                    self.condition.wait(battement)
                nouveaux = self.evenements[rang:]
                fini = self.fini
            if not nouveaux and not fini:
                yield None
                continue
            yield from nouveaux
            rang += len(nouveaux)
            if fini and not nouveaux:
                return


class Application:
    def __init__(self, donnees, repondre=tuteur.repondre, transcrire=None, compacter=tuteur.compacter,
                 repos=REPOS, seuil=tuteur.COMPACTAGE_AU_REPOS):
        self.depot = Depot(donnees)
        self.repondre = repondre
        self.transcrire = transcrire  # None : pas de dictée sur cette installation
        self.compacter = compacter
        self.repos = repos
        self.seuil = seuil
        self.tours = {}  # parcours en train de répondre → Tour
        self.minuteurs = {}  # parcours → le minuteur qui le compactera s'il reste au repos
        self.compactages = {}  # parcours en train d'être compacté → l'événement qui dit quand c'est fini
        self.verrou = threading.Lock()
        # Au démarrage, les parcours quittés depuis peu retrouvent leur minuteur.
        for p in self.depot.lister():
            ecoule = time.time() - (self.depot.meta(p["id"]).get("dernier_tour") or 0)
            if ecoule < CACHE:
                self._attendre_le_repos(p["id"], max(self.repos - ecoule, 0))

    def en_cours(self, identifiant):
        with self.verrou:
            return identifiant in self.tours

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
                jetons = self.compacter(self.depot.dossier(identifiant), meta)
                if jetons is not None:
                    self.depot.noter(identifiant, contexte=jetons)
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

    def do_GET(self):
        chemin = self.path.split("?", 1)[0]
        app = self.application
        try:
            police = POLICE.fullmatch(chemin)
            if chemin in FICHIERS or police:
                nom, genre = FICHIERS[chemin] if chemin in FICHIERS else (f"vendor/katex/fonts/{police[1]}", "font/woff2")
                try:
                    with open(os.path.join(FRONT, nom), "rb") as f:
                        corps = f.read()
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
            if s == ["api", "parcours"]:
                return self.json(200, {"parcours": app.depot.lister(), "dictee": app.transcrire is not None})
            if len(s) == 3 and s[:2] == ["api", "parcours"]:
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
            if s == ["api", "parcours"]:
                corps = self.corps_json()
                identifiant = app.depot.creer(
                    str(corps.get("nom", "")), str(corps.get("objectif", "")), str(corps.get("depart", ""))
                )
                return self.json(201, app.depot.resume(identifiant))
            if len(s) == 4 and s[:2] == ["api", "parcours"] and s[3] == "messages":
                texte = str(self.corps_json().get("texte", "")).strip()
                if not texte:
                    return self.erreur(400, "Le message est vide.")
                tour = app.envoyer(s[2], texte)
                if tour is None:
                    return self.erreur(409, "Le tuteur est déjà en train de répondre.")
                return self.diffuser(tour)
            if len(s) == 4 and s[:2] == ["api", "parcours"] and s[3] == "transcription":
                return self.dicter(s[2])
            self.erreur(404, "Introuvable.")
        except Introuvable:
            self.erreur(404, "Ce parcours n'existe pas.")
        except ValueError as e:
            self.erreur(400, str(e))

    def dicter(self, identifiant):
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
            return self.json(200, {"texte": app.transcrire(audio, genre, titres)})
        except transcription.Echec as e:
            return self.erreur(502, str(e))

    def diffuser(self, tour):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Accel-Buffering", "no")
        self.end_headers()
        try:
            for evenement in tour.suivre(BATTEMENT):
                if evenement is None:
                    # Un commentaire SSE pendant que le tuteur réfléchit : sans lui, un proxy
                    # (Cloudflare coupe après 100 s de silence) fermerait la liaison.
                    self.wfile.write(b": le tuteur reflechit\n\n")
                else:
                    self.wfile.write(b"data: " + json.dumps(evenement, ensure_ascii=False).encode() + b"\n\n")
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
    serveur = servir(donnees, ecoute, port, transcrire=dictee)
    print(
        f"learnAnything écoute sur http://{ecoute}:{port} (données : {os.path.abspath(donnees)} ; "
        f"dictée : {'oui' if dictee else 'non, pas de clé Gemini'})",
        flush=True,
    )
    try:
        serveur.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
