import { type ReactNode, useId, useLayoutEffect, useRef } from "react";
import { french } from "../lib/text";
import { Button } from "./Button";

/**
 * Une fenêtre au-dessus de la page : le navigateur y garde le foyer, Échap la ferme, et le foyer revient d'où il venait. À
 * étaler sur un `dialog`, qui n'a pas de marge à lui : un appui sur lui-même vient donc d'à côté de ce qu'il montre.
 */
export function useDialog(onClose: () => void) {
  const ref = useRef<HTMLDialogElement>(null);
  // Avant l'affichage, et surtout avant le retrait : une fenêtre déjà sortie de la page ne rend plus le foyer.
  useLayoutEffect(() => {
    const dialog = ref.current!;
    dialog.showModal();
    // Sans cela, le foyer irait au premier bouton venu.
    dialog.focus();
    return () => dialog.close();
  }, []);
  return {
    ref,
    tabIndex: -1,
    onCancel: (event: { preventDefault: () => void }) => {
      event.preventDefault();
      onClose();
    },
    onClick: (event: { target: EventTarget; currentTarget: EventTarget }) => event.target === event.currentTarget && onClose(),
  };
}

type ConfirmProps = {
  title: string;
  /** Le nom du geste, sur le bouton. */
  action: string;
  busy: boolean;
  onConfirm: () => void;
  onClose: () => void;
  /** Ce qui sera perdu. */
  children: ReactNode;
};

/** Demande avant un geste qu'on ne peut pas défaire. */
export function Confirm({ title, action, busy, onConfirm, onClose, children }: ConfirmProps) {
  const id = useId();
  return (
    // oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-noninteractive-element-interactions
    <dialog
      {...useDialog(onClose)}
      aria-labelledby={id}
      className="m-auto w-[min(27rem,calc(100%-2rem))] animate-appear rounded-3xl bg-paper text-body text-ink shadow-float"
    >
      <div className="grid gap-3 p-6">
        <h2 id={id} className="font-book text-heading">
          {french(title)}
        </h2>
        {children}
        <div className="mt-3 flex flex-wrap justify-end gap-2.5">
          <Button onClick={onClose}>Annuler</Button>
          <Button look="danger" busy={busy} onClick={onConfirm}>
            {action}
          </Button>
        </div>
      </div>
    </dialog>
  );
}
