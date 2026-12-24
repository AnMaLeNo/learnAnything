import { type MouseEvent, type PointerEvent, useRef } from "react";

/** En deçà, le doigt n'a pas choisi ; au-delà, lâcher le volet le ferme. */
const STARTS = 8;
const CLOSES = 90;

/**
 * Tirer un volet vers le bas, par son en-tête, le ferme. À étaler sur le volet, qui suit le doigt sans passer par React ; son
 * en-tête laisse le geste à la page (`touch-action: none`).
 */
export function useSwipeDown(onClose: () => void) {
  const from = useRef<number | null>(null);
  const moved = useRef(0);

  function release({ currentTarget: sheet }: PointerEvent<HTMLElement>, isDone: boolean) {
    if (from.current === null) return;
    from.current = null;
    if (isDone && moved.current > CLOSES) return onClose();
    sheet.style.transition = "transform 0.2s ease-out";
    sheet.style.transform = "";
  }

  return {
    onPointerDown({ pointerType, target, clientY }: PointerEvent<HTMLElement>) {
      moved.current = 0;
      from.current = pointerType !== "mouse" && (target as Element).closest("header") ? clientY : null;
    },
    onPointerMove({ currentTarget: sheet, pointerId, clientY }: PointerEvent<HTMLElement>) {
      if (from.current === null) return;
      const down = Math.max(0, clientY - from.current);
      if (!moved.current && down < STARTS) return;
      if (!moved.current) sheet.setPointerCapture(pointerId);
      moved.current = down;
      sheet.style.transition = "";
      sheet.style.transform = `translateY(${down}px)`;
    },
    onPointerUp: (event: PointerEvent<HTMLElement>) => release(event, true),
    onPointerCancel: (event: PointerEvent<HTMLElement>) => release(event, false),
    /** Le doigt qui se lève après avoir tiré n'appuie sur aucun bouton. */
    onClickCapture(event: MouseEvent<HTMLElement>) {
      if (!moved.current) return;
      moved.current = 0;
      event.preventDefault();
      event.stopPropagation();
    },
  };
}
