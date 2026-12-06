"""Tests du back, avec un faux tuteur à la place de Claude."""

import http.server
import json
import os
import re
import socketserver
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "back"))
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "tuteur"))
import identite  # noqa: E402
import noeuds  # noqa: E402
import personnes  # noqa: E402
import serveur  # noqa: E402
import transcription  # noqa: E402
import tuteur  # noqa: E402


def faux_tuteur(dossier, meta, texte):
    """Répond comme le vrai : une session, du texte au fil de l'eau, un nœud créé."""
    yield {"type": "session", "session": "session-1" if not meta.get("session") else meta["session"] + "+"}
    yield {"type": "texte", "texte": "Bon"}
    yield {"type": "texte", "texte": "jour."}
    yield {"type": "message", "texte": f"Bonjour. Tu as dit : {texte}"}
    if texte == "panne":
        raise RuntimeError("boum")
    noeuds.creer_noeud(os.path.join(dossier, "noeuds.json"), f"Notion de {texte}", "Une explication.")
    yield {"type": "outil", "outil": "creer_noeud", "entree": {"titre": f"Notion de {texte}"}}
    # La taille de la session : le back la note, le front ne la reçoit pas.
    yield {"type": "contexte", "jetons": 120_000 if texte == "long" else 5_000}
    # Ce que le tour a coûté : le back le compte à la personne, le front ne le reçoit pas.
    yield {"type": "cout", "dollars": 2.0 if texte.startswith("cher") else 0.25}
    yield {"type": "fin"}


class FauxPortier:
    """À la place de portier : le cookie « qui=<prénom> » dit qui est là ; Antoine est le propriétaire."""

    deconnexion = "/_portier/deconnexion"

    def qui(self, cookie):
        prenom = cookie.removeprefix("qui=") if cookie.startswith("qui=") else ""
        if prenom == "panne":
            raise identite.Injoignable("socket fermé")
        return {"email": f"{prenom}@exemple.com", "proprietaire": prenom == "antoine"} if prenom else None

    def portail(self):
        return "https://auth.exemple.com"


class ServeurTest(unittest.TestCase):
    def fausse_dictee(self, audio, genre, vocabulaire):
        """À la place de Gemini : note ce qu'elle reçoit, rend un texte et la durée écoutée, en secondes."""
        self.dictees.append((audio, genre, list(vocabulaire)))
        if audio == b"panne":
            raise transcription.Echec("Gemini ne répond pas.")
        # « long » : dix minutes de voix ; « muet » : Gemini ne dit pas ce qu'il a écouté.
        return "Bonjour le tuteur.", {b"long": 600.0, b"muet": None}.get(audio, 30.0)

    def setUp(self):
        self.donnees = tempfile.TemporaryDirectory()
        self.dictees = []
        self.demarrer()

    def demarrer(self):
        self.serveur = serveur.servir(self.donnees.name, "127.0.0.1", 0, faux_tuteur, self.fausse_dictee, identite=FauxPortier())
        self.base = f"http://127.0.0.1:{self.serveur.server_address[1]}"
        threading.Thread(target=self.serveur.serve_forever, daemon=True).start()

    def tearDown(self):
        self.serveur.shutdown()
        self.serveur.server_close()
        self.donnees.cleanup()

    def appel(self, chemin, corps=None, genre="application/json", qui="alice", duree=None):
        requete = urllib.request.Request(self.base + chemin, headers={"X-Flux": "numerote"})
        if qui:
            requete.add_header("Cookie", f"qui={qui}")
        if duree is not None:
            requete.add_header("X-Duree", str(duree))
        if corps is not None:
            requete.data = corps if isinstance(corps, bytes) else json.dumps(corps).encode()
            requete.add_header("Content-Type", genre)
        try:
            with urllib.request.urlopen(requete, timeout=10) as r:
                return r.status, r.headers.get_content_type(), r.read().decode(errors="replace")
        except urllib.error.HTTPError as e:
            return e.code, e.headers.get_content_type(), e.read().decode()

    def creer(self, qui="alice"):
        code, _, corps = self.appel("/api/parcours", {"nom": "Stage ML", "objectif": "Décrocher le stage.", "depart": "Les additions."}, qui=qui)
        self.assertEqual(code, 201)
        return json.loads(corps)["id"]

    def lire(self, chemin, qui="alice"):
        code, _, corps = self.appel(chemin, qui=qui)
        self.assertEqual(code, 200, corps)
        return json.loads(corps)

    def parler(self, identifiant, texte, qui="alice"):
        code, genre, corps = self.appel(f"/api/parcours/{identifiant}/messages", {"texte": texte}, qui=qui)
        self.assertEqual((code, genre), (200, "text/event-stream"))
        return [e for _, e in self.evenements(corps)]

    @staticmethod
    def evenements(corps):
        """Les événements d'un flux, chacun avec son numéro : [(numéro, événement), …]."""
        rendus = []
        for bloc in corps.split("\n\n"):
            lignes = dict(l.split(": ", 1) for l in bloc.split("\n") if ": " in l and not l.startswith(":"))
            if "data" in lignes:
                rendus.append((int(lignes["id"]), json.loads(lignes["data"])))
        return rendus

    def test_front(self):
        for chemin, genre in (("/", "text/html"), ("/app.js", "text/javascript"), ("/style.css", "text/css"),
                              ("/vendor/katex/katex.min.js", "text/javascript"),
                              ("/vendor/katex/fonts/KaTeX_Main-Regular.woff2", "font/woff2")):
            code, recu, _ = self.appel(chemin)
            self.assertEqual((code, recu), (200, genre), chemin)
        # Les pages appellent leurs scripts par une adresse qui change avec leur contenu : pas de vieux script en mémoire.
        for page, scripts in (("/", ("app.js", "style.css")), ("/gestion", ("gestion.js", "style.css"))):
            corps = self.appel(page, qui="antoine")[2]
            for nom in scripts:
                adresse = re.search(rf'"({nom}\?v=[0-9a-f]{{12}})"', corps)
                self.assertIsNotNone(adresse, (page, nom))
                self.assertEqual(self.appel("/" + adresse[1], qui="antoine")[0], 200)
        for chemin in ("/../back/serveur.py", "/vendor/katex/fonts/../../../app.js", "/vendor/katex/fonts/absent.woff2", "/api/parcours/../x"):
            self.assertEqual(self.appel(chemin)[0], 404, chemin)

    def test_parcours_et_conversation(self):
        self.assertEqual(json.loads(self.appel("/api/parcours")[2]), {"parcours": []})
        identifiant = self.creer()
        self.assertEqual(identifiant, "stage-ml")
        self.assertEqual(self.creer(), "stage-ml-2")

        evenements = self.parler(identifiant, "Commençons.")
        self.assertEqual([e["type"] for e in evenements], ["texte", "texte", "message", "outil", "fin", "termine"])
        self.assertEqual([n["titre"] for n in evenements[3]["noeuds"]], ["Notion de Commençons."])
        self.parler(identifiant, "suite")

        etat = json.loads(self.appel(f"/api/parcours/{identifiant}")[2])
        self.assertEqual((etat["objectif"], etat["depart"], etat["en_cours"]), ("Décrocher le stage.", "Les additions.", False))
        self.assertEqual([m["role"] for m in etat["messages"]], ["eleve", "tuteur", "outil", "eleve", "tuteur", "outil"])
        self.assertEqual([n["titre"] for n in etat["noeuds"]], ["Notion de Commençons.", "Notion de suite"])
        # La session rendue au premier tour est celle que reçoit le second.
        with open(os.path.join(self.donnees.name, "parcours", identifiant, "parcours.json")) as f:
            self.assertEqual(json.load(f)["session"], "session-1+")
        liste = {p["id"]: p["noeuds"] for p in json.loads(self.appel("/api/parcours")[2])["parcours"]}
        self.assertEqual(liste, {"stage-ml": 2, "stage-ml-2": 0})

    def test_une_panne_du_tuteur_ne_bloque_pas_le_parcours(self):
        identifiant = self.creer()
        evenements = self.parler(identifiant, "panne")
        self.assertEqual([e["type"] for e in evenements][-2:], ["erreur", "termine"])
        etat = json.loads(self.appel(f"/api/parcours/{identifiant}")[2])
        self.assertFalse(etat["en_cours"])
        self.assertEqual(etat["messages"][-1]["role"], "erreur")

    def test_refus(self):
        identifiant = self.creer()
        self.assertEqual(self.appel("/api/parcours", {"nom": "x", "objectif": "", "depart": "y"})[0], 400)
        self.assertEqual(self.appel(f"/api/parcours/{identifiant}/messages", {"texte": "  "})[0], 400)
        self.assertEqual(self.appel(f"/api/parcours/{identifiant}/messages", {"texte": "x"}, genre="text/plain")[0], 400)
        self.assertEqual(self.appel("/api/parcours/inconnu")[0], 404)
        self.assertEqual(self.appel("/api/parcours/inconnu/messages", {"texte": "x"})[0], 404)

    def test_chacun_ses_parcours(self):
        d_alice, d_bob = self.creer("alice"), self.creer("bob")
        self.parler(d_alice, "gradient", "alice")
        self.assertEqual([p["id"] for p in self.lire("/api/parcours", "alice")["parcours"]], [d_alice])
        self.assertEqual([p["id"] for p in self.lire("/api/parcours", "bob")["parcours"]], [d_bob])
        # Le parcours d'un autre est introuvable, pour tout le monde, le propriétaire compris.
        for qui in ("bob", "antoine"):
            self.assertEqual(self.appel(f"/api/parcours/{d_alice}", qui=qui)[0], 404)
            self.assertEqual(self.appel(f"/api/parcours/{d_alice}/messages", {"texte": "x"}, qui=qui)[0], 404)
            self.assertEqual(self.appel(f"/api/parcours/{d_alice}/transcription", b"son", "audio/webm", qui=qui)[0], 404)
        self.assertEqual(len(self.lire(f"/api/parcours/{d_alice}", "alice")["messages"]), 3)
        moi = self.lire("/api/moi", "alice")
        self.assertEqual((moi["email"], moi["proprietaire"], moi["bloquee"], moi["dictee"]), ("alice@exemple.com", False, False, True))
        self.assertEqual(moi["deconnexion"], "/_portier/deconnexion")

    def test_sans_identite_on_n_entre_pas(self):
        identifiant = self.creer()
        for chemin in ("/api/moi", "/api/parcours", f"/api/parcours/{identifiant}", "/api/gestion", "/gestion"):
            self.assertEqual(self.appel(chemin, qui=None)[0], 401, chemin)
        self.assertEqual(self.appel("/api/parcours", {"nom": "x", "objectif": "x", "depart": "x"}, qui=None)[0], 401)
        self.assertEqual(self.appel(f"/api/parcours/{identifiant}/messages", {"texte": "x"}, qui=None)[0], 401)
        # Portier ne répond pas : on ne sait pas qui est là, donc personne n'entre.
        self.assertEqual(self.appel("/api/parcours", qui="panne")[0], 503)

    def test_limite_du_mois(self):
        identifiant = self.creer()
        self.parler(identifiant, "cher 1")  # 2 $
        self.assertFalse(self.lire("/api/moi")["bloquee"])
        self.parler(identifiant, "cher 2")
        self.parler(identifiant, "cher 3")  # 6 $ : la limite par défaut, 5 $, est passée
        moi = self.lire("/api/moi")
        self.assertTrue(moi["bloquee"])
        self.assertIn("limite", moi["message"])
        code, _, corps = self.appel(f"/api/parcours/{identifiant}/messages", {"texte": "encore"})
        self.assertEqual((code, json.loads(corps)["erreur"]), (429, moi["message"]))
        self.assertEqual(self.appel(f"/api/parcours/{identifiant}/transcription", b"son", "audio/webm")[0], 429)
        # Elle relit tout, et les autres ne sont pas touchés.
        self.assertEqual(len(self.lire(f"/api/parcours/{identifiant}")["messages"]), 9)
        self.parler(self.creer("bob"), "cher", "bob")
        # Le propriétaire n'a pas de limite.
        d_antoine = self.creer("antoine")
        for n in range(4):
            self.parler(d_antoine, f"cher {n}", "antoine")
        self.assertFalse(self.lire("/api/moi", "antoine")["bloquee"])
        # La dépense survit à un redémarrage : elle est relue dans le journal.
        self.serveur.shutdown()
        self.serveur.server_close()
        self.demarrer()
        self.assertTrue(self.lire("/api/moi")["bloquee"])
        # Le propriétaire relève sa limite : elle peut de nouveau écrire.
        alice = next(p for p in self.lire("/api/gestion", "antoine")["personnes"] if p["email"] == "alice@exemple.com")
        self.assertEqual((alice["dollars"], alice["bloquee"], alice["limite"], alice["parcours"]), (6.0, True, None, 1))
        self.assertEqual(self.appel(f"/api/gestion/personnes/{alice['id']}/limites", {"dollars": 10}, qui="antoine")[0], 200)
        self.assertFalse(self.lire("/api/moi")["bloquee"])
        self.parler(identifiant, "suite")

    def test_gestion(self):
        self.creer("alice")
        # Réservée au propriétaire : pour les autres, elle n'existe pas.
        for chemin in ("/gestion", "/gestion.js", "/api/gestion"):
            self.assertEqual(self.appel(chemin, qui="alice")[0], 404, chemin)
            self.assertEqual(self.appel(chemin, qui="antoine")[0], 200, chemin)
        self.assertEqual(self.appel("/api/gestion/limites", {"dollars": 0}, qui="alice")[0], 404)
        gestion = self.lire("/api/gestion", "antoine")
        self.assertEqual((gestion["limite"], gestion["limite_dictee"], gestion["portail"]), (5.0, 60.0, "https://auth.exemple.com"))
        self.assertEqual([(p["email"], p["proprietaire"]) for p in gestion["personnes"]],
                         [("antoine@exemple.com", True), ("alice@exemple.com", False)])
        alice = gestion["personnes"][1]["id"]
        # Une limite pour tout le monde, puis une limite propre à Alice, puis le retour à celle de tout le monde.
        code, _, corps = self.appel("/api/gestion/limites", {"dollars": 0.2}, qui="antoine")
        self.assertEqual((code, json.loads(corps)["limite"], json.loads(corps)["limite_dictee"]), (200, 0.2, 60.0))
        self.parler(self.creer("alice"), "gradient")  # 0,25 $
        self.assertTrue(self.lire("/api/moi")["bloquee"])
        self.appel(f"/api/gestion/personnes/{alice}/limites", {"dollars": 3}, qui="antoine")
        self.assertFalse(self.lire("/api/moi")["bloquee"])
        self.appel(f"/api/gestion/personnes/{alice}/limites", {"dollars": None}, qui="antoine")
        self.assertTrue(self.lire("/api/moi")["bloquee"])
        # Rien n'est réglé si l'une des deux valeurs est refusée.
        for refuse in ({"dollars": -1}, {"dollars": "5"}, {"dollars": True}, {}, {"dollars": 9, "minutes": -1}, {"minutes": None}):
            self.assertEqual(self.appel("/api/gestion/limites", refuse, qui="antoine")[0], 400, refuse)
        self.assertEqual(self.lire("/api/gestion", "antoine")["limite"], 0.2)
        self.assertEqual(self.appel("/api/gestion/personnes/absent/limites", {"dollars": 1}, qui="antoine")[0], 404)

    def test_limite_de_dictee(self):
        identifiant = self.creer()
        chemin = f"/api/parcours/{identifiant}/transcription"
        gestion = json.loads(self.appel("/api/gestion/limites", {"minutes": 10.5}, qui="antoine")[2])
        self.assertEqual((gestion["limite"], gestion["limite_dictee"]), (5.0, 10.5))
        self.assertEqual(self.appel(chemin, b"long", "audio/webm")[0], 200)  # dix minutes
        moi = self.lire("/api/moi")
        self.assertEqual((moi["dictee"], moi["message_dictee"], moi["bloquee"]), (True, None, False))
        self.assertEqual(self.appel(chemin, b"son", "audio/webm")[0], 200)  # trente secondes : la limite est atteinte
        moi = self.lire("/api/moi")
        self.assertEqual((moi["dictee"], moi["bloquee"]), (False, False))
        self.assertIn("minutes de dictée", moi["message_dictee"])
        code, _, corps = self.appel(chemin, b"son", "audio/webm")
        self.assertEqual((code, json.loads(corps)["erreur"]), (429, moi["message_dictee"]))
        # Sans micro, elle écrit toujours au tuteur ; et la dictée ne coûte aucun dollar.
        self.parler(identifiant, "gradient")
        alice = self.lire("/api/gestion", "antoine")["personnes"][1]
        self.assertEqual((alice["minutes"], alice["sans_dictee"], alice["dollars"], alice["bloquee"]), (10.5, True, 0.25, False))
        # Une limite de dictée à elle lui rend le micro ; le propriétaire, lui, n'en a pas.
        self.appel(f"/api/gestion/personnes/{alice['id']}/limites", {"minutes": 30}, qui="antoine")
        self.assertTrue(self.lire("/api/moi")["dictee"])
        d_antoine = self.creer("antoine")
        for _ in range(3):
            self.assertEqual(self.appel(f"/api/parcours/{d_antoine}/transcription", b"long", "audio/webm", qui="antoine")[0], 200)
        self.assertTrue(self.lire("/api/moi", "antoine")["dictee"])
        # Si Gemini ne dit pas ce qu'il a écouté, c'est la durée mesurée par le navigateur qui compte, dix minutes au plus.
        self.appel(chemin, b"muet", "audio/webm", duree=90)
        self.assertEqual(self.lire("/api/gestion", "antoine")["personnes"][1]["minutes"], 12.0)
        self.appel(chemin, b"muet", "audio/webm", duree=99999)
        self.assertEqual(self.lire("/api/gestion", "antoine")["personnes"][1]["minutes"], 22.0)

    def test_les_parcours_d_avant_les_comptes_reviennent_au_proprietaire(self):
        ancien = self.creer("alice")
        depot = self.serveur.RequestHandlerClass.application.depot
        meta = depot.meta(ancien)
        del meta["personne"]
        with open(os.path.join(depot.dossier(ancien), "parcours.json"), "w", encoding="utf-8") as f:
            json.dump(meta, f)
        self.serveur.shutdown()
        self.serveur.server_close()
        self.demarrer()
        # Tant que le propriétaire n'est pas venu, personne ne le voit.
        self.assertEqual(self.lire("/api/parcours", "alice")["parcours"], [])
        self.assertEqual([p["id"] for p in self.lire("/api/parcours", "antoine")["parcours"]], [ancien])
        self.assertEqual(self.lire("/api/parcours", "alice")["parcours"], [])

    def test_dictee(self):
        identifiant = self.creer()
        self.parler(identifiant, "gradient")
        chemin = f"/api/parcours/{identifiant}/transcription"
        code, _, corps = self.appel(chemin, b"\x1aE\xdf\xa3du son", "audio/webm;codecs=opus")
        self.assertEqual((code, json.loads(corps)), (200, {"texte": "Bonjour le tuteur."}))
        # Chacun son compteur : des dollars pour le tuteur (0,25 $ le tour), des minutes pour la dictée (30 s).
        comptes = self.serveur.RequestHandlerClass.application.personnes
        alice = comptes.venir("alice@exemple.com", False)["id"]
        self.assertEqual((comptes.dollars(alice), comptes.minutes(alice)), (0.25, 0.5))
        # L'enregistrement arrive tel quel, et les titres des nœuds servent de vocabulaire.
        self.assertEqual(self.dictees, [(b"\x1aE\xdf\xa3du son", "audio/webm", ["Notion de gradient"])])
        self.assertEqual(self.appel(chemin, b"son", "audio/mp4")[0], 200)
        self.assertEqual(self.dictees[-1][1], "audio/m4a")

        self.assertEqual(self.appel(chemin, b"", "audio/webm")[0], 400)
        self.assertEqual(self.appel(chemin, {"texte": "x"})[0], 415)
        self.assertEqual(self.appel(chemin, b"son", "text/plain")[0], 415)
        self.assertEqual(self.appel("/api/parcours/absent/transcription", b"son", "audio/webm")[0], 404)
        code, _, corps = self.appel(chemin, b"panne", "audio/webm")
        self.assertEqual((code, json.loads(corps)), (502, {"erreur": "Gemini ne répond pas."}))


class TourTest(unittest.TestCase):
    def test_un_signe_de_vie_quand_rien_n_arrive(self):
        tour = serveur.Tour()
        suite = tour.suivre(battement=0.01)
        self.assertIsNone(next(suite))
        tour.ajouter({"type": "texte"})
        self.assertEqual(next(suite), (0, {"type": "texte"}))
        tour.ajouter({"type": "termine"}, fini=True)
        self.assertEqual(list(suite), [(1, {"type": "termine"})])
        # Reprendre le fil à un numéro donné : ni perte ni répétition.
        self.assertEqual(list(tour.suivre(depuis=1)), [(1, {"type": "termine"})])
        self.assertEqual(list(tour.suivre(depuis=2)), [])


class ConsignesTest(unittest.TestCase):
    def test_les_consignes_portent_les_regles_l_objectif_et_le_depart(self):
        texte = tuteur.consignes({"objectif": "Décrocher le stage.", "depart": "Les additions."})
        self.assertTrue(texte.startswith("# Tuteur"))
        self.assertIn("## L'objectif de la personne\n\nDécrocher le stage.", texte)
        self.assertTrue(texte.endswith("## Son point de départ\n\nLes additions.\n"))

    def test_le_tuteur_est_lance_sans_rien_de_la_machine(self):
        cmd = tuteur.commande("/donnees/parcours/x", "abc")
        for option in ("--setting-sources", "--strict-mcp-config", "--disable-slash-commands", "--no-chrome", "--tools"):
            self.assertIn(option, cmd)
        self.assertEqual(cmd[cmd.index("--tools") + 1], "")
        self.assertEqual(cmd[cmd.index("--resume") + 1], "abc")
        self.assertNotIn("--resume", tuteur.commande("/donnees/parcours/x", None))

    def test_la_session_se_compacte_sans_resumer_les_consignes(self):
        cmd = tuteur.commande("/donnees/parcours/x", "abc")
        # Claude Code compacte de lui-même à 150 000 jetons, soit une fenêtre réglée 33 000 plus haut.
        self.assertEqual(cmd[cmd.index("--autocompact") + 1], "183000")
        # Les consignes sont relues à chaque message, et la consigne de résumé est donnée à chaque compactage.
        self.assertEqual(cmd[cmd.index("--system-prompt-snapshot") + 1], "off")
        crochet = json.loads(cmd[cmd.index("--settings") + 1])["hooks"]["PreCompact"][0]["hooks"][0]
        self.assertEqual(crochet["command"], f"cat {tuteur.RESUME}")
        with open(tuteur.RESUME, encoding="utf-8") as f:
            self.assertIn("lister_noeuds", f.read())
        # `/compact` n'est accepté que si les commandes de Claude Code ne sont pas coupées.
        self.assertIn("--disable-slash-commands", cmd)
        self.assertNotIn("--disable-slash-commands", tuteur.commande("/donnees/parcours/x", "abc", compacter=True))


class CoutTest(unittest.TestCase):
    def test_le_cout_d_un_tour_est_ce_qui_s_ajoute_au_total_de_la_session(self):
        with tempfile.TemporaryDirectory() as dossier:
            cout = lambda session, total, reprise=True: round(
                tuteur._cout(dossier, {"session_id": session, "total_cost_usd": total}, reprise), 6)
            # Claude Code donne le coût de toute la session : chaque tour ne compte que sa part.
            self.assertEqual([cout("s1", 0.04, False), cout("s1", 0.05), cout("s1", 0.12)], [0.04, 0.01, 0.07])
            # Une session neuve repart de zéro ; un total qui recule aussi.
            self.assertEqual([cout("s2", 0.03, False), cout("s2", 0.01)], [0.03, 0.01])
            self.assertEqual(tuteur._cout(dossier, {"session_id": "s2"}, True), 0.0)
            # Une session reprise dont on ne sait rien (un parcours d'avant, ou venu d'une autre machine) :
            # son passé n'est pas compté, seulement ce qui suit.
            self.assertEqual([cout("s3", 0.53), cout("s3", 0.60)], [0.0, 0.07])


class TranscriptionTest(unittest.TestCase):
    def test_demande_a_gemini(self):
        os.environ["APPRENDRE_GEMINI_CLE"] = "cle-d-essai"
        self.addCleanup(os.environ.pop, "APPRENDRE_GEMINI_CLE")
        demande = transcription.requete(b"son", "audio/webm", ["Le gradient", " Le  gradient ", "", "La sigmoïde"])
        self.assertEqual(demande["model"], "gemini-3.5-transcribe")
        self.assertEqual(demande["input"], [{"type": "audio", "data": "c29u", "mime_type": "audio/webm"}])
        self.assertEqual(
            demande["generation_config"]["transcription_config"],
            {"mode": "smart", "language_codes": ["fr-FR"], "custom_vocabulary": ["Le gradient", "La sigmoïde"]},
        )
        self.assertNotIn("custom_vocabulary", transcription.requete(b"son", "audio/webm")["generation_config"]["transcription_config"])
        reponse = {"id": "i", "status": "completed", "steps": [{"type": "model_output", "content": [{"text": " Bonjour. "}]}]}
        self.assertEqual(transcription.texte_de(reponse), "Bonjour.")
        self.assertEqual(transcription.texte_de({"status": "completed"}), "")
        # La durée écoutée : 25 jetons audio par seconde, d'après le tarif de Gemini.
        lu = {"usage": {"total_tokens": 1501, "input_tokens_by_modality": [{"modality": "text", "tokens": 1}, {"modality": "audio", "tokens": 1500}]}}
        self.assertEqual(transcription.duree_de(lu), 60.0)
        self.assertIsNone(transcription.duree_de({"status": "completed"}))
        # La clé de Gemini reste au back : le tuteur ne la reçoit pas. Le jeton de Claude, lui, est pour lui.
        os.environ["CLAUDE_CODE_OAUTH_TOKEN"] = "jeton-d-essai"
        self.addCleanup(os.environ.pop, "CLAUDE_CODE_OAUTH_TOKEN")
        self.assertNotIn("APPRENDRE_GEMINI_CLE", tuteur.environnement())
        self.assertEqual(tuteur.environnement()["CLAUDE_CODE_OAUTH_TOKEN"], "jeton-d-essai")


class ReposTest(unittest.TestCase):
    """Un parcours laissé au repos : sa session est compactée si elle est grosse, et seulement alors."""

    def setUp(self):
        self.donnees = tempfile.TemporaryDirectory()
        self.addCleanup(self.donnees.cleanup)
        self.journal = []
        self.reprendre = threading.Event()
        self.reprendre.set()

    def tuteur(self, dossier, meta, texte):
        self.journal.append(f"tour {texte}")
        yield from faux_tuteur(dossier, meta, texte)

    def compacter(self, dossier, meta):
        self.journal.append(f"compactage à {meta['contexte']}")
        self.reprendre.wait(5)
        self.journal.append("compactage fini")
        return 2_000, 0.5

    def application(self, **reglages):
        return serveur.Application(self.donnees.name, self.tuteur, compacter=self.compacter, seuil=100_000, **reglages)

    def parler(self, app, identifiant, texte):
        return [e["type"] for _, e in app.envoyer(identifiant, texte).suivre()]

    def attendre(self, condition):
        fin = time.time() + 5
        while not condition() and time.time() < fin:
            time.sleep(0.01)
        self.assertTrue(condition())

    def test_compactage_au_repos(self):
        app = self.application(repos=0.05)
        alice = app.personnes.venir("alice@exemple.com", False)["id"]
        identifiant = app.depot.creer("Stage ML", "Décrocher le stage.", "Les additions.", alice)
        # Une petite session n'est pas compactée.
        self.assertNotIn("contexte", self.parler(app, identifiant, "court"))
        self.assertEqual(app.depot.meta(identifiant)["contexte"], 5_000)
        time.sleep(0.3)
        self.assertEqual(self.journal, ["tour court"])
        # Une grosse l'est, une fois le repos écoulé ; un message arrivé pendant le résumé passe juste après.
        self.reprendre.clear()
        self.parler(app, identifiant, "long")
        self.attendre(lambda: "compactage à 120000" in self.journal)
        tour = app.envoyer(identifiant, "suite")
        time.sleep(0.1)
        self.assertEqual(self.journal[-1], "compactage à 120000")
        self.reprendre.set()
        list(tour.suivre())
        self.assertEqual(self.journal, ["tour court", "tour long", "compactage à 120000", "compactage fini", "tour suite"])
        # Trois tours à 0,25 $ et le résumé à 0,50 $, comptés à la personne du parcours.
        self.assertAlmostEqual(app.personnes.dollars(alice), 1.25)

    def test_pas_de_compactage_tant_qu_on_travaille(self):
        app = self.application(repos=0.3)
        identifiant = app.depot.creer("Stage ML", "Décrocher le stage.", "Les additions.", "p1")
        self.parler(app, identifiant, "long")
        time.sleep(0.15)
        self.parler(app, identifiant, "long")  # le repos repart de zéro
        time.sleep(0.2)
        self.assertEqual(self.journal, ["tour long", "tour long"])
        self.attendre(lambda: "compactage fini" in self.journal)
        self.attendre(lambda: app.depot.meta(identifiant)["contexte"] == 2_000)

    def test_au_demarrage_un_parcours_quitte_depuis_peu_retrouve_son_minuteur(self):
        depot = serveur.Depot(self.donnees.name)
        recent, ancien = depot.creer("Récent", "x", "y", "p1"), depot.creer("Ancien", "x", "y", "p1")
        depot.noter(recent, session="s", contexte=120_000, dernier_tour=time.time() - 10)
        depot.noter(ancien, session="s", contexte=120_000, dernier_tour=time.time() - 2 * 3600)
        self.application(repos=10.05)
        self.attendre(lambda: "compactage fini" in self.journal)
        time.sleep(0.1)
        self.assertEqual(self.journal, ["compactage à 120000", "compactage fini"])


class SeuleTest(unittest.TestCase):
    """Sans portier ni clé Gemini : le serveur est à une seule personne, sa propriétaire, et n'a pas de micro."""

    def test_seule_et_sans_dictee(self):
        with tempfile.TemporaryDirectory() as donnees:
            sans = serveur.servir(donnees, "127.0.0.1", 0, faux_tuteur)
            app = sans.RequestHandlerClass.application
            self.assertIsNone(app.transcrire)
            threading.Thread(target=sans.serve_forever, daemon=True).start()
            base = f"http://127.0.0.1:{sans.server_address[1]}"
            try:
                with urllib.request.urlopen(base + "/api/moi", timeout=10) as r:
                    self.assertEqual(json.load(r), {"email": "local", "proprietaire": True, "bloquee": False,
                                                    "message": None, "deconnexion": None, "dictee": False,
                                                    "message_dictee": None})
                identifiant = app.depot.creer("x", "x", "x", app.personnes.venir("local", True)["id"])
                envoi = urllib.request.Request(f"{base}/api/parcours/{identifiant}/transcription", data=b"son", headers={"Content-Type": "audio/webm"})
                with self.assertRaises(urllib.error.HTTPError) as refus:
                    urllib.request.urlopen(envoi, timeout=10)
                self.assertEqual(refus.exception.code, 503)
            finally:
                sans.shutdown()
                sans.server_close()


class RepriseTest(unittest.TestCase):
    """Une liaison perdue pendant une réponse : la page reprend le fil là où il s'est arrêté."""

    def test_reprendre_le_fil_d_une_reponse(self):
        suite = threading.Event()

        def tuteur_lent(dossier, meta, texte):
            yield {"type": "texte", "texte": "Un"}
            yield {"type": "texte", "texte": " deux"}
            suite.wait(5)  # la liaison se perd ici, pendant que le tuteur continue
            yield {"type": "texte", "texte": " trois"}
            yield {"type": "message", "texte": "Un deux trois"}
            yield {"type": "fin"}

        donnees = tempfile.TemporaryDirectory()
        self.addCleanup(donnees.cleanup)
        s = serveur.servir(donnees.name, "127.0.0.1", 0, tuteur_lent)
        self.addCleanup(s.server_close)
        self.addCleanup(s.shutdown)
        threading.Thread(target=s.serve_forever, daemon=True).start()
        app = s.RequestHandlerClass.application
        base = f"http://127.0.0.1:{s.server_address[1]}/api/parcours/"
        identifiant = app.depot.creer("Essai", "x", "y", app.personnes.venir("local", True)["id"])

        def lire(adresse, corps=None, entetes={"X-Flux": "numerote"}):
            requete = urllib.request.Request(base + adresse, data=corps, headers={"Content-Type": "application/json", **entetes})
            try:
                with urllib.request.urlopen(requete, timeout=10) as r:
                    return r.status, ServeurTest.evenements(r.read().decode())
            except urllib.error.HTTPError as e:
                return e.code, []

        # Pas de réponse en cours : rien à reprendre, la page relira le parcours.
        self.assertEqual(lire(f"{identifiant}/flux?depuis=0"), (204, []))
        recus = {}
        envoi = threading.Thread(target=lambda: recus.update(envoi=lire(f"{identifiant}/messages", b'{"texte": "x"}')))
        envoi.start()
        fin = time.time() + 5
        while (app.tour(identifiant) is None or len(app.tour(identifiant).evenements) < 2) and time.time() < fin:
            time.sleep(0.01)
        self.assertEqual(lire(f"{identifiant}/flux?depuis=abc")[0], 400)
        self.assertEqual(lire("inconnu/flux?depuis=0")[0], 404)
        # La page avait reçu l'événement 0 : elle reprend au 1, pendant que le tuteur répond encore.
        reprise = threading.Thread(target=lambda: recus.update(reprise=lire(f"{identifiant}/flux?depuis=1")))
        reprise.start()
        time.sleep(0.1)
        suite.set()
        envoi.join(5)
        reprise.join(5)
        entier = [(0, {"type": "texte", "texte": "Un"}), (1, {"type": "texte", "texte": " deux"}),
                  (2, {"type": "texte", "texte": " trois"}), (3, {"type": "message", "texte": "Un deux trois"}),
                  (4, {"type": "fin"}), (5, {"type": "termine"})]
        self.assertEqual(recus["envoi"], (200, entier))
        self.assertEqual(recus["reprise"], (200, entier[1:]))
        self.assertEqual(lire(f"{identifiant}/flux?depuis=3"), (204, []))
        # Une page ouverte avant cette version ne demande pas de numéros : elle n'en reçoit pas, et marche comme avant.
        suite.set()
        requete = urllib.request.Request(base + f"{identifiant}/messages", data=b'{"texte": "y"}', headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(requete, timeout=10) as r:
            corps = r.read().decode()
        self.assertNotIn("id: ", corps)
        self.assertEqual(len([b for b in corps.split("\n\n") if b.startswith("data: ")]), 6)


class PortierTest(unittest.TestCase):
    """Le back demande à portier, par son socket, à qui appartient le cookie d'une requête."""

    def setUp(self):
        dossier = tempfile.TemporaryDirectory()
        self.addCleanup(dossier.cleanup)
        self.chemin = os.path.join(dossier.name, "portier.sock")
        self.demandes = demandes = []

        class Faux(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def repondre(self, code, corps):
                corps = json.dumps(corps).encode()
                self.send_response(code)
                self.send_header("Content-Length", str(len(corps)))
                self.end_headers()
                self.wfile.write(corps)

            def do_GET(self):
                self.repondre(200, {"front": "https://auth.exemple.com", "adresse": "https://auth-pc.exemple.com"})

            def do_POST(self):
                demande = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                demandes.append((self.path, demande))
                if demande["cookie"] == "portier_app=bon":
                    return self.repondre(200, {"email": "Alice@Exemple.com", "proprietaire": False})
                if demande["cookie"] == "portier_app=bizarre":
                    return self.repondre(500, {"error": "boum"})
                self.repondre(401, {"error": "pas de session valable pour cet hôte"})

        class Serveur(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
            daemon_threads = True

            def get_request(self):  # BaseHTTPRequestHandler attend une adresse (hôte, port)
                return super().get_request()[0], ("portier", 0)

        self.faux = Serveur(self.chemin, Faux)
        threading.Thread(target=self.faux.serve_forever, daemon=True).start()
        self.addCleanup(self.faux.server_close)
        self.addCleanup(self.faux.shutdown)

    def test_qui(self):
        portier = identite.Portier(self.chemin, "learn.exemple.com")
        self.assertEqual(portier.qui("portier_app=bon"), {"email": "alice@exemple.com", "proprietaire": False})
        # L'hôte vient des réglages, le cookie est transmis tel quel.
        self.assertEqual(self.demandes, [("/session", {"hote": "learn.exemple.com", "cookie": "portier_app=bon"})])
        # Une réponse est gardée une minute : portier n'est pas rappelé à chaque requête.
        portier.qui("portier_app=bon")
        self.assertEqual(len(self.demandes), 1)
        # Pas de session : personne. Sans cookie, inutile de demander.
        self.assertIsNone(portier.qui("portier_app=faux"))
        self.assertIsNone(portier.qui(""))
        self.assertEqual(len(self.demandes), 2)
        self.assertEqual(portier.portail(), "https://auth.exemple.com")

    def test_portier_ne_repond_pas(self):
        with self.assertRaises(identite.Injoignable):
            identite.Portier(self.chemin, "learn.exemple.com").qui("portier_app=bizarre")
        with self.assertRaises(identite.Injoignable):
            identite.Portier(self.chemin + ".absent", "learn.exemple.com").qui("portier_app=bon")
        self.assertIsNone(identite.Portier(self.chemin + ".absent", "learn.exemple.com").portail())


if __name__ == "__main__":
    unittest.main()
