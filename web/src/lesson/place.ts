/**
 * Ce que la discussion garde en place quand la hauteur où elle se montre change : le clavier d'un téléphone s'ouvre, la saisie
 * grandit.
 */
export type Hold =
  /**
   * Le dernier échange, tant que la personne n'a pas défilé : son début est en haut. `tallest` : la plus grande hauteur vue
   * depuis. Quand elle diminue, ce qui touchait le bas le touche encore ; quand elle revient, l'échange reprend sa place.
   */
  | { on: "exchange"; tallest: number }
  /** L'endroit où elle a défilé : ce qui touchait le bas de l'écran. */
  | { on: "place"; bottom: number };

/** Le début du dernier échange, quand on arrive et quand on envoie. */
export const AT_EXCHANGE: Hold = { on: "exchange", tallest: 0 };

export const atPlace = (scrollTop: number, height: number): Hold => ({ on: "place", bottom: scrollTop + height });

/** Ce qui est tenu, sachant la hauteur du moment. */
export const seenAt = (hold: Hold, height: number): Hold => (hold.on === "exchange" ? { on: "exchange", tallest: Math.max(hold.tallest, height) } : hold);

/** Le dernier échange dans la discussion : où il commence, et où commence la réponse du tuteur. */
type Landmarks = { exchange: number; answer: number };

/** Où faire défiler la discussion pour tenir ce qui doit l'être. */
export function scrollFor(hold: Hold, height: number, { exchange, answer }: Landmarks): number {
  if (hold.on === "place") return hold.bottom - height;
  // D'un très long message, on ne montre que la fin : la réponse doit avoir la place de s'écrire (`Thread` la lui garde).
  const top = Math.max(exchange, answer - hold.tallest * 0.4);
  return top + hold.tallest - height;
}
