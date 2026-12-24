# Comment learnAnything est fait, et pourquoi

Le README dit à quoi sert l'appli et comment la lancer. Ici : les règles qui tiennent le tout, à lire avant de changer le
code. L'interface a son document à elle, [interface.md](interface.md).

## Les mots

| Dans le code | À l'écran | Ce que c'est |
|---|---|---|
| `Person` | | Une adresse Google que portier a laissée entrer |
| `Course` | parcours | Un objectif, un point de départ (ou aucun), une langue, une discussion, des notions |
| `Notion` | notion | Une chose apprise : un titre et l'explication qui a marché |
| `Entry` | | Un élément de la discussion, gardé dans la base |
| `Turn` | | Une réponse du tuteur en cours : elle commence, s'écrit, finit |
| `Tutor` | le tuteur | Claude Code sans écran, lancé pour un tour et isolé de tout |
| `Dictation` | dictée | Un enregistrement de la voix, devenu du texte |

## Les morceaux

```
 navigateur ──(portier : connexion Google)──▶ learnanything ──▶ SQLite, et les voix sur le disque
     ▲                                          │      ▲
     └───── un flux par parcours ouvert ────────┘      │ MCP, en boucle locale, un jeton par tour
                                                │      │
                                                └─▶ claude --print   (un processus par tour)
                                                └─▶ Gemini           (une dictée)
```

| Dossier | Quoi |
|---|---|
| `crates/learnanything` | Le programme : un seul binaire, qui sert aussi la page |
| `crates/sandbox` | Un faux Claude Code, un faux portier, un faux Gemini ; la démonstration et les essais de bout en bout |
| `crates/bascule` | La reprise des données de la version d'avant. À supprimer une fois la bascule faite |
| `web` | La page : React, TypeScript, Vite |
| `tuteur` | Ce qu'on dit au tuteur, compilé dans le programme : ses règles, et la consigne de ses résumés |
| `xtask` | Construire, montrer, vérifier |

Dans `crates/learnanything/src` :

| Module | Sa part |
|---|---|
| `api` | Le contrat avec la page : les types qui voyagent. `cargo test` en tire `web/src/api/types.ts` |
| `server` | HTTP : qui est là, les routes, les refus, le flux d'un parcours, les fichiers de la page |
| `classroom` | Les tours en cours, ce que voient les pages ouvertes, le résumé au repos, l'arrêt sans rien couper |
| `tutor` | Lancer Claude Code, lire ce qu'il écrit, lui servir ses outils |
| `speech`, `cards` | Lire dans son message les notions qu'il déclare apprises, et en tirer les fiches |
| `dictation` | Gemini : transcrire, garder la voix, retenir quand il n'accepte plus rien |
| `store` | La base SQLite. Personne d'autre n'écrit de SQL |
| `identity` | Demander à portier à qui est une requête |
| `limits` | Ce que chacun peut dépenser par mois |

## Le tuteur

Le compte Claude est un abonnement : on ne parle pas à l'API, on lance Claude Code. Un processus par tour (`claude --print`),
qui reprend la session du parcours (`--resume`) et s'éteint. Le lancer prend un tiers de seconde ici, une seconde sur le
Raspberry Pi ; le garder allumé entre deux messages, le temps que la personne réfléchisse, coûterait des centaines de
mégaoctets par élève pour gagner cette seconde.

**Il n'hérite de rien.** Ses règles remplacent le prompt de Claude Code ; aucun réglage, aucun `CLAUDE.md`, aucune compétence,
aucun outil intégré ; un environnement vidé ; des interrupteurs qui coupent ce que Claude Code glisserait de lui-même dans la
conversation (la date, le système, le dossier). Au début de chaque tour, l'évènement `init` dit de quels outils il dispose :
s'il n'a pas exactement les nôtres, ou s'il parle avant de l'avoir dit, le tour est arrêté.

**Le message d'une personne n'est qu'un message.** Claude Code donne un sens à deux écritures. `@/un/fichier` joint le contenu
du fichier : c'était, dans la première version, un moyen pour un invité de lire les discussions des autres ; deux interrupteurs
le coupent. Une barre oblique au début est une commande, qui n'atteint pas le modèle : une espace la précède.

Reste une chose qu'on ne sait pas couper : lancé avec la connexion de la machine, et non un jeton, Claude Code lui donne
l'adresse du compte connecté. Ce n'est le cas qu'en local, où la personne qui apprend est celle à qui est le compte.

**Son message est la leçon.** Il a toujours la même forme (`tuteur/REGLES.md`, « La forme ») : son retour sur la réponse, la
notion apprise, le titre de la suivante, son explication, sa question. L'appli y lit ce dont elle a besoin :

- `> [!appris] Division`, seul sur sa ligne, enregistre la notion, dès que la ligne est écrite. La page montre à cette place une
  pastille qui ouvre la fiche ;
- cette fiche est ce que le tuteur a écrit sous le titre `## Division`, jusqu'à la question, dans tous ses messages récents ;
- `> [!question]` devient l'encadré « À toi », et le dernier titre, « En ce moment ».

Avant, il enregistrait par un outil, en réécrivant l'explication. Mesuré avec le vrai Claude Code : le premier mot arrivait au
bout de quinze secondes, parce que l'explication était écrite deux fois, et parce que la réponse qui suit un appel d'outil
reste retenue cinq à sept secondes avant d'arriver d'un bloc. Ainsi, il arrive en deux secondes.

**Ses outils, c'est nous.** Pour le reste, un serveur MCP en boucle locale, sur un port que personne d'autre n'écoute, un jeton
neuf par tour qui n'ouvre que le parcours de ce tour. Ce jeton et ses consignes lui arrivent par des fichiers que lui seul lit :
une ligne de commande se lit par tous les comptes de la machine.

| Outil | |
|---|---|
| `creer_notion` | Enregistrer une notion que la personne connaît déjà, et qu'il n'a pas expliquée ici |
| `corriger_notion` | Remplacer une explication qui s'est révélée fausse, incomplète ou brouillonne |
| `lister_notions` | Tout ce que la personne a appris, ici et dans ses autres parcours : des titres |
| `relire_notion` | L'explication d'une notion d'ici |

**Ce qu'il doit savoir, on le lui dit** au lieu d'attendre qu'il le demande. À l'ouverture d'un parcours, il reçoit les titres
des notions des autres parcours. Ensuite, avec chaque message, celles apprises ailleurs depuis la dernière fois. Et si sa
session a disparu, ce qui a été appris ici et la fin de la discussion : il reprend le fil au lieu de recommencer. Ce qui vient
ainsi de l'appli est entre `<appli>` et `</appli>`.

Une exception : Claude peut refuser une session pour ce qu'elle contient, un message de la personne ou une parole du tuteur.
Elle est alors abandonnée, et rien de la discussion jusque-là n'est plus redonné (`courses.forgotten`) : la suivante serait
refusée aussi, et le parcours bloqué. Restent les notions, et ce que la personne écrit ensuite.

Rien de cela ne va dans le prompt système : il est en tête de la session, et le changer ferait réécrire tout le cache à
chaque notion apprise.

**Le résumé.** Une session relue dans l'heure vient du cache de Claude, presque pour rien ; après, elle est réécrite au prix
fort. Pour qu'elle ne grossisse pas sans fin, Claude Code la résume de lui-même à 150 000 jetons, et le back la fait résumer
(`/compact`) quand un parcours reste 45 minutes sans message au-delà de 100 000. Un crochet `PreCompact` donne notre consigne,
`tuteur/RESUME.md`, dans les deux cas. Un message envoyé pendant un résumé passe juste après.

**Le coût** d'un tour est celui que Claude Code compte lui-même (`model_usage_since_last_result`), au prix de l'API. Avec un
abonnement, ce n'est pas une facture : c'est ce que chacun prend sur le compte commun.

Ce qu'on sait de Claude Code se rejoue contre le vrai, à chaque changement de version :
`cargo test -p sandbox --test vrai_claude -- --ignored`.

## Un tour

1. Le message entre dans la base, avec la clé que la page lui a donnée : envoyé deux fois, il n'est gardé qu'une.
2. Le tour part dans sa propre tâche. La page peut se fermer, il va au bout.
3. Ce que le tuteur écrit part aussitôt vers les pages ouvertes, mais ce n'est qu'un aperçu : son message entre dans la base une
   fois fini, d'un bloc, d'après le texte entier que Claude Code redonne alors. Si une liaison coupée lui fait recommencer sa
   demande, l'aperçu s'efface et repart.
4. S'il échoue, la discussion le dit avec les mots de la personne, l'incident garde la cause pour le propriétaire, et
   « Réessayer » relance le tour sans rien retaper. Écrire autre chose le relance aussi : il répond à tout ce qui attend.

Il n'y a qu'un tour à la fois par parcours. À l'arrêt du programme, on n'en commence plus et on attend la fin de ceux qui
courent, et des dictées : mettre à jour ne coupe la parole à personne. Un arrêt brutal, lui, laisse sa marque
(`courses.answering`) : au démarrage suivant, la réponse emportée devient un échec qu'on peut relancer.

Un parcours supprimé pendant que le tuteur y répond disparaît tout de suite. La réponse finit sans personne, pour que ce
qu'elle coûte soit compté, puis la session s'efface.

## Le flux d'un parcours

Une page qui montre un parcours tient un seul flux, `GET /api/courses/<id>/live` : l'état à l'ouverture (`opened`), puis ce
qui arrive. Envoyer un message ne rend rien d'autre qu'un accusé : la suite vient par le flux, sur tous les écrans où le
parcours est ouvert.

Une liaison perdue n'est pas un cas à part : la page rouvre le flux en disant le dernier élément qu'elle a, et reçoit de
nouveau un état. Rien à rejouer, rien à numéroter. Le serveur donne un signe de vie toutes les cinq secondes ; au bout de douze
secondes de silence, ou au retour au premier plan, la page se rebranche.

Derrière le tunnel Cloudflare, une réponse 502 ou 504 est remplacée par une page de Cloudflare : l'appli n'en rend jamais.

## La dictée

La voix part du navigateur (32 kbit/s, assez pour de la parole : dix minutes font 2,4 Mo) et passe par Gemini avec la langue du
parcours et les titres de ses notions. Le texte se pose dans la zone de saisie, où on le relit.

- **Une voix ne se perd pas.** Si la transcription échoue, la page garde l'enregistrement et propose de réessayer. Si la page se
  ferme, la transcription va au bout : elle est gardée et comptée.
- **On ne laisse pas parler pour rien.** Quand Gemini refuse jusqu'à telle heure, le serveur le retient, et le micro le dit
  avant qu'on appuie.
- **Un texte trop long pour ce qui a été écouté n'a pas été dit** : sur un enregistrement presque vide, Gemini recopie le
  vocabulaire qu'on lui a donné. La personne n'en reçoit rien, la base le garde.
- **Chaque dictée est gardée**, la voix comprise, pour enquêter sur une transcription bizarre et comparer d'autres modèles.
  C'est un choix d'Antoine. Rien ne la sert : elle se lit sur le disque de la machine, dont elle ne sort pas. La page « Mon
  compte » le dit à chacun, et supprimer un parcours efface ses voix.

## Qui a le droit

- **Qui est là** : portier. On lui présente le cookie de la requête, pour le nom d'hôte de nos réglages ; on ne croit aucun
  en-tête. Pas d'identité, pas d'entrée : jamais de personne par défaut.
- **Deux sessions dans une même requête : personne.** Un autre site du même domaine peut poser la sienne à côté de la bonne, et
  portier lirait la première : la personne écrirait et dicterait chez quelqu'un d'autre sans le savoir.
- **Sans portier dans les réglages**, le serveur est à une seule personne, qui en est la propriétaire. Il ne répond alors qu'à
  une adresse IP ou à `localhost` : un site d'ailleurs peut faire mener son nom à cette machine, et serait chez lui.
- **Chacun ses parcours.** Celui d'un autre répond « introuvable », propriétaire compris.
- **Une requête qui change quelque chose vient de notre page** : le navigateur le dit (`Sec-Fetch-Site`).
- **La gestion** n'existe que pour le propriétaire.
- **Ce que le tuteur écrit n'est pas du HTML.** C'est du Markdown rendu en éléments React ; ses dessins sont affichés comme des
  images, où rien ne s'exécute.

## Les limites

**Par mois** : des dollars de tuteur, des minutes de dictée, remis à zéro le 1er à l'heure de Paris. Le propriétaire n'en a pas.
À sa limite de tuteur, on relit tout mais on n'écrit plus ; à celle de dictée, on écrit au clavier. La réponse en cours va
toujours au bout. Supprimer un parcours ne rend rien de ce qu'il a coûté.

**À la fois.** Ce qu'une réponse ou une dictée coûte ne se sait qu'à la fin. Pour que cent demandes lancées d'un coup ne passent
pas toutes sous la limite, une même personne a au plus deux réponses en cours, tous parcours confondus, et une dictée. Une voix
pèse jusqu'à vingt-cinq mégaoctets : elle n'est reçue qu'une fois la place prise. Et le plus ancien des flux d'une personne se
ferme quand elle en ouvre un vingt et unième.

**Contre l'emballement.** Trois dollars par réponse (elles coûtent quelques centimes, un peu plus d'un dollar au pire), deux
cents dictées par personne et par jour (Google en accepte 1 500, pour tout le monde). Personne ne devrait jamais voir ces deux
bornes.

## Les données

Sous `<données>/` : `learnanything.db` (tout, sauf les voix ; le schéma est dans `store/schema.sql`) et
`dictees/<mois>/<date>-<aléa>.webm`. Les instants sont en millisecondes depuis 1970.

Les sessions du tuteur sont chez Claude Code (`CLAUDE_CONFIG_DIR/projects/`). En perdre une n'arrête pas un parcours.

**Supprimer un parcours, c'est ne rien en laisser** : la discussion et les notions, écrasées dans les fichiers de la base et pas
seulement retirées ; les voix ; la session du tuteur. Il reste l'adresse de la personne, ce qu'elle a consommé et les pannes
rencontrées. Au démarrage, le programme ferme le dossier des données aux autres comptes de la machine, sauf au groupe à qui on
l'aurait ouvert.
