# learnAnything

Une appli pour apprendre n'importe quoi en partant de presque zéro : un tuteur (un Claude isolé) enseigne une notion à la fois, chacune expliquée seulement avec celles déjà apprises. Le README dit comment elle marche, comment la lancer et comment elle est en production.

- `tuteur/` est ce qu'on injecte au Claude du tuteur, et rien d'autre ne lui parvient : `REGLES.md` (son prompt système) et `noeuds.py` (son seul serveur MCP). C'est le cœur du produit : un changement de règle se juge sur une vraie conversation, pas à la relecture.
- `back/` et `front/` n'ont aucune dépendance à installer (bibliothèque standard de Python, JavaScript sans outil de build). KaTeX est copié dans `front/vendor/`.
- Tests : `python3 -m unittest discover tests`. Ils n'appellent ni Claude ni Gemini.
- La dictée (`back/transcription.py`) envoie la voix à Gemini ; sa clé ne doit jamais atteindre le front ni le tuteur (`tuteur.environnement()` ne laisse passer que le strict nécessaire).
- La session du tuteur se compacte à 150 000 jetons (Claude Code) ou au repos au-delà de 100 000 (le back) : le README dit comment. Ces choix sont ceux d'Antoine ; `tuteur/RESUME.md` est la consigne de résumé, et elle se juge elle aussi sur un vrai résumé.
- Les comptes viennent de portier (`back/identite.py`) : l'appli n'a pas de connexion à elle, et une requête sans identité est refusée, jamais traitée comme une personne par défaut. Un changement dans portier ne se fait pas d'ici : c'est un autre projet. Chaque personne a ses parcours et deux limites par mois, que le propriétaire règle dans `/gestion` : des dollars pour le tuteur, des minutes pour la dictée. Ces choix, comme le propriétaire sans limite et le micro coupé au bout de 10 minutes, sont ceux d'Antoine.
- La production est un conteneur (`Dockerfile`, `docker-compose.yml`) : le back et Claude Code dans la même image, le compte Claude donné par un jeton dans l'environnement. Ce qui est propre à une machine (routes, montages, secrets) reste hors du dépôt ; `deploy/` n'en porte que des modèles.
- Le tuteur ne doit rien hériter de la machine où il tourne : si tu touches à `back/tuteur.py`, vérifie dans l'événement `init` de `claude -p --output-format stream-json` que `tools`, `mcp_servers` et `skills` ne contiennent que ce qui est voulu.
- Antoine veut une V1 très sobre, qu'on enrichit petit à petit d'après ses retours d'utilisation. Pas encore : les liens entre nœuds, la vérification automatique des explications.
