# learnAnything

Une appli pour apprendre n'importe quoi en partant de presque zéro : un tuteur (un Claude isolé) enseigne une notion à la fois,
chacune expliquée seulement avec celles déjà apprises. Le [README](README.md) dit comment on s'en sert et comment elle tourne ; lis
[docs/architecture.md](docs/architecture.md) avant de toucher au code, [docs/interface.md](docs/interface.md) avant de toucher à la
page.

- **Identifiants en anglais ; commentaires, textes, messages et noms d'essais en français.** Un commentaire dit ce que le code ne
  peut pas dire : une contrainte, une mesure, un pourquoi. Pas de code mort, rien de gardé pour une version passée, pas d'emoji.
- **`cargo xtask check`** doit être vert avant de rendre ; **`cargo xtask demo`** montre le résultat sans rien toucher de réel (avec
  le cargo de rustup, pour clippy et rustfmt : `PATH="$HOME/.cargo/bin:$PATH"`).
- `web/src/api/types.ts` est écrit par `cargo test`, d'après `crates/learnanything/src/api.rs` : on ne le modifie pas à la main.

## Ce qu'Antoine a décidé

- `tuteur/` est ce qu'on dit au tuteur, et rien d'autre ne lui parvient de la machine. C'est le cœur du produit : un changement de
  règle se juge sur une vraie conversation, pas à la relecture. Même chose pour la consigne de résumé.
- Des autres parcours d'une personne, le tuteur ne reçoit que les titres des notions, jamais les explications ni les discussions ;
  et rien de ceux de quelqu'un d'autre. Une notion reste dans le parcours où elle a été apprise.
- Entrée va à la ligne ; seul le bouton envoie. « Envoyer » pendant une dictée arrête le micro, transcrit, puis envoie.
- Sur un ordinateur, la discussion à gauche et les notions à droite. Tout se regarde aussi sur un téléphone, clavier ouvert compris.
- Chaque dictée est gardée, voix comprise. Ces voix ne sortent pas de la machine de production sans qu'il le dise. La clé de Gemini
  n'atteint ni la page ni le tuteur.
- Deux limites par mois et par personne, le propriétaire sans limite, le micro coupé au bout de dix minutes, une session résumée à
  150 000 jetons ou au repos au-delà de 100 000.
- Les comptes viennent de portier : un changement chez lui se fait dans son projet, pas d'ici.
- Pas encore, à sa demande : les liens entre les notions, la vérification automatique des explications.
