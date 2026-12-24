import { useCallback, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { prefersCalm } from "../lib/screen";
import { AT_EXCHANGE, atPlace, type Hold, scrollFor, seenAt } from "./place";

/** À cette distance de la fin, on y est : pas besoin d'un bouton pour y aller. */
const NEAR = 80;

/**
 * Tient la discussion à sa place. Elle ne bouge que quand la personne la fait défiler ou envoie un message ; jamais parce que
 * le tuteur écrit. `last` : le dernier échange ; `isMine` : il vient d'être envoyé d'ici.
 */
export function useThread(last: string, isMine: boolean) {
  const view = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const endMark = useRef<HTMLDivElement>(null);
  const hold = useRef<Hold>(AT_EXCHANGE);
  /** Où on l'a mise, et la hauteur où elle se montrait : un défilement qui arrive ailleurs est celui de la personne. */
  const placed = useRef({ top: 0, height: 0 });
  const [isFar, setFar] = useState(false);

  const settle = useCallback(() => {
    const thread = view.current!;
    const exchange = content.current!.lastElementChild as HTMLElement;
    const answer = exchange.querySelector<HTMLElement>("[data-answer]")!;
    const height = thread.clientHeight;
    hold.current = seenAt(hold.current, height);
    thread.scrollTop = scrollFor(hold.current, height, { exchange: exchange.offsetTop, answer: answer.offsetTop });
    placed.current = { top: thread.scrollTop, height };
  }, []);

  // Un nouvel échange monte en haut de l'écran. Écrit sur un autre appareil, il ne dérange pas qui relisait plus haut.
  const show = useEffectEvent(() => {
    if (isMine || !isFar) hold.current = AT_EXCHANGE;
    settle();
  });
  useLayoutEffect(() => show(), [last]);

  // Au moment où la page change, pas un peu après : la discussion n'y est peut-être plus.
  useLayoutEffect(() => {
    const observer = new ResizeObserver(() => {
      // Le texte a changé de hauteur, pas l'écran : là où la personne a défilé, il n'y a rien à rattraper, et y toucher
      // arrêterait son geste. Au début du dernier échange, une police qui arrive a pu le décaler.
      if (hold.current.on === "place" && view.current!.clientHeight === placed.current.height) return;
      settle();
    });
    observer.observe(view.current!);
    observer.observe(content.current!);
    return () => observer.disconnect();
  }, [settle]);

  /** À poser sur la fin de la discussion, qui passe d'un échange au suivant. */
  const end = useCallback((mark: HTMLDivElement) => {
    endMark.current = mark;
    const observer = new IntersectionObserver((entries) => setFar(!entries.at(-1)!.isIntersecting), { root: mark.offsetParent, rootMargin: `0px 0px ${NEAR}px` });
    observer.observe(mark);
    return () => observer.disconnect();
  }, []);

  return {
    view,
    content,
    end,
    isFar,
    onScroll() {
      const { scrollTop, clientHeight } = view.current!;
      if (Math.abs(scrollTop - placed.current.top) < 2) return;
      placed.current = { top: scrollTop, height: clientHeight };
      hold.current = atPlace(scrollTop, clientHeight);
    },
    /** Fait un changement au-dessus de ce qui se voit, sans que ce qui se voit bouge. */
    keepPlace(change: () => void) {
      const thread = view.current!;
      const before = endMark.current!.offsetTop;
      change();
      if (hold.current.on === "exchange") return settle();
      thread.scrollTop += endMark.current!.offsetTop - before;
      placed.current = { top: thread.scrollTop, height: thread.clientHeight };
      hold.current = atPlace(thread.scrollTop, thread.clientHeight);
    },
    goToEnd() {
      const thread = view.current!;
      thread.scrollTo({ top: endMark.current!.offsetTop - thread.clientHeight + 24, behavior: prefersCalm() ? "auto" : "smooth" });
    },
  };
}
