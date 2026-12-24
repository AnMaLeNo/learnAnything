import { ArrowLeft, ArrowRight, ChevronLeft, X } from "lucide-react";
import { useEffect, useMemo, useRef } from "react";
import { Link } from "react-router";
import { useCourses, useExplanation, useMe, useNotions } from "../api/queries";
import type { Course, Notion } from "../api/types";
import { places } from "../app/places";
import { Button, IconButton } from "../components/Button";
import { Loaded } from "../components/Loaded";
import { Notice } from "../components/Notice";
import { useNow } from "../lib/now";
import { onDay } from "../lib/time";
import { focusComposer } from "../lesson/Composer";
import { addToDraft } from "../lesson/drafts";
import { phrasesIn } from "../lesson/phrases";
import type { Lexicon } from "../markdown/lexicon";
import { Markdown } from "../markdown/Markdown";
import { Title } from "../markdown/Title";
import { usePanel } from "./usePanel";

type NotionCardProps = {
  id: number;
  /** Le parcours dont la leçon est à côté ; la notion peut venir d'un autre. */
  course: Course;
  lexicon: Lexicon;
  /** Sur un téléphone, de quoi revenir à la leçon. */
  onClose?: () => void;
};

/** La fiche d'une notion : de quoi la relire sans quitter la leçon. */
export function NotionCard({ id, course, lexicon, onClose }: NotionCardProps) {
  const notions = useNotions();
  const notion = notions.data?.find((one) => one.id === id);
  const { close, showPath } = usePanel();
  return (
    <>
      <header className="flex h-14 shrink-0 items-center gap-2 px-3">
        {/* Sur un ordinateur, le chemin est à sa place dès que la fiche n'y est plus. */}
        <button
          type="button"
          onClick={onClose ? showPath : close}
          className="tap flex items-center gap-1 rounded-[0.7rem] py-1.5 pr-3 pl-1.5 text-small text-soft transition-colors hover:bg-sunk hover:text-ink"
        >
          <ChevronLeft size={19} aria-hidden />
          Le chemin
        </button>
        {onClose && <IconButton label="Fermer" icon={X} onClick={onClose} className="ml-auto" />}
      </header>
      <div key={id} className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pb-[max(2rem,env(safe-area-inset-bottom))] quiet-scroll">
        {notion ? (
          <Card notion={notion} course={course} lexicon={lexicon} />
        ) : (
          <Loaded query={notions}>{() => <Notice>Cette notion n'existe pas, ou plus.</Notice>}</Loaded>
        )}
      </div>
    </>
  );
}

function Card({ notion, course, lexicon }: { notion: Notion; course: Course; lexicon: Lexicon }) {
  const explanation = useExplanation(notion.id);
  const origin = useCourses().data?.find(({ id }) => id === notion.course);
  const now = useNow();
  const title = useRef<HTMLHeadingElement>(null);
  // Au clavier et à la lecture d'écran, on arrive au début de la fiche.
  useEffect(() => title.current?.focus({ preventScroll: true }), []);

  const correctedAt = explanation.data?.correctedAt;
  return (
    <article>
      <h2 ref={title} tabIndex={-1} className="pt-1 font-book text-heading text-balance wrap-anywhere">
        <Title>{notion.title}</Title>
      </h2>
      <p className="mt-1 mb-4 text-small text-soft">
        Apprise {onDay(notion.learnedAt, now)}
        {notion.course === course.id ? ` · notion ${notion.rank}` : origin && ` · dans ${origin.name}`}
        {correctedAt && ` · corrigée ${onDay(correctedAt, now)}`}
      </p>
      <Loaded query={explanation}>
        {({ text }) => (
          <div className="[--prose:1rem]">
            <Markdown text={text} language={origin?.language ?? course.language} lexicon={lexicon} except={notion.id} />
          </div>
        )}
      </Loaded>
      <Asks notion={notion} course={course} />
      <Neighbours notion={notion} />
    </article>
  );
}

/** Ce qu'on peut demander au tuteur sur elle. La phrase s'écrit dans la saisie ; c'est la personne qui l'envoie. */
function Asks({ notion, course }: { notion: Notion; course: Course }) {
  const { close } = usePanel();
  const isExhausted = useMe().data?.tutor.exhausted;
  if (isExhausted) return null;
  const { explain, quiz } = phrasesIn(course.language);
  const ask = (sentence: string) => {
    addToDraft(course.id, sentence, "\n");
    close();
    focusComposer();
  };
  return (
    <div className="mt-6 flex flex-wrap gap-2">
      <Button small onClick={() => ask(explain(notion.title))}>
        Réexplique-la-moi
      </Button>
      <Button small onClick={() => ask(quiz(notion.title))}>
        Interroge-moi dessus
      </Button>
    </div>
  );
}

/** Celles d'avant et d'après, dans le parcours où elle a été apprise. */
function Neighbours({ notion }: { notion: Notion }) {
  const { course, instead } = usePanel();
  const { data } = useNotions();
  const { previous, next } = useMemo(() => {
    const at = (rank: number) => data?.find((one) => one.course === notion.course && one.rank === rank);
    return { previous: at(notion.rank - 1), next: at(notion.rank + 1) };
  }, [data, notion]);
  if (!previous && !next) return null;
  const style = "flex min-w-0 flex-1 items-center gap-2 rounded-[0.7rem] py-2.5 text-small text-soft transition-colors hover:text-ink";
  return (
    <nav aria-label="Notions voisines" className="mt-7 flex gap-4 border-t border-line pt-2">
      {previous && (
        <Link to={places.notion(course, previous.id)} replace state={instead} aria-label={`Notion précédente : ${previous.title}`} className={style}>
          <ArrowLeft size={16} className="shrink-0" aria-hidden />
          <span className="line-clamp-2 wrap-anywhere">
            <Title>{previous.title}</Title>
          </span>
        </Link>
      )}
      {next && (
        <Link to={places.notion(course, next.id)} replace state={instead} aria-label={`Notion suivante : ${next.title}`} className={`${style} justify-end text-right`}>
          <span className="line-clamp-2 wrap-anywhere">
            <Title>{next.title}</Title>
          </span>
          <ArrowRight size={16} className="shrink-0" aria-hidden />
        </Link>
      )}
    </nav>
  );
}
