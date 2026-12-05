"""Tests du back, avec un faux tuteur à la place de Claude."""

import json
import os
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "back"))
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "tuteur"))
import noeuds  # noqa: E402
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
    yield {"type": "fin"}


class ServeurTest(unittest.TestCase):
    def fausse_dictee(self, audio, genre, vocabulaire):
        """À la place de Gemini : note ce qu'elle reçoit et rend un texte."""
        self.dictees.append((audio, genre, list(vocabulaire)))
        if audio == b"panne":
            raise transcription.Echec("Gemini ne répond pas.")
        return "Bonjour le tuteur."

    def setUp(self):
        self.donnees = tempfile.TemporaryDirectory()
        self.dictees = []
        self.serveur = serveur.servir(self.donnees.name, "127.0.0.1", 0, faux_tuteur, self.fausse_dictee)
        self.base = f"http://127.0.0.1:{self.serveur.server_address[1]}"
        threading.Thread(target=self.serveur.serve_forever, daemon=True).start()

    def tearDown(self):
        self.serveur.shutdown()
        self.serveur.server_close()
        self.donnees.cleanup()

    def appel(self, chemin, corps=None, genre="application/json"):
        requete = urllib.request.Request(self.base + chemin)
        if corps is not None:
            requete.data = corps if isinstance(corps, bytes) else json.dumps(corps).encode()
            requete.add_header("Content-Type", genre)
        try:
            with urllib.request.urlopen(requete, timeout=10) as r:
                return r.status, r.headers.get_content_type(), r.read().decode(errors="replace")
        except urllib.error.HTTPError as e:
            return e.code, e.headers.get_content_type(), e.read().decode()

    def creer(self):
        code, _, corps = self.appel("/api/parcours", {"nom": "Stage ML", "objectif": "Décrocher le stage.", "depart": "Les additions."})
        self.assertEqual(code, 201)
        return json.loads(corps)["id"]

    def parler(self, identifiant, texte):
        code, genre, corps = self.appel(f"/api/parcours/{identifiant}/messages", {"texte": texte})
        self.assertEqual((code, genre), (200, "text/event-stream"))
        return [json.loads(bloc[6:]) for bloc in corps.split("\n\n") if bloc.startswith("data: ")]

    def test_front(self):
        for chemin, genre in (("/", "text/html"), ("/app.js", "text/javascript"), ("/style.css", "text/css"),
                              ("/vendor/katex/katex.min.js", "text/javascript"),
                              ("/vendor/katex/fonts/KaTeX_Main-Regular.woff2", "font/woff2")):
            code, recu, _ = self.appel(chemin)
            self.assertEqual((code, recu), (200, genre), chemin)
        for chemin in ("/../back/serveur.py", "/vendor/katex/fonts/../../../app.js", "/vendor/katex/fonts/absent.woff2", "/api/parcours/../x"):
            self.assertEqual(self.appel(chemin)[0], 404, chemin)

    def test_parcours_et_conversation(self):
        self.assertEqual(json.loads(self.appel("/api/parcours")[2]), {"parcours": [], "dictee": True})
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


    def test_dictee(self):
        identifiant = self.creer()
        self.parler(identifiant, "gradient")
        chemin = f"/api/parcours/{identifiant}/transcription"
        code, _, corps = self.appel(chemin, b"\x1aE\xdf\xa3du son", "audio/webm;codecs=opus")
        self.assertEqual((code, json.loads(corps)), (200, {"texte": "Bonjour le tuteur."}))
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
        self.assertEqual(next(suite), {"type": "texte"})
        tour.ajouter({"type": "termine"}, fini=True)
        self.assertEqual(list(suite), [{"type": "termine"}])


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
        # La clé de Gemini reste au back : le tuteur ne la reçoit pas.
        self.assertNotIn("APPRENDRE_GEMINI_CLE", tuteur.environnement())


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
        return 2_000

    def application(self, **reglages):
        return serveur.Application(self.donnees.name, self.tuteur, compacter=self.compacter, seuil=100_000, **reglages)

    def parler(self, app, identifiant, texte):
        return [e["type"] for e in app.envoyer(identifiant, texte).suivre()]

    def attendre(self, condition):
        fin = time.time() + 5
        while not condition() and time.time() < fin:
            time.sleep(0.01)
        self.assertTrue(condition())

    def test_compactage_au_repos(self):
        app = self.application(repos=0.05)
        identifiant = app.depot.creer("Stage ML", "Décrocher le stage.", "Les additions.")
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

    def test_pas_de_compactage_tant_qu_on_travaille(self):
        app = self.application(repos=0.3)
        identifiant = app.depot.creer("Stage ML", "Décrocher le stage.", "Les additions.")
        self.parler(app, identifiant, "long")
        time.sleep(0.15)
        self.parler(app, identifiant, "long")  # le repos repart de zéro
        time.sleep(0.2)
        self.assertEqual(self.journal, ["tour long", "tour long"])
        self.attendre(lambda: "compactage fini" in self.journal)
        self.attendre(lambda: app.depot.meta(identifiant)["contexte"] == 2_000)

    def test_au_demarrage_un_parcours_quitte_depuis_peu_retrouve_son_minuteur(self):
        depot = serveur.Depot(self.donnees.name)
        recent, ancien = depot.creer("Récent", "x", "y"), depot.creer("Ancien", "x", "y")
        depot.noter(recent, session="s", contexte=120_000, dernier_tour=time.time() - 10)
        depot.noter(ancien, session="s", contexte=120_000, dernier_tour=time.time() - 2 * 3600)
        self.application(repos=10.05)
        self.attendre(lambda: "compactage fini" in self.journal)
        time.sleep(0.1)
        self.assertEqual(self.journal, ["compactage à 120000", "compactage fini"])


class SansDicteeTest(unittest.TestCase):
    """Sans clé Gemini, le front n'affiche pas de micro et le back refuse les enregistrements."""

    def test_sans_dictee(self):
        with tempfile.TemporaryDirectory() as donnees:
            app = serveur.Application(donnees, faux_tuteur)
            self.assertIsNone(app.transcrire)
            sans = serveur.servir(donnees, "127.0.0.1", 0, faux_tuteur)
            threading.Thread(target=sans.serve_forever, daemon=True).start()
            base = f"http://127.0.0.1:{sans.server_address[1]}"
            try:
                with urllib.request.urlopen(base + "/api/parcours", timeout=10) as r:
                    self.assertEqual(json.load(r), {"parcours": [], "dictee": False})
                envoi = urllib.request.Request(base + "/api/parcours/x/transcription", data=b"son", headers={"Content-Type": "audio/webm"})
                with self.assertRaises(urllib.error.HTTPError) as refus:
                    urllib.request.urlopen(envoi, timeout=10)
                self.assertEqual(refus.exception.code, 503)
            finally:
                sans.shutdown()
                sans.server_close()



if __name__ == "__main__":
    unittest.main()
