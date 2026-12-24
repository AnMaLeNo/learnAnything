import type { UseQueryResult } from "@tanstack/react-query";
import { RotateCw } from "lucide-react";
import type { ReactNode } from "react";
import { isFinal, isShutOut } from "../api/client";
import { useStanding } from "../api/standing";
import { cx } from "../lib/classes";
import { french } from "../lib/text";
import { Alone } from "./Alone";
import { Button } from "./Button";
import { Notice } from "./Notice";
import { ShutOutAlone } from "./ShutOut";

type LoadedProps<T> = {
  query: UseQueryResult<T>;
  /** Sa silhouette, en attendant. */
  waiting?: ReactNode;
  /** Il n'y a rien d'autre sur la page. */
  isAlone?: boolean;
  children: (data: T) => ReactNode;
};

/** Ce que rend une demande au serveur, une fois arrivé ; en attendant, sa silhouette ; et s'il ne vient pas, pourquoi. */
export function Loaded<T>({ query, waiting, isAlone, children }: LoadedProps<T>) {
  const { data, error, refetch, isFetching } = query;
  if (data !== undefined) return children(data);
  if (!error) return waiting ?? <Skeleton />;
  return <Failure error={error} isAlone={isAlone} isRetrying={isFetching} onRetry={() => void refetch()} />;
}

type FailureProps = { error: Error; isAlone?: boolean; isRetrying: boolean; onRetry: () => void };

/** Pourquoi ce n'est pas venu, et de quoi le redemander si cela peut servir. */
function Failure({ error, isAlone, isRetrying, onRetry }: FailureProps) {
  const { shut } = useStanding();
  // Quand le serveur n'écoute plus la page, elle le dit déjà en tête.
  if (shut) return isAlone ? <ShutOutAlone shut={shut} /> : null;
  // S'il l'écoute de nouveau, ce qu'il avait refusé peut venir.
  const retry = (!isFinal(error) || isShutOut(error)) && (
    <Button small icon={RotateCw} busy={isRetrying} onClick={onRetry}>
      Réessayer
    </Button>
  );
  if (isAlone) return <Alone title={french(error.message)}>{retry}</Alone>;
  return (
    <Notice tone="bad" actions={retry}>
      {error.message}
    </Notice>
  );
}

/** La silhouette d'un texte, si la réponse se fait attendre. */
export const Skeleton = ({ className }: { className?: string }) => (
  <div role="status" aria-label="Chargement" className={cx("grid animate-late gap-3.5", className)}>
    {[42, 88, 94, 71].map((width) => (
      <span key={width} className="h-4 animate-wait rounded-full bg-line" style={{ width: `${width}%` }} />
    ))}
  </div>
);
