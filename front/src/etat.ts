// Ce que les parties de la page ont besoin de savoir les unes des autres.

export const etat = {
  /** L'identifiant du parcours ouvert. */
  courant: null as string | null,
  /** Le tuteur est en train de répondre. */
  occupe: false,
  /** La personne a atteint sa limite du mois : elle relit, mais n'envoie plus rien. */
  bloquee: false,
  /** « Envoyer » a été demandé pendant une dictée : le message part dès qu'elle est transcrite. */
  envoiApresDictee: false,
};
