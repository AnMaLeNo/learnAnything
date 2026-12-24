import { useEffect } from "react";

/** Le titre de l'onglet, et de la page dans l'historique. */
export function useTitle(title: string) {
  useEffect(() => {
    document.title = title === "learnAnything" ? title : `${title} · learnAnything`;
  }, [title]);
}
