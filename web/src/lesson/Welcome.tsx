import { french } from "../lib/text";

const STEPS = [
  ["Une notion à la fois", "expliquée seulement avec celles que tu connais déjà."],
  ["Une question à la fin", "pour voir si tu as compris, pas si tu as retenu."],
  ["Réponds avec tes mots", "et si tu n’as pas compris, dis-le : le tuteur s’y prendra autrement."],
] as const;

/** Comment ça marche, avant le premier mot du tuteur de son premier parcours. */
export const Welcome = () => (
  <ul aria-label="Comment ça marche" className="grid gap-2.5 rounded-2xl border border-line px-5 py-4 text-soft">
    {STEPS.map(([what, how]) => (
      <li key={what}>
        <strong className="font-strong text-ink">{what}</strong>, {french(how)}
      </li>
    ))}
  </ul>
);
