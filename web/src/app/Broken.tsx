import { Alone } from "../components/Alone";
import { Button } from "../components/Button";
import { page } from "../lib/page";

/** Quelque chose a cassé dans la page elle-même. Ce qu'on écrivait est gardé. */
export const Broken = () => (
  <Alone title="La page a eu un problème.">
    <Button look="primary" onClick={() => page.reload()}>
      Recharger
    </Button>
  </Alone>
);
