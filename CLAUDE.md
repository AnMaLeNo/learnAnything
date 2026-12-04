# learnAnything

Une appli pour apprendre n'importe quoi en partant de presque zéro : un tuteur (un Claude isolé) enseigne une notion à la fois, chacune expliquée seulement avec celles déjà apprises. Le README dit comment elle marche, comment la lancer et comment elle est en production.

- `tuteur/` est ce qu'on injecte au Claude du tuteur, et rien d'autre ne lui parvient : `REGLES.md` (son prompt système) et `noeuds.py` (son seul serveur MCP). C'est le cœur du produit : un changement de règle se juge sur une vraie conversation, pas à la relecture.
- `back/` et `front/` n'ont aucune dépendance à installer (bibliothèque standard de Python, JavaScript sans outil de build). KaTeX est copié dans `front/vendor/`.
- Tests : `python3 -m unittest discover tests`. Ils n'appellent pas Claude.
- Le tuteur ne doit rien hériter de la machine où il tourne : si tu touches à `back/tuteur.py`, vérifie dans l'événement `init` de `claude -p --output-format stream-json` que `tools`, `mcp_servers` et `skills` ne contiennent que ce qui est voulu.
- Antoine veut une V1 très sobre, qu'on enrichit petit à petit d'après ses retours d'utilisation. Pas encore : les liens entre nœuds, la vérification automatique des explications.
