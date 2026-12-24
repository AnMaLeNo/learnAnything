import type { Entry, Live, Notion, Page, Turn } from "../api/types";
import { heading, partsOf, readLines, tidy } from "../markdown/reading";

/** Ce que la page sait de la discussion d'un parcours. */
export type Discussion = {
  /** Faux tant que le serveur ne l'a pas donnée. */
  isKnown: boolean;
  /** Du plus ancien au plus récent. */
  entries: Entry[];
  /** Il y en a de plus anciens, qu'elle n'a pas. */
  earlier: boolean;
  /** La réponse que le tuteur est en train de donner. */
  turn: Turn | null;
};

export const UNKNOWN: Discussion = { isKnown: false, entries: [], earlier: false, turn: null };

/** La discussion, une fois cet évènement passé. */
export function receive(discussion: Discussion, event: Live): Discussion {
  const { entries, earlier, turn } = discussion;
  switch (event.type) {
    case "opened": {
      const { page, follows } = event;
      // Quand ces éléments suivent les siens, la page sait mieux qu'eux s'il y en a avant.
      return { isKnown: true, entries: follows ? [...entries, ...page.entries] : page.entries, earlier: follows ? earlier : page.earlier, turn: event.turn };
    }
    case "entry": {
      const { entry } = event;
      if (entries.some(({ id }) => id === entry.id)) return discussion;
      // Le message que le tuteur écrivait est fini ; il peut en écrire un autre.
      return { ...discussion, entries: [...entries, entry], turn: turn && entry.kind === "tutor" ? { ...turn, text: "" } : turn };
    }
    case "turn":
      return { ...discussion, turn: event.turn };
    case "text":
      return turn ? { ...discussion, turn: { ...turn, text: turn.text + event.text } } : discussion;
    case "dropped":
      return { ...discussion, entries: entries.filter(({ id }) => id !== event.entry) };
    case "notion":
      return discussion;
  }
}

/** Ajoute, au début, ce qui précède. */
export function withEarlier(discussion: Discussion, { entries, earlier }: Page): Discussion {
  const first = discussion.entries[0]?.id ?? Number.POSITIVE_INFINITY;
  return { ...discussion, entries: [...entries.filter(({ id }) => id < first), ...discussion.entries], earlier };
}

/** Le dernier titre d'un message du tuteur : la notion où il en est. */
function lastTitle(message: string): string | null {
  const titles = readLines(message).flatMap(({ line, isCode }) => (isCode ? [] : (heading(line, 2) ?? [])));
  return titles.at(-1) ?? null;
}

/** La notion que le tuteur est en train d'expliquer : le dernier titre qu'il a écrit, tant qu'elle n'est pas apprise. */
export function currentTitle({ entries, turn }: Discussion, notions: Notion[]): string | null {
  // Un titre en train de s'écrire se montre une fois sa ligne finie.
  const writing = turn && lastTitle(turn.text.slice(0, turn.text.lastIndexOf("\n") + 1));
  let title = writing;
  for (let i = entries.length - 1; !title && i >= 0; i -= 1) {
    const entry = entries[i]!;
    if (entry.kind === "tutor") title = lastTitle(entry.text);
  }
  return title && !notions.some((notion) => tidy(notion.title) === tidy(title)) ? title : null;
}

/** Le tuteur vient de dire une notion apprise, et la suivante n'a pas encore de titre. */
export const isBetweenNotions = ({ turn }: Discussion): boolean => turn !== null && partsOf(turn.text).some(({ kind }) => kind === "learned");
