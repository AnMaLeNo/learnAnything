import type { ReactNode } from "react";
import { useDialog } from "../components/Dialog";
import { ShutOut } from "../components/ShutOut";
import { useSwipeDown } from "./useSwipeDown";

/**
 * Sur un téléphone, ce qui s'ouvre par-dessus la leçon monte du bas, et se tire vers le bas pour le fermer. La fenêtre a toute
 * la hauteur visible, clavier déduit, et le volet s'y pose en bas : le champ où l'on cherche reste au-dessus du clavier.
 */
export const Sheet = ({ label, onClose, children }: { label: string; onClose: () => void; children: ReactNode }) => (
  // oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-noninteractive-element-interactions
  <dialog {...useDialog(onClose)} aria-label={label} className="m-0 h-(--height) max-h-none w-full max-w-none flex-col justify-end bg-transparent pt-8 text-ink open:flex">
    <div
      {...useSwipeDown(onClose)}
      // Avec un champ où chercher, il a toute la hauteur : ce qu'on trouve ne doit pas faire bouger ce champ.
      className="mx-auto flex max-h-full min-h-[55%] w-full max-w-[41rem] animate-rise flex-col rounded-t-3xl bg-ground pt-2 shadow-float *:[header]:touch-none has-[[type=search]]:min-h-full"
    >
      <span aria-hidden className="mx-auto h-1 w-10 shrink-0 rounded-full bg-edge/60" />
      {/* Le volet couvre la page, et ce qu'elle disait. */}
      <ShutOut className="flex-none px-3 pt-3" />
      {children}
    </div>
  </dialog>
);
