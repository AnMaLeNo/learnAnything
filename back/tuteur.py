"""Le tuteur : un Claude isolé, lancé pour chaque message de l'élève.

C'est Claude Code sans écran (`claude -p`). On ne lui injecte que deux choses :
les consignes du tuteur (les règles, l'objectif et le point de départ du
parcours), qui remplacent son prompt système, et le serveur MCP `noeuds`,
branché sur les nœuds du parcours. Il n'hérite de rien d'autre de la machine où
il tourne : ni réglages, ni CLAUDE.md, ni compétences, ni serveurs MCP, ni
outils intégrés (fichiers, commandes, web), ni variables d'environnement.

La conversation d'un parcours tient dans une seule session, reprise à chaque
message (`--resume`). Tant qu'on y revient dans l'heure, Claude la relit depuis
son cache, presque pour rien ; passé une heure, tout est réécrit au prix fort.
Pour qu'elle ne grossisse pas sans fin, elle est compactée (résumée, les
derniers messages gardés tels quels) de deux façons :

  - par Claude Code lui-même, quand elle atteint COMPACTAGE jetons ;
  - par le back (`compacter`), quand la personne s'est arrêtée et que la session
    dépasse COMPACTAGE_AU_REPOS jetons : voir serveur.py.

Les consignes ne sont jamais résumées (c'est le prompt système, renvoyé entier),
et le résumé suit `tuteur/RESUME.md`. Les nœuds, eux, ne s'oublient pas.

Pour brancher un autre modèle (Gemini…), il suffit d'écrire une autre fonction
`repondre` qui rend les mêmes événements : les règles et le serveur MCP ne
dépendent pas de Claude.
"""

import json
import os
import shlex
import subprocess
import sys
import threading

ICI = os.path.dirname(os.path.abspath(__file__))
INJECTE = os.path.join(os.path.dirname(ICI), "tuteur")
REGLES = os.path.join(INJECTE, "REGLES.md")
SERVEUR_NOEUDS = os.path.join(INJECTE, "noeuds.py")
RESUME = os.path.join(INJECTE, "RESUME.md")
PREFIXE_OUTILS = "mcp__noeuds__"

# Taille de la session (en jetons) à laquelle Claude Code la compacte de lui-même.
COMPACTAGE = 150_000
# Claude Code se règle par une « fenêtre », et compacte 33 000 jetons avant qu'elle soit pleine
# (mesuré : entre 65 000 et 77 000 pour une fenêtre de 100 000 ; sa documentation dit 367 000 pour 400 000).
MARGE_DE_CLAUDE = 33_000
# Taille au-delà de laquelle le back compacte une session laissée au repos.
COMPACTAGE_AU_REPOS = 100_000
DELAI_COMPACTAGE = 600  # secondes laissées à un compactage demandé par le back


def consignes(meta):
    """Le prompt système du tuteur pour un parcours : les règles, puis l'objectif et le point de départ."""
    with open(REGLES, encoding="utf-8") as f:
        regles = f.read().rstrip()
    return (
        f"{regles}\n\n## L'objectif de la personne\n\n{meta.get('objectif', '').strip()}\n\n"
        f"## Son point de départ\n\n{meta.get('depart', '').strip()}\n"
    )


def _ecrire_consignes(dossier, meta):
    with open(os.path.join(dossier, "consignes.md"), "w", encoding="utf-8") as f:
        f.write(consignes(meta))


def commande(dossier, session, compacter=False):
    """La ligne de commande qui lance le tuteur pour un tour de conversation.

    `compacter` : pour lui envoyer `/compact`, que Claude Code refuse quand ses commandes sont coupées.
    """
    mcp = {
        "mcpServers": {
            "noeuds": {
                "command": sys.executable,
                "args": [SERVEUR_NOEUDS, os.path.join(dossier, "noeuds.json")],
            }
        }
    }
    # La consigne de résumé, donnée à chaque compactage (le sien comme le nôtre) par un crochet.
    reglages = {"hooks": {"PreCompact": [{"hooks": [{"type": "command", "command": f"cat {shlex.quote(RESUME)}"}]}]}}
    cmd = [
        os.environ.get("APPRENDRE_CLAUDE", "claude"),
        "--print",
        "--output-format", "stream-json",
        "--verbose",
        "--include-partial-messages",
        # Les consignes du tuteur remplacent le prompt système de Claude Code.
        "--system-prompt-file", os.path.join(dossier, "consignes.md"),
        # Sans cette option, Claude Code garde les consignes du premier message d'une session
        # jusqu'à son prochain compactage : un parcours commencé ne suivrait pas les règles.
        "--system-prompt-snapshot", "off",
        # Rien de la machine : aucun réglage ni CLAUDE.md, aucune compétence, pas de navigateur.
        "--setting-sources", "",
        "--settings", json.dumps(reglages),
        "--autocompact", str(COMPACTAGE + MARGE_DE_CLAUDE),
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
    if not compacter:
        cmd.append("--disable-slash-commands")
    if session:
        cmd += ["--resume", session]
    return cmd


# Ce que le tuteur reçoit de l'environnement du back : de quoi tourner, et ce qui règle Claude Code
# lui-même (son jeton de connexion, le dossier où il garde ses sessions, pas de mise à jour de lui-même).
ENVIRONNEMENT = ("HOME", "PATH", "LANG", "USER", "LOGNAME",
                 "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CONFIG_DIR", "DISABLE_AUTOUPDATER")


def environnement():
    """L'environnement du tuteur : le strict nécessaire, pour qu'aucun autre réglage du back ne passe par là."""
    return {k: os.environ[k] for k in ENVIRONNEMENT if k in os.environ}


def repondre(dossier, meta, texte):
    """Envoie le message de l'élève au tuteur et rend ce qui se passe, au fil de l'eau.

    `meta` est le contenu de parcours.json (objectif, depart, session).
    Événements rendus (des dictionnaires) :
      {"type": "session", "session": id}      la session à reprendre au prochain message
      {"type": "texte", "texte": "…"}         un morceau de la réponse en cours d'écriture
      {"type": "message", "texte": "…"}       un message du tuteur, complet
      {"type": "outil", "outil": nom, "entree": {…}}   un outil des nœuds a réussi
      {"type": "contexte", "jetons": n}       la taille de la session après ce tour
      {"type": "cout", "dollars": x}          ce que ce tour a coûté, au prix de l'API, d'après Claude Code
      {"type": "fin"}                         le tour est fini
      {"type": "erreur", "message": "…"}      le tour a échoué
    """
    # Réécrites à chaque tour : un parcours suit ainsi l'évolution des règles.
    _ecrire_consignes(dossier, meta)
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


def _lu(usage):
    """Les jetons lus par une requête : ce qui vient du cache, ce qui y entre et le reste."""
    usage = usage or {}
    return sum(usage.get(k) or 0 for k in ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"))


def _cout(dossier, resultat, reprise):
    """Ce qu'un lancement de Claude Code a coûté, en dollars, au prix de l'API, d'après son événement final.

    Claude Code y donne le coût de toute la session depuis son premier message (`total_cost_usd`), pas
    celui du lancement : on retient donc, dans `cout.json`, le total déjà vu pour cette session, et on
    rend la différence. Une session neuve repart de zéro. Une session reprise (`reprise`) dont on n'a
    encore rien retenu a un passé qu'on ne connaît pas : ce lancement-là n'est pas compté, pour ne pas
    faire payer d'un coup tout ce qui s'est dit avant.
    """
    total = resultat.get("total_cost_usd")
    if isinstance(total, bool) or not isinstance(total, (int, float)) or total <= 0:
        return 0.0
    session = resultat.get("session_id")
    chemin = os.path.join(dossier, "cout.json")
    try:
        with open(chemin, encoding="utf-8") as f:
            vu = json.load(f)
    except (OSError, ValueError):
        vu = {}
    connue = vu.get("session") == session
    deja = vu.get("dollars", 0.0) if connue else 0.0
    with open(chemin, "w", encoding="utf-8") as f:
        json.dump({"session": session, "dollars": total}, f)
    if reprise and not connue:
        return 0.0
    # Un total plus petit que le précédent : Claude Code a recompté à partir de zéro, tout est à compter.
    return total - deja if total >= deja else float(total)


def compacter(dossier, meta):
    """Fait résumer la session d'un parcours par Claude Code (`/compact`).

    Rend la taille de la session après coup, en jetons (None si rien n'a été compacté),
    et ce que le résumé a coûté, en dollars.
    """
    if not meta.get("session"):
        return None, 0.0
    _ecrire_consignes(dossier, meta)
    try:
        sortie = subprocess.run(
            commande(dossier, meta["session"], compacter=True),
            cwd=dossier,
            env=environnement(),
            input="/compact",
            capture_output=True,
            text=True,
            encoding="utf-8",
            timeout=DELAI_COMPACTAGE,
        ).stdout
    except (OSError, subprocess.TimeoutExpired):
        return None, 0.0
    jetons, dollars = None, 0.0
    for ligne in sortie.splitlines():
        try:
            e = json.loads(ligne)
        except ValueError:
            continue
        if e.get("type") == "system" and e.get("subtype") == "compact_boundary":
            jetons = (e.get("compact_metadata") or {}).get("post_tokens") or 0
        elif e.get("type") == "result":
            dollars = _cout(dossier, e, reprise=True)
    return jetons, dollars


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
    contexte = 0  # ce que Claude a lu à sa dernière requête : la taille de la session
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
            contexte = _lu((e.get("message") or {}).get("usage")) or contexte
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
            if contexte:
                yield {"type": "contexte", "jetons": contexte}
            dollars = _cout(dossier, e, reprise=bool(session))
            if dollars:
                yield {"type": "cout", "dollars": dollars}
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
