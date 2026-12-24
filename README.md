# learnAnything

Apprendre n'importe quoi en partant de presque zéro.

Quand on peine à apprendre quelque chose, c'est presque toujours qu'une explication s'appuie sur une notion qu'on ne connaît
pas. On peut combler chaque lacune quand elle se présente, mais chaque lacune en ouvre d'autres et on ne sait jamais jusqu'où
descendre. learnAnything fait l'inverse : on part du bas et on monte, **une notion à la fois, chacune expliquée uniquement
avec les notions déjà apprises**, jusqu'à l'objectif.

## Comment on s'en sert

On ouvre un **parcours** : ce qu'on veut apprendre, dans ses mots ou en collant un texte entier (une offre de stage, le sujet
d'un projet), et la langue du cours. Un point de départ si on en a un ; sinon le tuteur trouve la première brique qui manque.

Le **tuteur**, un Claude, explique alors une notion, avec un exemple et un dessin quand il aide, et pose une question. On répond
avec ses mots, au clavier ou en parlant. Quand c'est compris, la notion s'enregistre et il passe à la suivante. On peut aussi lui
dire « je connais déjà », ou « je n'ai pas compris ».

Les **notions** apprises s'empilent sous l'objectif : c'est le chemin parcouru. Chacune a sa fiche, qui se rouvre d'un clic,
depuis le chemin ou depuis son nom dans un texte. Ce qui est appris dans un parcours est appris pour les autres.

Pourquoi l'interface est ainsi : [docs/interface.md](docs/interface.md). Comment c'est fait, et pourquoi :
[docs/architecture.md](docs/architecture.md).

## Regarder, essayer, développer

Il faut Rust (1.93 ou plus) et Node 22.

```
cargo xtask demo     # http://127.0.0.1:8421 : des données inventées, un tuteur qui fait semblant, rien de réel
cargo xtask check    # tout ce qui doit être vert avant de rendre
```

Pour de vrai, il faut aussi Claude Code, connecté :

```
cargo xtask web      # la page, embarquée ensuite dans le programme
cargo run            # http://127.0.0.1:8420, données dans ./donnees
```

`cargo run -- --help` donne les réglages, tous dans l'environnement. Sans portier, le serveur est à une seule personne ; sans clé
Gemini, il n'y a pas de micro. Pour travailler sur la page, `npm run dev` (dans `web/`) la recharge à chaud et passe l'API au
serveur lancé à côté.

## Les comptes

L'appli n'a ni connexion ni mot de passe à elle. En production, elle est derrière [portier](https://github.com/AnMaLeNo/portier),
qui fait la connexion Google et sait qui a le droit d'entrer. L'appli lui demande, pour chaque requête, à qui elle est. Elle doit
rester « protégée » chez portier : sans identité, elle refuse tout.

Chacun a ses parcours, que lui seul voit, et deux limites par mois : des dollars de tuteur (au prix de l'API, mesurés par Claude
Code) et des minutes de dictée. Le propriétaire n'en a pas. Il les règle dans **Gestion**, où il voit aussi ce que chacun
consomme et ce qui n'a pas marché.

## La dictée

La voix est transcrite par Gemini (`gemini-transcribe-1`), dans la langue du parcours, avec les notions apprises pour
vocabulaire. Le texte se pose dans la saisie, où on le relit avant de l'envoyer. Google limite le nombre de transcriptions par
minute et par jour selon le palier du compte (au palier 1, pour ce modèle : 150 et 1 500, toutes personnes ensemble).

Chaque dictée est gardée, voix comprise, dans les données. Pour enquêter sur une transcription bizarre :

```
sqlite3 donnees/learnanything.db "SELECT datetime(at/1000,'unixepoch'), recording, heard, text, error FROM dictations ORDER BY at DESC LIMIT 20"
```

(ou `python3 -m sqlite3`, là où `sqlite3` manque). Ce sont des voix de personnes : elles ne sortent pas de la machine.

## En conteneur

L'image contient le programme et le Claude Code qu'il lance, à une version fixée (`CLAUDE_CODE` dans le `Dockerfile`). Le tuteur ne
voit de la machine que deux dossiers :

- `/donnees` : la base et les voix ;
- `/claude` : les sessions du tuteur.

Son compte Claude est un jeton d'un an, `CLAUDE_CODE_OAUTH_TOKEN`, créé par `claude setup-token`.

```
cp deploy/env.exemple .env        # puis y mettre le jeton
docker compose up -d --build      # http://127.0.0.1:8420
```

Avant de changer la version de Claude Code, rejouer ce qu'on sait de lui : `cargo test -p sandbox --test vrai_claude -- --ignored`.

## Production

Sur le Raspberry Pi d'Antoine, à `https://learn.antoine42.com`, derrière Traefik et portier, selon les règles du Pi
(`/srv/prod/CLAUDE.md`) :

```
/srv/prod/learnanything/
├── repo/                        le clone, sur main
└── data/
    ├── env                      le jeton de Claude, la clé Gemini, portier (modèle : deploy/env.exemple)
    ├── compose.override.yml     ce que le Pi ajoute (modèle : deploy/compose.override.exemple.yml)
    ├── base/                    monté sur /donnees
    └── sessions/                monté sur /claude
```

Les deux dossiers de données appartiennent au compte du conteneur (uid 10420). Mettre à jour :

```
cd /srv/prod/learnanything && git -C repo pull --ff-only
docker compose -p learnanything --project-directory repo -f repo/docker-compose.yml -f data/compose.override.yml build --build-arg JOBS=2
docker compose -p learnanything --project-directory repo -f repo/docker-compose.yml -f data/compose.override.yml up -d
```

Il n'y a pas à guetter un moment calme : à l'arrêt, les réponses en cours vont au bout, et les pages ouvertes se rechargent
d'elles-mêmes quand la nouvelle version répond. Un changement de `tuteur/REGLES.md` vaut pour tous les parcours dès leur prochain
message.
