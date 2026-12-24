import { useStanding } from "../api/standing";
import type { Refusal } from "../api/types";
import { page } from "../lib/page";
import { french } from "../lib/text";
import { Alone } from "./Alone";
import { Button } from "./Button";
import { Notice } from "./Notice";

// Le serveur n'écoute plus cette page, quoi qu'elle demande : la connexion a expiré, ou il ne veut pas de ce navigateur. Il dit
// lui-même pourquoi. Recharger reste un geste de la personne : de soi-même, la page tournerait en rond.

const Reload = ({ shut, small }: { shut: Refusal; small?: boolean }) => (
  <Button small={small} look="primary" onClick={() => page.reload()}>
    {shut.reason === "signed-out" ? "Se reconnecter" : "Recharger"}
  </Button>
);

/** Au-dessus de ce que la page montre encore. */
export function ShutOut({ className }: { className: string }) {
  const { shut } = useStanding();
  if (!shut) return null;
  return (
    <div className={className}>
      <Notice tone="bad" actions={<Reload small shut={shut} />}>
        {shut.message}
      </Notice>
    </div>
  );
}

/** Quand elle n'a rien d'autre à montrer. */
export const ShutOutAlone = ({ shut }: { shut: Refusal }) => (
  <Alone title={french(shut.message)}>
    <Reload shut={shut} />
  </Alone>
);
