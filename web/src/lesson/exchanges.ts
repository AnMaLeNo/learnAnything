import type { Entry } from "../api/types";
import { isSameDay } from "../lib/time";

export type Item = {
  key: string;
  entry: Entry;
  /** Le jour vient de changer. */
  isNewDay: boolean;
};

/** Ce que la personne a dit, et ce qui a suivi. */
export type Exchange = { key: string; items: Item[] };

/** Le premier échange, quand il ne commence pas par elle : le tuteur ouvre le parcours, ou la suite est au-dessus. */
export const OPENING = "debut";

/** Un message garde sa clé d'avant que le serveur l'ait reçu : la bulle qui s'affiche tout de suite reste la même. */
const keyOf = (entry: Entry): string => (entry.kind === "learner" && entry.key) || String(entry.id);

/** La place d'un texte du tuteur dans son échange. Celui qu'il écrit la garde une fois fini, et ne se redessine pas. */
export const textKey = (items: Item[]): string => `texte-${items.filter(({ entry }) => entry.kind === "tutor").length}`;

/** `earlier` : il y a des éléments avant ceux-là, et on ne sait pas de quel jour. */
export function exchanges(entries: Entry[], earlier: boolean): Exchange[] {
  const all: Exchange[] = [];
  let previous: Entry | undefined;
  for (const entry of entries) {
    const isNewDay = previous ? !isSameDay(previous.at, entry.at) : !earlier;
    previous = entry;
    if (entry.kind === "learner") all.push({ key: keyOf(entry), items: [] });
    else if (all.length === 0) all.push({ key: OPENING, items: [] });
    const { items } = all.at(-1)!;
    items.push({ key: entry.kind === "tutor" ? textKey(items) : keyOf(entry), entry, isNewDay });
  }
  return all;
}
