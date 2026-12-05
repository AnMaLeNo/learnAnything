# learnAnything

Apprendre n'importe quoi en partant de presque zéro.

Quand on peine à apprendre quelque chose, c'est presque toujours qu'une explication s'appuie sur une notion qu'on ne connaît pas. On peut combler chaque lacune quand elle se présente, mais chaque lacune en ouvre d'autres et on ne sait jamais jusqu'où descendre. learnAnything fait l'inverse : on part d'un point de départ très bas et on monte, **une notion à la fois, chacune expliquée uniquement avec les notions déjà apprises**, jusqu'à l'objectif.

## Comment ça marche

On crée un **parcours** : un objectif (une offre de stage entière, par exemple) et un point de départ (« les additions et les multiplications »). Un tuteur choisit alors la prochaine notion, l'explique, pose une petite question, et quand elle est comprise l'enregistre comme un **nœud** : un titre et l'explication donnée. Les nœuds se relisent d'un clic, depuis leur liste ou depuis leur nom dans la discussion.

```
front/            la page : discussion, nœuds, formulaire d'un nouveau parcours, micro ;
                  et la page de gestion du propriétaire (gestion.html)
back/
  serveur.py      le serveur HTTP : sert le front, tient les parcours, diffuse les réponses
  identite.py     qui est là : demandé à portier, qui garde la porte
  personnes.py    les personnes, ce qu'elles consomment, leurs limites par mois
  parcours.py     les parcours sur le disque, chacun à une personne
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

### Les comptes

L'appli n'a ni connexion ni mot de passe à elle. En production, elle est derrière [portier](https://github.com/AnMaLeNo/portier), qui fait la connexion Google, sait qui a le droit d'entrer et crée les invitations. Le back lui demande seulement, pour chaque requête, à qui elle appartient : il lui montre le cookie reçu (`POST /session` de son API locale, sur un socket Unix) plutôt que de croire l'en-tête `X-Portier-Email`, qu'un programme de la machine pourrait inventer. Une requête sans identité est refusée : l'appli doit rester « protégée » chez portier.

À sa première visite, une adresse reçoit un identifiant (`personnes.json`) : ses parcours sont à elle, et elle seule les voit. Les parcours créés avant les comptes reviennent au propriétaire de portier, à sa première visite. Le menu du compte, en haut à droite, donne l'adresse connectée et la déconnexion.

Sans portier (`APPRENDRE_PORTIER` absent), le serveur est à une seule personne, qui en est la propriétaire : c'est le cas en local.

### Les limites par mois

Chaque personne a deux limites par mois, remises à zéro le 1er. Le propriétaire n'en a aucune.

- **Le tuteur, en dollars** (5 $ tant que rien n'est réglé), au prix de l'API : Claude Code donne, à la fin de chaque réponse, ce que la session a coûté depuis son début, et le back en retient la part du tour (`cout.json` du parcours garde le total déjà vu). Les résumés de la session comptent aussi. Avec un abonnement Claude, ce n'est pas une facture : c'est la mesure de ce que chacun prend sur le compte commun. À sa limite, la personne relit tout mais ne peut plus écrire au tuteur ; la réponse en cours va au bout.
- **La dictée, en minutes** (60 tant que rien n'est réglé) : la durée de voix que Gemini dit avoir écoutée (25 jetons audio par seconde, d'après son tarif) ; s'il ne la dit pas, celle que le navigateur a mesurée. À sa limite, la personne n'a plus de micro, mais écrit toujours. Un micro oublié s'arrête tout seul au bout de 10 minutes, et ce qui a été dit est transcrit.

Tout est écrit dans `consommation.jsonl`, une ligne par dépense.

La page `/gestion`, réservée au propriétaire, montre les personnes déjà venues, ce qu'elles ont consommé dans le mois, et règle les deux limites de tout le monde ou celles de quelqu'un. Inviter ou retirer quelqu'un se fait chez portier.

### La dictée

Pour parler au lieu de taper : le bouton micro enregistre la voix dans le navigateur (un clic pour commencer, un clic pour finir), le back envoie l'enregistrement à Gemini (`gemini-3.5-transcribe`, le modèle de Google fait pour la transcription), et le texte se pose dans la zone de saisie, où on le relit avant de l'envoyer. Les titres des nœuds du parcours sont donnés au modèle comme vocabulaire attendu. Claude ne reçoit pas d'audio : le tuteur ne voit que le texte, comme s'il avait été tapé.

Il faut une clé d'API Gemini dans `APPRENDRE_GEMINI_CLE` ; sans elle, le bouton n'apparaît pas. La clé reste dans le back : elle ne passe ni au front ni au tuteur. L'enregistrement n'est pas gardé.

## Lancer en local

```
python3 back/serveur.py          # http://127.0.0.1:8420, données dans ./donnees
python3 -m unittest discover tests
```

Réglages, par l'environnement : `APPRENDRE_DONNEES`, `APPRENDRE_ECOUTE`, `APPRENDRE_PORT`, `APPRENDRE_CLAUDE` (le binaire de Claude Code), `APPRENDRE_MODELE` (défaut `opus`), `APPRENDRE_EFFORT`. Pour les comptes : `APPRENDRE_PORTIER` (le socket de l'API locale de portier) et `APPRENDRE_HOTE` (le nom d'hôte de l'appli, tel que portier la connaît). Pour la dictée : `APPRENDRE_GEMINI_CLE`, et au besoin `APPRENDRE_TRANSCRIPTION_MODELE`, `APPRENDRE_TRANSCRIPTION_LANGUE` (défaut `fr-FR`), `APPRENDRE_TRANSCRIPTION_MODE` (`smart`, sans les hésitations, ou `verbatim`).

## Les données

Sous `<données>/` : `personnes.json` (les deux limites par défaut ; pour chaque personne son adresse, sa date d'arrivée, ses limites si elle en a à elle) et `consommation.jsonl` (les dépenses : des dollars pour le tuteur, des secondes pour la dictée).

Sous `<données>/parcours/<id>/` : `parcours.json` (nom, objectif, départ, la personne à qui il est, session du tuteur, sa taille en jetons, heure du dernier tour), `noeuds.json` (les nœuds), `messages.jsonl` (la discussion affichée), `consignes.md` (le prompt du tuteur, réécrit à chaque message), `cout.json` (ce que la session a déjà coûté). L'historique que Claude Code garde de la session est dans `~/.claude/projects/` ; s'il disparaît, le tuteur ouvre une session neuve et retrouve ce qui a été appris dans les nœuds.

## Production

Sur l'agent-pc, à `https://learn.antoine42.com` : joignable depuis internet par le tunnel Cloudflare de la machine, derrière Traefik et portier (connexion Google, réservée à qui portier laisse entrer). Le back lit l'identité par le socket de portier, qui doit lui être lisible (même compte, ou même groupe).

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
