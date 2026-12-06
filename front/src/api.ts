// Ce que le back sait dire, et la façon de le lui demander.

export interface Noeud {
  id: number;
  titre: string;
  explication: string;
}

/** Un élément de la conversation enregistrée. */
export type Message =
  | { role: "eleve" | "tuteur" | "erreur"; texte: string }
  | { role: "outil"; outil: string; entree?: { titre?: string } };

export interface Resume {
  id: string;
  nom: string;
  objectif: string;
  depart: string;
  /** Le point de départ, ce sont les notions apprises dans ses autres parcours. */
  depuis_notions: boolean;
  noeuds: number;
}

export interface Parcours extends Omit<Resume, "noeuds"> {
  messages: Message[];
  noeuds: Noeud[];
  /** Le tuteur est en train de répondre. */
  en_cours: boolean;
}

export interface Moi {
  email: string;
  proprietaire: boolean;
  /** La limite de tuteur du mois est atteinte. */
  bloquee: boolean;
  message: string | null;
  deconnexion: string | null;
  /** Le micro est disponible : la dictée est réglée, et il reste des minutes. */
  dictee: boolean;
  message_dictee: string | null;
}

/** Ce qui arrive pendant la réponse du tuteur, au fil de l'eau. */
export type Evenement =
  | { type: "texte"; texte: string }
  | { type: "message"; texte: string }
  | { type: "outil"; outil: string; entree?: { titre?: string }; noeuds?: Noeud[] }
  | { type: "erreur"; message: string }
  | { type: "fin" }
  | { type: "termine" };

export interface Personne {
  id: string;
  email: string;
  proprietaire: boolean;
  parcours: number;
  dollars: number;
  bloquee: boolean;
  limite: number | null;
  minutes: number;
  sans_dictee: boolean;
  limite_dictee: number | null;
}

export interface Gestion {
  mois: string;
  reprise: string;
  limite: number;
  limite_dictee: number;
  personnes: Personne[];
  portail: string | null;
}

/** Le serveur a répondu, et c'est non : le message est fait pour être montré. */
export class Refus extends Error {}

/** Ce que dit une réponse refusée. Un 401 peut venir du proxy, quand la session a expiré. */
export async function refus(reponse: Response): Promise<Refus> {
  const donnees = await reponse.json().catch(() => ({}));
  const defaut = reponse.status === 401 ? "Tu n'es plus connecté : recharge la page." : `Erreur ${reponse.status}`;
  return new Refus(donnees.erreur || defaut);
}

/** Lit une adresse de l'API, ou lui envoie `corps` en JSON. */
export async function api<T>(chemin: string, corps?: unknown): Promise<T> {
  const reponse = await fetch(
    chemin,
    corps === undefined
      ? {}
      : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(corps) },
  );
  if (!reponse.ok) throw await refus(reponse);
  return reponse.json();
}
