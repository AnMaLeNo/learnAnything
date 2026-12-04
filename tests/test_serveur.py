"""Tests du back, avec un faux tuteur à la place de Claude."""

import json
import os
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "back"))
sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "tuteur"))
import noeuds  # noqa: E402
import serveur  # noqa: E402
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
    yield {"type": "fin"}


class ServeurTest(unittest.TestCase):
    def setUp(self):
        self.donnees = tempfile.TemporaryDirectory()
        self.serveur = serveur.servir(self.donnees.name, "127.0.0.1", 0, faux_tuteur)
        self.base = f"http://127.0.0.1:{self.serveur.server_address[1]}"
        threading.Thread(target=self.serveur.serve_forever, daemon=True).start()

    def tearDown(self):
        self.serveur.shutdown()
        self.serveur.server_close()
        self.donnees.cleanup()

    def appel(self, chemin, corps=None, genre="application/json"):
        requete = urllib.request.Request(self.base + chemin)
        if corps is not None:
            requete.data = json.dumps(corps).encode()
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


if __name__ == "__main__":
    unittest.main()
