# learnAnything

Apprendre n'importe quoi en partant de presque zéro.

Quand on peine à apprendre quelque chose, c'est presque toujours qu'une explication s'appuie sur une notion qu'on ne connaît pas. On peut combler chaque lacune quand elle se présente, mais chaque lacune en ouvre d'autres et on ne sait jamais jusqu'où descendre. learnAnything fait l'inverse : on part d'un point de départ très bas et on monte, **une notion à la fois, chacune expliquée uniquement avec les notions déjà apprises**, jusqu'à l'objectif.

## Comment ça marche

On crée un **parcours** : un objectif (une offre de stage entière, par exemple) et un point de départ (« les additions et les multiplications »). Un tuteur choisit alors la prochaine notion, l'explique, pose une petite question, et quand elle est comprise l'enregistre comme un **nœud** : un titre et l'explication donnée. Les nœuds se relisent d'un clic, depuis leur liste ou depuis leur nom dans la discussion.

La page a deux mises en page. Sur un ordinateur, la discussion est à gauche et les notions apprises à droite. Sur un téléphone ou une tablette (moins de 60rem de large), la discussion a tout l'écran : le bouton « N notions » de l'en-tête fait glisser les notions depuis la droite, la fiche d'une notion monte du bas, et le geste « retour » ferme ce qui est ouvert au lieu de quitter l'appli (`front/src/couches.ts`). Quand le clavier s'ouvre, la page se cale sur ce qui reste visible (`front/src/ecran.ts`).

On peut suivre plusieurs parcours. Ce qu'on a appris dans l'un est appris pour les autres : le tuteur d'un parcours lit les titres des notions des autres parcours de la même personne, ne les réexplique pas, et s'appuie dessus en disant où elles ont été apprises. Une notion reste dans le parcours où elle a été apprise. À la création, la case « Partir de mes notions » (proposée dès qu'on a appris quelque chose) remplace le point de départ écrit : le tuteur commence par la première notion qui manque.

```
src/              le back, en Rust : un seul programme
  main.rs         l'entrée : le serveur, et les deux services qu'il rend lui-même au tuteur
  http.rs         ce qu'il répond au navigateur : le front, l'API, la réponse au fil de l'eau
  application.rs  l'appli en marche : les tours de conversation, le compactage au repos
  tour.rs         une réponse en cours, ses événements numérotés
  tuteur.rs       lance le tuteur pour chaque message et lit ce qu'il dit
  identite.rs     qui est là : demandé à portier, qui garde la porte
  personnes.rs    les personnes, ce qu'elles consomment, leurs limites par mois
  depot.rs        les parcours sur le disque, chacun à une personne
  noeuds.rs       les nœuds d'un parcours
  mcp.rs          le seul outil du tuteur : un serveur MCP (les nœuds du parcours, et ceux des autres parcours de la personne, à lire)
  dictee.rs       fait transcrire un enregistrement par Gemini
  enregistrements.rs  garde chaque dictée : la voix, la demande à Gemini, sa réponse
front/            la page, en TypeScript, assemblée par Vite
  index.html      l'appli : discussion, nœuds, formulaire d'un nouveau parcours, micro
  gestion.html    la page de gestion du propriétaire
  src/            app.ts (l'entrée), discussion.ts, dictee.ts, noeuds.ts, markdown.ts, api.ts, gestion.ts
tuteur/           ce qu'on injecte au tuteur, et rien d'autre (compilé dans le programme)
  REGLES.md       ses consignes
  DEPUIS_NOTIONS.md  son point de départ quand la personne part de ses notions
  RESUME.md       la consigne suivie quand sa session est résumée
tests/            le serveur de bout en bout, avec un faux Claude, un faux portier et un faux Gemini
```

Le tuteur est un Claude Code sans écran (`claude -p`), lancé par le back à chaque message et qui reprend la session du parcours (`--resume`). Il est isolé de la machine où il tourne : son prompt système est remplacé par `REGLES.md` suivi de l'objectif et du point de départ, il n'a aucun outil intégré (ni fichiers, ni commandes, ni web), aucun réglage ni `CLAUDE.md`, aucune compétence, et un seul serveur MCP, servi par le back lui-même (`learnanything noeuds <dossier du parcours>`). Ce serveur lui donne quatre outils : `lister_noeuds` et `creer_noeud` pour les nœuds du parcours, `lister_parcours` et `lister_noeuds_d_un_parcours` pour lire les titres des notions des autres parcours de la même personne (leurs explications ne lui sont pas données : le titre suffit à savoir qu'une notion est apprise). Il n'atteint ni les conversations, ni les parcours de quelqu'un d'autre. Seule sa connexion au compte Claude vient d'ailleurs : de la machine quand on lance le back à la main, d'un jeton quand il tourne en conteneur.

### Ce que coûte la session

Toute la conversation d'un parcours tient dans une session, relue à chaque message. Tant qu'on y revient dans l'heure, Claude la relit depuis son cache, presque pour rien ; après une heure, elle est réécrite en entier, au prix fort. Pour qu'elle ne grossisse pas sans fin, elle est compactée : Claude Code la remplace par un résumé, en gardant les derniers messages tels quels.

- À 150 000 jetons, Claude Code la compacte de lui-même, au début d'une réponse (`COMPACTAGE` dans `src/tuteur.rs`).
- Quand un parcours reste 45 minutes sans message et que sa session dépasse 100 000 jetons, le back la fait compacter pendant qu'elle est encore en cache (`REPOS` dans `src/application.rs`, `COMPACTAGE_AU_REPOS` dans `src/tuteur.rs`). Un message envoyé pendant ce résumé passe juste après.

Les règles, l'objectif et le point de départ ne sont jamais résumés : c'est le prompt système, renvoyé entier à chaque message. Le résumé suit `tuteur/RESUME.md`. La discussion affichée et les nœuds sont tenus par le back : un compactage n'y touche pas. La taille de la session se lit dans `parcours.json` (`contexte`).

Le back est en Rust (axum, tokio), le front en TypeScript sans framework, assemblé par Vite ; les formules sont affichées par KaTeX. Il faut Claude Code, connecté (ou l'image, qui l'apporte : voir « En conteneur »).

### La réponse au fil de l'eau

La réponse du tuteur arrive mot à mot, par un flux « server-sent events » : chaque événement porte un numéro, et le serveur donne un signe de vie toutes les 5 secondes quand il n'a rien à dire. Le tour, lui, vit sur le serveur : il va au bout même si la page disparaît. Si la liaison se perd (wifi qui saute, téléphone verrouillé), la page le remarque à l'erreur, au silence (12 secondes) ou à son retour au premier plan ; elle rouvre alors une liaison en demandant la suite à partir du dernier numéro reçu (`GET /api/parcours/<id>/flux?depuis=N`), et le texte reprend où il s'était arrêté. Si la réponse a fini entre-temps, elle relit le parcours.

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

Gemini limite le nombre de transcriptions par minute et par jour, selon le palier du compte (au palier 1, pour ce modèle : 10 par minute et 100 par jour, pour toutes les personnes ensemble ; le compte du jour repart à minuit, heure du Pacifique). Quand il refuse, la personne lit dans combien de temps la dictée revient, et écrit au clavier en attendant. Et sur un enregistrement presque vide, il lui arrive de rendre le vocabulaire qu'on lui a donné : un texte trop long pour la durée écoutée (plus de 30 caractères par seconde) n'est pas rendu à la personne, et le journal le marque `invente`.

Il faut une clé d'API Gemini dans `APPRENDRE_GEMINI_CLE` ; sans elle, le bouton n'apparaît pas. La clé reste dans le back : elle ne passe ni au front ni au tuteur.

Chaque dictée est gardée, pour pouvoir y revenir quand quelqu'un rapporte une transcription bizarre, et pour essayer plus tard d'autres modèles sur de vraies voix : l'enregistrement tel que le navigateur l'a envoyé, et une ligne de journal (qui, quand, dans quel parcours, ce qui a été demandé à Gemini, sa réponse entière ou son refus, le temps qu'il a mis). Le back ne sert rien de tout ça : ça se lit sur le disque, sous `<données>/dictees/`. Rien n'est effacé tout seul.

## Lancer en local

```
(cd front && npm ci && npm run build)   # le front, dans front/dist
cargo run                               # http://127.0.0.1:8420, données dans ./donnees
cargo test                              # les tests : ils n'appellent ni Claude ni Gemini
(cd front && npm run verifier)          # les types du front
```

Pour travailler sur le front, `npm run dev` (dans `front/`) le sert avec rechargement à chaud et passe l'API au back lancé à côté.

Réglages, par l'environnement : `APPRENDRE_DONNEES`, `APPRENDRE_FRONT` (le front assemblé, défaut `front/dist`), `APPRENDRE_ECOUTE`, `APPRENDRE_PORT`, `APPRENDRE_CLAUDE` (le binaire de Claude Code), `APPRENDRE_MODELE` (défaut `opus`), `APPRENDRE_EFFORT`. Pour les comptes : `APPRENDRE_PORTIER` (le socket de l'API locale de portier) et `APPRENDRE_HOTE` (le nom d'hôte de l'appli, tel que portier la connaît). Pour la dictée : `APPRENDRE_GEMINI_CLE`, et au besoin `APPRENDRE_TRANSCRIPTION_MODELE`, `APPRENDRE_TRANSCRIPTION_LANGUE` (défaut `fr-FR`), `APPRENDRE_TRANSCRIPTION_MODE` (`smart`, sans les hésitations, ou `verbatim`).

## Les données

Sous `<données>/` : `personnes.json` (les deux limites par défaut ; pour chaque personne son adresse, sa date d'arrivée, ses limites si elle en a à elle) et `consommation.jsonl` (les dépenses : des dollars pour le tuteur, des secondes pour la dictée).

Sous `<données>/dictees/` : les enregistrements de la dictée, rangés par mois (`2026-12/20261206T172003-1a2b3c4d.webm`), et `journal.jsonl`, une ligne par dictée : `le`, `personne`, `parcours`, `audio` (le fichier), `genre`, `octets`, `duree_navigateur` (ce que la page a mesuré), `demande` (le modèle et les réglages envoyés à Gemini, vocabulaire compris), `delai` (secondes d'attente), puis `texte`, `secondes` (ce que Gemini dit avoir écouté), `reponse` (sa réponse entière) et `invente` si le texte n'a pas été rendu, ou `erreur`.

Sous `<données>/parcours/<id>/` : `parcours.json` (nom, objectif, départ, `depuis_notions` quand la personne part de ses notions, la personne à qui il est, session du tuteur, sa taille en jetons, heure du dernier tour), `noeuds.json` (les nœuds), `messages.jsonl` (la discussion affichée), `consignes.md` (le prompt du tuteur, réécrit à chaque message), `cout.json` (ce que la session a déjà coûté). L'historique que Claude Code garde de la session est dans `~/.claude/projects/` (`/claude/projects/` en conteneur) ; s'il disparaît, le tuteur ouvre une session neuve et retrouve ce qui a été appris dans les nœuds.

## En conteneur

L'image (`Dockerfile`) assemble le front, compile le back, et contient le Claude Code qu'il lance pour le tuteur, à une version fixée (`CLAUDE_CODE`). Elle ne dépend d'aucun Claude installé sur la machine, et le tuteur ne voit de celle-ci que ce qu'on monte dans le conteneur :

- `/donnees` : les parcours, les personnes, les dépenses ;
- `/claude` : ce que Claude Code garde, dont les sessions des tuteurs (`CLAUDE_CONFIG_DIR`).

Le compte Claude du tuteur est un jeton longue durée, `CLAUDE_CODE_OAUTH_TOKEN`, créé par `claude setup-token` avec le compte voulu (il faut un abonnement Claude). Le back ne le transmet qu'au tuteur.

```
cp deploy/env.exemple .env        # puis y mettre le jeton
docker compose up -d --build      # http://127.0.0.1:8420
```

## Production

Sur le Raspberry Pi d'Antoine, à `https://learn.antoine42.com`, derrière Traefik et portier, selon les règles du Pi (`/srv/prod/CLAUDE.md`) :

```
/srv/prod/learnanything/
├── repo/                        le clone, sur main
└── data/
    ├── env                      le jeton de Claude, la clé Gemini, portier (modèle : deploy/env.exemple)
    ├── compose.override.yml     ce que le Pi ajoute (modèle : deploy/compose.override.exemple.yml)
    ├── donnees/                 monté sur /donnees
    └── claude/                  monté sur /claude
```

L'override monte aussi, en lecture seule, le dossier où portier pose le socket de son API locale : c'est par lui que le back sait qui est connecté. Les deux dossiers de données appartiennent au compte du conteneur (uid 10420).

Mettre à jour, quand personne n'est en train d'attendre une réponse du tuteur :

```
cd /srv/prod/learnanything && git -C repo pull --ff-only
docker compose -p learnanything --project-directory repo -f repo/docker-compose.yml -f data/compose.override.yml up -d --build
```

Un changement de `tuteur/REGLES.md` vaut dès que l'image est reconstruite, pour tous les parcours.

Déplacer un parcours d'une machine à une autre : son dossier va sous `donnees/parcours/`, et la session de son tuteur (`<session>.jsonl`, rangée par Claude Code sous `projects/<chemin du parcours, les / remplacés par des ->/`) sous `claude/projects/-donnees-parcours-<id>/`. Le tuteur reprend alors où il en était.
