"""Tests du serveur MCP « noeuds »."""

import json
import os
import subprocess
import sys
import tempfile
import unittest

SERVEUR = os.path.join(os.path.dirname(__file__), "..", "tuteur", "noeuds.py")
sys.path.insert(0, os.path.dirname(SERVEUR))
import noeuds  # noqa: E402


class NoeudsTest(unittest.TestCase):
    def setUp(self):
        self.dossier = tempfile.TemporaryDirectory()
        self.chemin = os.path.join(self.dossier.name, "sous", "noeuds.json")

    def tearDown(self):
        self.dossier.cleanup()

    def test_creer_puis_lister(self):
        self.assertIn("Aucun nœud", noeuds.lister_noeuds(self.chemin))
        noeuds.creer_noeud(self.chemin, "Addition", "Ajouter deux nombres : $2 + 3 = 5$.")
        noeuds.creer_noeud(self.chemin, " Multiplication ", "Additionner plusieurs fois le même nombre.")
        self.assertEqual([n["titre"] for n in noeuds.lire(self.chemin)], ["Addition", "Multiplication"])
        liste = noeuds.lister_noeuds(self.chemin)
        self.assertIn("1. Addition", liste)
        self.assertIn("2. Multiplication", liste)
        self.assertNotIn("Ajouter deux nombres", liste)
        self.assertIn("Ajouter deux nombres", noeuds.lister_noeuds(self.chemin, avec_explications=True))

    def test_refus(self):
        noeuds.creer_noeud(self.chemin, "Dérivée", "…")
        for titre, explication in (("  derivee ", "…"), ("", "…"), ("Vecteur", "  ")):
            with self.assertRaises(noeuds.Refus):
                noeuds.creer_noeud(self.chemin, titre, explication)
        self.assertEqual(len(noeuds.lire(self.chemin)), 1)


class ProtocoleTest(unittest.TestCase):
    """Le serveur lancé comme le lance un client MCP : une ligne JSON par message."""

    def dialogue(self, chemin, messages):
        entree = "".join(json.dumps(m) + "\n" for m in messages)
        sortie = subprocess.run(
            [sys.executable, SERVEUR, chemin], input=entree, capture_output=True, text=True, timeout=10
        )
        self.assertEqual(sortie.stderr, "")
        return [json.loads(ligne) for ligne in sortie.stdout.splitlines()]

    def test_session(self):
        def appel(i, nom, **arguments):
            return {"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": {"name": nom, "arguments": arguments}}

        with tempfile.TemporaryDirectory() as dossier:
            reponses = self.dialogue(
                os.path.join(dossier, "noeuds.json"),
                [
                    {"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}}},
                    {"jsonrpc": "2.0", "method": "notifications/initialized"},
                    {"jsonrpc": "2.0", "id": 1, "method": "tools/list"},
                    appel(2, "lister_noeuds"),
                    appel(3, "creer_noeud", titre="Addition", explication="Ajouter."),
                    appel(4, "creer_noeud", titre="addition", explication="Encore."),
                    appel(5, "lister_noeuds"),
                    {"jsonrpc": "2.0", "id": 6, "method": "inconnue"},
                ],
            )
        self.assertEqual([r["id"] for r in reponses], [0, 1, 2, 3, 4, 5, 6])
        self.assertEqual(reponses[0]["result"]["protocolVersion"], "2025-06-18")
        self.assertEqual([o["name"] for o in reponses[1]["result"]["tools"]], ["lister_noeuds", "creer_noeud"])
        self.assertIn("Aucun nœud", reponses[2]["result"]["content"][0]["text"])
        self.assertFalse(reponses[3]["result"]["isError"])
        self.assertTrue(reponses[4]["result"]["isError"])
        self.assertIn("1. Addition", reponses[5]["result"]["content"][0]["text"])
        self.assertEqual(reponses[6]["error"]["code"], -32601)

    def test_fichier_abime(self):
        with tempfile.TemporaryDirectory() as dossier:
            chemin = os.path.join(dossier, "noeuds.json")
            with open(chemin, "w") as f:
                f.write("{pas du json")
            (reponse,) = self.dialogue(
                chemin, [{"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "lister_noeuds"}}]
            )
            self.assertTrue(reponse["result"]["isError"])


if __name__ == "__main__":
    unittest.main()
