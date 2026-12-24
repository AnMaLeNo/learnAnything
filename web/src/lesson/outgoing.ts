import type { Entry, Message } from "../api/types";
import { recall, remember } from "../lib/memory";

/** Un message de la personne, depuis l'appui sur « Envoyer » jusqu'à ce que le flux le rapporte. */
export type Outgoing = Message & { at: number } & (
    | { state: "sending" }
    /** Le serveur l'a : il va revenir par le flux. */
    | { state: "accepted" }
    /** `isOffline` : le serveur n'a pas répondu ; il repart de lui-même quand la liaison revient. */
    | { state: "failed"; why: string; isOffline: boolean }
  );

/** Une clé neuve. `crypto.randomUUID` n'existe qu'en https, et un serveur à une seule personne s'ouvre par l'adresse de la machine. */
export const newKey = (): string => Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, "0")).join("");

const storageKey = (course: string) => `envoi:${course}`;

/** Garde ce message tant que le serveur ne l'a pas : la page peut se fermer avant. */
export function keepOutgoing(course: string, outgoing: Outgoing | null): void {
  const isKept = outgoing && outgoing.state !== "accepted";
  remember(storageKey(course), isKept ? JSON.stringify({ key: outgoing.key, text: outgoing.text, at: outgoing.at }) : null);
}

/** Celui qu'une page fermée trop tôt n'a pas pu envoyer. Il a sa clé : le renvoyer ne le fera pas arriver deux fois. */
export function recallOutgoing(course: string): Outgoing | null {
  const kept = recall(storageKey(course));
  if (!kept) return null;
  const { key, text, at } = JSON.parse(kept) as Outgoing;
  return { key, text, at, state: "failed", why: "Ce message n’est pas parti.", isOffline: false };
}

/** Le même, tel qu'il sera dans la discussion : il s'y affiche sans attendre, et n'y bouge plus une fois reçu. */
export const asEntry = ({ key, text, at }: Outgoing): Entry => ({ id: Number.MAX_SAFE_INTEGER, at, kind: "learner", text, key });
