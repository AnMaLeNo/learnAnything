import { useLocation, useNavigate, useParams } from "react-router";
import { places } from "../app/places";

/** Ce que l'historique retient de ce qui est ouvert. */
type Step = {
  /** Combien de pas le séparent de la leçon ; rien quand on est arrivé là sans passer par elle : d'un favori, de « Mes notions ». */
  depth?: number;
  /** On y est venu depuis le chemin. */
  fromPath?: boolean;
};

/**
 * Ce qui s'ouvre à côté de la leçon, ou par-dessus : le chemin, une fiche. Le geste « retour » revient d'un pas ; fermer
 * revient à la leçon d'un coup, sans laisser dans l'historique de quoi rouvrir ce qu'on vient de fermer.
 */
export function usePanel() {
  const { course = "" } = useParams();
  const { pathname, state } = useLocation();
  const navigate = useNavigate();
  const lesson = places.lesson(course);
  const { depth, fromPath }: Step = pathname === lesson ? { depth: 0 } : ((state as Step | null) ?? {});

  return {
    course,
    /** L'état d'un lien qui ouvre un pas plus loin. */
    further: { depth: depth === undefined ? undefined : depth + 1 } satisfies Step,
    /** Celui d'un lien qui prend la place de ce qui est ouvert. */
    instead: { depth, fromPath } satisfies Step,
    close: () => void (depth ? navigate(-depth) : navigate(lesson, { replace: true })),
    /** Revient au chemin, qu'il soit derrière ou pas. */
    showPath: () => void (fromPath ? navigate(-1) : navigate(places.path(course), { replace: true, state: { depth } satisfies Step })),
  };
}
