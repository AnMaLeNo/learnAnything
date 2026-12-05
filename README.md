# learnAnything

Apprendre n'importe quoi en partant de presque zéro.

Quand on peine à apprendre quelque chose, c'est presque toujours qu'une explication s'appuie sur une notion qu'on ne connaît pas. On peut combler chaque lacune quand elle se présente, mais chaque lacune en ouvre d'autres et on ne sait jamais jusqu'où descendre. learnAnything fait l'inverse : on part d'un point de départ très bas et on monte, **une notion à la fois, chacune expliquée uniquement avec les notions déjà apprises**, jusqu'à l'objectif.

## Comment ça marche

On crée un **parcours** : un objectif (une offre de stage entière, par exemple) et un point de départ (« les additions et les multiplications »). Un tuteur choisit alors la prochaine notion, l'explique, pose une petite question, et quand elle est comprise l'enregistre comme un **nœud** : un titre et l'explication donnée. Les nœuds se relisent d'un clic, depuis leur liste ou depuis leur nom dans la discussion.

```
front/            la page : discussion, nœuds, formulaire d'un nouveau parcours, micro
back/
  serveur.py      le serveur HTTP : sert le front, tient les parcours, diffuse les réponses
  parcours.py     les parcours sur le disque
  tuteur.py       lance le tuteur pour chaque message
  transcription.py   la dictée : fait transcrire un enregistrement par Gemini
tuteur/           ce qu'on injecte au tuteur, et rien d'autre
  REGLES.md       ses consignes
  RESUME.md       la consigne suivie quand sa session est résumée
  noeuds.py       son seul outil : un serveur MCP (lister_noeuds, creer_noeud)
```

Le tuteur est un Claude Code sans écran (`claude -p`), lancé par le back à chaque message et qui reprend la session du parcours (`--resume`). Il est isolé de la machine où il tourne : son prompt système est remplacé par `REGLES.md` suivi de l'objectif et du point de départ, il n'a aucun outil intégré (ni fichiers, ni commandes, ni web), aucun réglage ni `CLAUDE.md`, aucune compétence, et un seul serveur MCP, `noeuds.py`, branché sur les nœuds du parcours. Seule sa connexion au compte Claude vient de la machine.

### Ce que coûte la session

Toute la conversation d'un parcours tient dans une session, relue à chaque message. Tant qu'on y revient dans l'heure, Claude la relit depuis son cache, presque pour rien ; après une heure, elle est réécrite en entier, au prix fort. Pour qu'elle ne grossisse pas sans fin, elle est compactée : Claude Code la remplace par un résumé, en gardant les derniers messages tels quels.

- À 150 000 jetons, Claude Code la compacte de lui-même, au début d'une réponse (`COMPACTAGE` dans `back/tuteur.py`).
- Quand un parcours reste 45 minutes sans message et que sa session dépasse 100 000 jetons, le back la fait compacter pendant qu'elle est encore en cache (`REPOS` dans `back/serveur.py`, `COMPACTAGE_AU_REPOS` dans `back/tuteur.py`). Un message envoyé pendant ce résumé passe juste après.

Les règles, l'objectif et le point de départ ne sont jamais résumés : c'est le prompt système, renvoyé entier à chaque message. Le résumé suit `tuteur/RESUME.md`. La discussion affichée et les nœuds sont tenus par le back : un compactage n'y touche pas. La taille de la session se lit dans `parcours.json` (`contexte`).

Rien à installer : le back n'emploie que la bibliothèque standard de Python (3.10 ou plus), le front est du JavaScript sans outil de build. Il faut Claude Code, connecté.

### La dictée

Pour parler au lieu de taper : le bouton micro enregistre la voix dans le navigateur (un clic pour commencer, un clic pour finir), le back envoie l'enregistrement à Gemini (`gemini-3.5-transcribe`, le modèle de Google fait pour la transcription), et le texte se pose dans la zone de saisie, où on le relit avant de l'envoyer. Les titres des nœuds du parcours sont donnés au modèle comme vocabulaire attendu. Claude ne reçoit pas d'audio : le tuteur ne voit que le texte, comme s'il avait été tapé.

Il faut une clé d'API Gemini dans `APPRENDRE_GEMINI_CLE` ; sans elle, le bouton n'apparaît pas. La clé reste dans le back : elle ne passe ni au front ni au tuteur. L'enregistrement n'est pas gardé.

## Lancer en local

```
python3 back/serveur.py          # http://127.0.0.1:8420, données dans ./donnees
python3 -m unittest discover tests
```

Réglages, par l'environnement : `APPRENDRE_DONNEES`, `APPRENDRE_ECOUTE`, `APPRENDRE_PORT`, `APPRENDRE_CLAUDE` (le binaire de Claude Code), `APPRENDRE_MODELE` (défaut `opus`), `APPRENDRE_EFFORT`. Pour la dictée : `APPRENDRE_GEMINI_CLE`, et au besoin `APPRENDRE_TRANSCRIPTION_MODELE`, `APPRENDRE_TRANSCRIPTION_LANGUE` (défaut `fr-FR`), `APPRENDRE_TRANSCRIPTION_MODE` (`smart`, sans les hésitations, ou `verbatim`).

Le serveur ne gère pas de comptes : il est fait pour une personne, derrière un proxy qui garde la porte.

## Les données

Sous `<données>/parcours/<id>/` : `parcours.json` (nom, objectif, départ, session du tuteur, sa taille en jetons, heure du dernier tour), `noeuds.json` (les nœuds), `messages.jsonl` (la discussion affichée), `consignes.md` (le prompt du tuteur, réécrit à chaque message). L'historique que Claude Code garde de la session est dans `~/.claude/projects/` ; s'il disparaît, le tuteur ouvre une session neuve et retrouve ce qui a été appris dans les nœuds.

## Production

Sur l'agent-pc, à `https://learn.antoine42.com` : joignable depuis internet par le tunnel Cloudflare de la machine, derrière Traefik et portier (connexion Google, réservée à qui portier laisse entrer).

Installer :

```
mkdir -p ~/prod/learnAnything/data && chmod 700 ~/prod/learnAnything/data
git clone https://github.com/AnMaLeNo/learnAnything.git ~/prod/learnAnything/repo
cp ~/prod/learnAnything/repo/deploy/env.exemple ~/prod/learnAnything/data/env       # puis l'ajuster
cp ~/prod/learnAnything/repo/deploy/learnanything.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now learnanything
```

Puis une route du proxy vers `127.0.0.1:8420`.

Mettre à jour, quand personne n'est en train d'attendre une réponse du tuteur :

```
cd ~/prod/learnAnything/repo && git-as-app pull --ff-only && systemctl --user restart learnanything
```

Un changement de `tuteur/REGLES.md` vaut dès le message suivant, pour tous les parcours.
