import type { Language } from "../api/types";
import { cx } from "../lib/classes";
import { useNow } from "../lib/now";
import { focusComposer } from "./Composer";
import { writeDraft } from "./drafts";
import { phrasesIn } from "./phrases";

const DAY = 86_400_000;

type StartersProps = {
  course: string;
  language: Language;
  /** Le dernier élément de la discussion, si c'est à la personne de répondre. */
  since: number | null;
};

/**
 * De quoi commencer sa réponse : un appui l'écrit dans la saisie, où elle se complète. Rien ne part. Pendant que le tuteur
 * répond, ils se cachent mais gardent leur place : en revenant, ils pousseraient ce qu'on est en train de lire.
 */
export function Starters({ course, language, since }: StartersProps) {
  const { known, lost, example, resume } = phrasesIn(language);
  const now = useNow();
  const isBack = since !== null && now - since > DAY;
  return (
    <ul
      aria-label="Débuts de réponse"
      lang={language}
      className={cx("-mx-4 mb-2.5 flex gap-2 overflow-x-auto mask-r-from-[calc(100%-1.25rem)] px-4 [scrollbar-width:none] wide:mx-0 wide:px-0", since === null ? "invisible" : "animate-appear")}
    >
      {[isBack ? resume : known, lost, example].map((phrase) => (
        <li key={phrase} className="shrink-0">
          <button
            type="button"
            onClick={() => {
              writeDraft(course, `${phrase} `);
              focusComposer();
            }}
            className="rounded-full border border-line bg-paper px-3.5 py-1.5 text-small text-soft transition-colors hover:border-edge hover:text-ink pointer-coarse:py-2.5"
          >
            {phrase}
          </button>
        </li>
      ))}
    </ul>
  );
}
