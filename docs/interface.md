# L'interface de learnAnything

Une seule idée tient tout : **on part du bas et on monte.** L'objectif est en haut ; les notions apprises s'empilent dessous,
jusqu'au point de départ. À chaque instant, on sait ce qu'on est en train d'apprendre et ce qu'on attend de soi.

## Ce que l'usage a montré

Lu dans la production, dix-huit jours après la première version. C'est ce qui a guidé cette interface.

- Le formulaire d'un parcours était rempli d'avance avec l'objectif d'Antoine : les six autres personnes l'ont d'abord laissé
  tel quel, et ont suivi son parcours au lieu du leur. **Rien n'est plus rempli d'avance.**
- On n'a pas toujours compris quoi écrire, ni comment commencer, et des parcours ont été laissés là. **Ce qu'on attend de la
  personne se voit** : la question est dans un encadré, « À toi ».
- Des parcours portaient le même nom : rien ne permettait d'en corriger un. **Un parcours se modifie et se supprime.**
- On n'y apprend pas qu'en français, et la dictée n'entendait que lui. **Un parcours a sa langue.**
- Un soir, on a parlé à un micro que Gemini refusait déjà : tout a été perdu. **Le micro dit d'abord s'il marche, et une voix ne
  se perd pas.**
- Le tuteur dessinait avec des tirets et des barres. **Il sait dessiner.**
- Cinq personnes sur sept dictent, jusqu'à 45 fois en un jour. **La dictée n'est pas une option cachée.**

## Les principes

1. **Une chose à la fois.** La page montre l'explication en cours et sa question. Le reste attend qu'on aille le chercher.
2. **Tout se relit sans quitter la leçon.** Le nom d'une notion apprise, dans un texte, ouvre sa fiche à côté.
3. **Rien ne se perd** : ni ce qu'on tape, ni ce qu'on dit, ni la réponse en cours quand le réseau tombe.
4. **Rien ne part par réflexe.** Entrée va à la ligne ; seul le bouton envoie. Les débuts de phrase et la dictée remplissent
   la zone de saisie, ils n'envoient pas.
5. **Pareil partout.** Le téléphone et l'ordinateur ont les mêmes lieux et les mêmes mots ; seule la place change.

## Les lieux

| Adresse | Quoi |
|---|---|
| `/` | Le dernier parcours ouvert ; sinon la liste ; sinon la création |
| `/parcours` | « Mes parcours » |
| `/parcours/nouveau` | Commencer un parcours |
| `/parcours/:id` | La leçon |
| `/parcours/:id/notions` | Le chemin. Sur un ordinateur il est toujours là, à droite de la leçon |
| `/parcours/:id/notions/:notion` | La fiche d'une notion |
| `/parcours/:id/reglages` | Modifier ou supprimer le parcours |
| `/notions` | « Mes notions » : tout ce qui a été appris, tous parcours confondus |
| `/compte` | « Mon compte » |
| `/gestion` | La gestion, pour le propriétaire |

Chaque lieu a son adresse : le geste « retour » ferme ce qui est ouvert, un rechargement y revient.

### La leçon

Sur un ordinateur (à partir de 62rem), deux colonnes : la leçon sur le papier, le chemin à droite sur le fond. C'est la
disposition qu'Antoine trouve très bien. En dessous, la leçon a tout l'écran et le chemin est derrière le bouton
« 27 notions ».

**La discussion.** Ce que le tuteur écrit est un texte de livre, sans bulle, dans une colonne de 41rem au plus. Ce que la
personne répond est à droite, dans une bulle. Une notion apprise s'intercale : une pastille verte à son nom, qui ouvre sa
fiche. La date s'écrit quand le jour change.

**La question** du tuteur est dans un encadré ocre, « À toi ». C'est la seule chose ocre de la page avec, sur le chemin, la
notion en cours. Dans le texte du tuteur, c'est un bloc `> [!question]`.

**Un dessin** (un bloc de code `svg`) s'affiche sur une carte claire, dans les deux thèmes. Tant qu'il s'écrit : « Un dessin
arrive… ».

**Le défilement.** Quand on envoie, sa réponse monte en haut de l'écran et celle du tuteur s'écrit dessous, sans que rien ne
bouge : on lit du début, à son rythme. D'une réponse très longue, il ne reste que la fin : l'explication garde la plus grande
part de l'écran. À l'ouverture, on se retrouve au même endroit. Quand la place change (le clavier s'ouvre, la saisie grandit),
ce qui touchait le bas de l'écran continue de le toucher. Un bouton ramène à la fin quand on en est loin. Les échanges anciens
se chargent quand on remonte.

**L'attente.** « Le tuteur réfléchit », puis son texte. S'il échoue : ce qui s'est passé, en une phrase, et « Réessayer ».

**Sans réseau**, la page se rebranche d'elle-même ; au-delà de trois secondes, elle le dit sous le nom du parcours. Un message
qui n'est pas parti reste à sa place, avec « Modifier » et « Réessayer », et part tout seul quand le réseau revient.

**Les débuts de phrase**, au-dessus de la saisie, quand c'est à la personne de répondre : « Je connais déjà », « Je n'ai pas
compris », « Un autre exemple ». Un appui les écrit dans la saisie, où on peut les compléter. Après un jour sans venir, le
premier devient « Rappelle-moi où on en était ». Ils disparaissent dès qu'on écrit.

**La saisie** grandit avec le texte, jusqu'à 40 % de la hauteur. Ce qui n'est pas parti est gardé, parcours par parcours,
même si la page se ferme.

**La dictée** prend la place de la saisie : le temps, la voix telle que le micro l'entend, « Annuler », « Terminer » qui pose le
texte dans la saisie, « Envoyer » qui l'envoie aussitôt. Dans la dernière minute, c'est le temps qui reste. Quitter la leçon
arrête d'écouter, et ce qui a été dit arrive quand même dans le brouillon. Si la transcription échoue, la voix reste là, à
réessayer ou à jeter.

**Le premier parcours** commence par trois lignes qui disent comment ça marche : une notion à la fois, une question à la fin,
répondre avec ses mots.

### Le chemin

De haut en bas : l'objectif (deux lignes, qui se déplient) ; un trait en pointillé, parce qu'on ne sait pas ce qui reste ; « En
ce moment », le titre de la notion en cours d'explication (le dernier que le tuteur a écrit) ; les notions apprises, la plus
récente en haut, numérotées, reliées par un trait plein ; le point de départ. Au-delà de douze notions, un champ pour chercher.

### La fiche d'une notion

Son titre, le jour où elle a été apprise, le parcours si ce n'est pas celui-ci, son explication avec ses dessins, la précédente
et la suivante. Deux gestes, qui écrivent dans la saisie : « Réexplique-la-moi » et « Interroge-moi dessus ». Sur un ordinateur,
elle prend la place du chemin, à côté de la leçon. Sur un téléphone, elle monte du bas, et se tire vers le bas pour la fermer.

### Commencer un parcours

Quatre questions, dans l'ordre où elles viennent :

1. **Qu'est-ce que tu veux apprendre ?** Avec ses mots, ou un texte entier collé : une offre de stage, le sujet d'un projet,
   le programme d'un examen.
2. **Par où commencer ?** Facultatif. Vide, le tuteur part de la première brique qui manque ; il connaît les notions des autres
   parcours.
3. **Dans quelle langue ?** Celle du navigateur, proposée.
4. **Son nom**, court. Facultatif : à défaut, le début de l'objectif.

À la première visite, trois lignes au-dessus disent ce qu'est learnAnything.

### Mes parcours

Une carte par parcours, le dernier ouvert en tête : son nom, son objectif, combien de notions, la dernière apprise, depuis
quand, et si le tuteur attend une réponse.

### Mes notions

Un journal : tout ce qu'on a appris, jour par jour, tous parcours confondus, avec un champ pour chercher.

### Mon compte

L'adresse connectée ; où on en est de ses deux limites du mois, et quand elles repartent ; ce que l'appli garde, chez qui ça
passe (Anthropic, Google) et qui peut le lire, la personne qui tient le site comprise ; se déconnecter ; pour le propriétaire,
la gestion.

### La gestion

Mois par mois : les personnes, ce qu'elles ont consommé, leurs limites (vides : celles de tout le monde) ; les limites de tout
le monde ; ce qui n'a pas marché ; où en sont le compte Claude du tuteur et la dictée ; où inviter quelqu'un.

### Quand le serveur change, ou n'écoute plus

Une mise à jour recharge la page d'elle-même, quand rien n'est en train de s'y faire. Une connexion expirée, ou un navigateur
que le serveur refuse, se dit une fois, par-dessus ce qui est affiché, sans l'effacer.

## Les codes visuels

- **Deux couleurs, deux sens.** Le vert : ce qui est appris, et le geste principal. L'ocre : c'est à toi. Le rouge ne sert qu'à
  ce qui a échoué ou qui efface. Une couleur ne porte jamais seule une information.
- **Deux voix, deux polices.** Literata, une police de livre, pour ce que le tuteur écrit et pour les titres ; celle du système
  pour l'interface et pour ce que la personne écrit. Literata est servie par l'appli, jamais chargée d'ailleurs ; elle a le
  cyrillique et le grec.
- Du papier chaud, des filets fins, une ombre seulement pour ce qui flotte. Le thème suit le système.
- Texte de leçon à 17,5 px. Rien sous 13 px. Contraste d'au moins 4,5:1 partout, 7:1 pour ce qui se lit. Cibles de 44 px au
  doigt.
- Peu de mouvement : la notion apprise qui se pose sur le chemin, la fiche qui monte. Rien si la personne préfère sans.
- Aucun emoji.

## Les mots

On tutoie. Des phrases courtes, des verbes. Ni « nœud », ni « session », ni « jetons », ni « requête ». Une erreur dit ce qui se
passe et ce qu'on peut faire ; son détail technique va dans la gestion.
