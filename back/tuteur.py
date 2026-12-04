"""Le tuteur : un Claude isolé, lancé pour chaque message de l'élève.

C'est Claude Code sans écran (`claude -p`). On ne lui injecte que deux choses :
les consignes du tuteur (les règles, l'objectif et le point de départ du
parcours), qui remplacent son prompt système, et le serveur MCP `noeuds`,
branché sur les nœuds du parcours. Il n'hérite de rien d'autre de la machine où
il tourne : ni réglages, ni CLAUDE.md, ni compétences, ni serveurs MCP, ni
outils intégrés (fichiers, commandes, web), ni variables d'environnement.

La conversation d'un parcours tient dans une seule session, reprise à chaque
message (`--resume`) ; Claude Code la compacte de lui-même quand elle devient
trop longue. Les nœuds, eux, ne s'oublient pas.

Pour brancher un autre modèle (Gemini…), il suffit d'écrire une autre fonction
`repondre` qui rend les mêmes événements : les règles et le serveur MCP ne
dépendent pas de Claude.
"""

import json
import os
import subprocess
import sys
import threading

ICI = os.path.dirname(os.path.abspath(__file__))
INJECTE = os.path.join(os.path.dirname(ICI), "tuteur")
REGLES = os.path.join(INJECTE, "REGLES.md")
SERVEUR_NOEUDS = os.path.join(INJECTE, "noeuds.py")
PREFIXE_OUTILS = "mcp__noeuds__"


def consignes(meta):
    """Le prompt système du tuteur pour un parcours : les règles, puis l'objectif et le point de départ."""
    with open(REGLES, encoding="utf-8") as f:
        regles = f.read().rstrip()
    return (
        f"{regles}\n\n## L'objectif de la personne\n\n{meta.get('objectif', '').strip()}\n\n"
        f"## Son point de départ\n\n{meta.get('depart', '').strip()}\n"
    )


def commande(dossier, session):
    """La ligne de commande qui lance le tuteur pour un tour de conversation."""
    mcp = {
        "mcpServers": {
            "noeuds": {
                "command": sys.executable,
                "args": [SERVEUR_NOEUDS, os.path.join(dossier, "noeuds.json")],
            }
        }
    }
    cmd = [
        os.environ.get("APPRENDRE_CLAUDE", "claude"),
        "--print",
        "--output-format", "stream-json",
        "--verbose",
        "--include-partial-messages",
        # Les consignes du tuteur remplacent le prompt système de Claude Code.
        "--system-prompt-file", os.path.join(dossier, "consignes.md"),
        # Rien de la machine : aucun réglage ni CLAUDE.md, aucune compétence, pas de navigateur.
        "--setting-sources", "",
        "--disable-slash-commands",
        "--no-chrome",
        # Aucun outil intégré, et aucun serveur MCP autre que les nœuds du parcours.
        "--tools", "",
        "--strict-mcp-config",
        "--mcp-config", json.dumps(mcp),
        "--allowedTools", "mcp__noeuds",
        "--model", os.environ.get("APPRENDRE_MODELE", "opus"),
    ]
    if os.environ.get("APPRENDRE_EFFORT"):
        cmd += ["--effort", os.environ["APPRENDRE_EFFORT"]]
    if session:
        cmd += ["--resume", session]
    return cmd


def environnement():
    """L'environnement du tuteur : le strict nécessaire, pour qu'aucun réglage du back ne passe par là."""
    return {k: os.environ[k] for k in ("HOME", "PATH", "LANG", "USER", "LOGNAME") if k in os.environ}


def repondre(dossier, meta, texte):
    """Envoie le message de l'élève au tuteur et rend ce qui se passe, au fil de l'eau.

    `meta` est le contenu de parcours.json (objectif, depart, session).
    Événements rendus (des dictionnaires) :
      {"type": "session", "session": id}      la session à reprendre au prochain message
      {"type": "texte", "texte": "…"}         un morceau de la réponse en cours d'écriture
      {"type": "message", "texte": "…"}       un message du tuteur, complet
      {"type": "outil", "outil": nom, "entree": {…}}   un outil des nœuds a réussi
      {"type": "fin"}                         le tour est fini
      {"type": "erreur", "message": "…"}      le tour a échoué
    """
    # Réécrites à chaque tour : un parcours suit ainsi l'évolution des règles.
    with open(os.path.join(dossier, "consignes.md"), "w", encoding="utf-8") as f:
        f.write(consignes(meta))
    recu_quelque_chose = False
    for evenement in _un_essai(dossier, meta.get("session"), texte):
        if evenement["type"] == "session_perdue":
            break
        recu_quelque_chose = True
        yield evenement
    else:
        return
    if recu_quelque_chose:
        yield {"type": "erreur", "message": "La session du tuteur s'est interrompue."}
        return
    # La session n'existe plus (historique de Claude effacé, par exemple) : on en
    # ouvre une neuve. Le tuteur retrouve ce qui a été appris dans les nœuds.
    for evenement in _un_essai(dossier, None, texte):
        if evenement["type"] == "session_perdue":
            yield {"type": "erreur", "message": "Le tuteur n'a pas pu démarrer."}
            return
        yield evenement


def _un_essai(dossier, session, texte):
    try:
        processus = subprocess.Popen(
            commande(dossier, session),
            cwd=dossier,
            env=environnement(),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
        )
    except OSError as e:
        yield {"type": "erreur", "message": f"Impossible de lancer Claude : {e}"}
        return
    # La sortie d'erreur est lue à part, pour qu'elle ne bloque jamais le processus.
    erreurs = []
    lecteur = threading.Thread(target=lambda: erreurs.extend(processus.stderr), daemon=True)
    lecteur.start()
    processus.stdin.write(texte)
    processus.stdin.close()

    appels = {}  # outils demandés, en attente de leur résultat
    fini = False
    for ligne in processus.stdout:
        try:
            e = json.loads(ligne)
        except ValueError:
            continue
        genre = e.get("type")
        if genre == "system" and e.get("subtype") == "init":
            yield {"type": "session", "session": e.get("session_id")}
        elif genre == "stream_event":
            delta = (e.get("event") or {}).get("delta") or {}
            if delta.get("type") == "text_delta" and delta.get("text"):
                yield {"type": "texte", "texte": delta["text"]}
        elif genre == "assistant":
            blocs = (e.get("message") or {}).get("content") or []
            ecrit = "".join(b.get("text", "") for b in blocs if b.get("type") == "text").strip()
            if ecrit:
                yield {"type": "message", "texte": ecrit}
            for b in blocs:
                if b.get("type") == "tool_use":
                    appels[b.get("id")] = b
        elif genre == "user":
            blocs = (e.get("message") or {}).get("content")
            for b in blocs if isinstance(blocs, list) else []:
                appel = appels.pop(b.get("tool_use_id"), None) if b.get("type") == "tool_result" else None
                if appel and not b.get("is_error") and appel.get("name", "").startswith(PREFIXE_OUTILS):
                    yield {
                        "type": "outil",
                        "outil": appel["name"][len(PREFIXE_OUTILS):],
                        "entree": appel.get("input") or {},
                    }
        elif genre == "result":
            fini = True
            if e.get("is_error"):
                yield {"type": "erreur", "message": str(e.get("result") or e.get("subtype") or "erreur inconnue")}
            else:
                yield {"type": "fin"}
    code = processus.wait()
    lecteur.join(timeout=2)
    if fini:
        return
    sortie = "".join(erreurs).strip()
    if session and "No conversation found" in sortie:
        yield {"type": "session_perdue"}
    else:
        yield {"type": "erreur", "message": sortie[-600:] or f"Claude s'est arrêté (code {code})."}
