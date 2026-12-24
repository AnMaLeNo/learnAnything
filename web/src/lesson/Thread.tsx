import { ArrowDown, RotateCw } from "lucide-react";
import { memo, type ReactElement, type ReactNode, type Ref, useEffect, useMemo, useState } from "react";
import { flushSync } from "react-dom";
import type { Course } from "../api/types";
import { Button } from "../components/Button";
import { Skeleton } from "../components/Loaded";
import { cx } from "../lib/classes";
import { isSameDay } from "../lib/time";
import type { Lexicon } from "../markdown/lexicon";
import { Day, LearnedMark, LearnerText, OutgoingNews, Thinking, TutorText, Unanswered } from "./Entries";
import { type Exchange, exchanges, type Item, OPENING, textKey } from "./exchanges";
import { asEntry } from "./outgoing";
import type { Lesson } from "./useLesson";
import { useThread } from "./useThread";
import { Welcome } from "./Welcome";

type ThreadProps = {
  course: Course;
  lesson: Lesson;
  lexicon: Lexicon;
  /** La personne a encore droit au tuteur ce mois-ci. */
  canAsk: boolean;
  /** C'est son premier parcours : avant le premier mot du tuteur, on lui dit comment ça marche. */
  isFirst: boolean;
  /** Remet dans la saisie un message qui n'est pas parti. */
  onTakeBack: () => void;
};

/** La discussion : des échanges, dont le dernier a toujours la place de se lire du début. */
export function Thread({ course, lesson, lexicon, canAsk, isFirst, onTakeBack }: ThreadProps) {
  const { discussion, outgoing } = lesson;
  const { isKnown, entries, earlier, turn } = discussion;

  // Le message en route s'affiche tout de suite. Rapporté par le flux, il a la même clé : la bulle reste la même.
  const shown = useMemo(() => (outgoing ? [...entries, asEntry(outgoing)] : entries), [entries, outgoing]);
  const all = useMemo((): Exchange[] => {
    const known = exchanges(shown, earlier);
    return known.length > 0 ? known : [{ key: OPENING, items: [] }];
  }, [shown, earlier]);
  const last = all.at(-1)!;
  const { view, content, end, isFar, onScroll, keepPlace, goToEnd } = useThread(last.key, outgoing?.key === last.key);

  const [isStuck, setStuck] = useState(false);
  async function loadEarlier() {
    try {
      const add = await lesson.fetchEarlier();
      setStuck(false);
      // On a pu quitter la leçon entre-temps.
      if (add && view.current) keepPlace(() => flushSync(add));
    } catch {
      setStuck(true);
    }
  }
  /** Un peu avant qu'on arrive en haut. */
  const loadIfNear = () => {
    const { scrollTop, clientHeight } = view.current!;
    if (earlier && !isStuck && scrollTop <= clientHeight * 1.5) void loadEarlier();
  };
  // Quand ce qu'on a ne remplit pas l'écran, rien ne défile : la suite vient sans attendre un geste.
  useEffect(loadIfNear);

  /** Ce qui se passe à la fin de la discussion, et que le serveur n'a pas encore écrit. */
  function live(): ReactElement[] {
    const key = textKey(last.items);
    if (turn) {
      const previous = shown.at(-1);
      const isNewDay = previous ? !isSameDay(previous.at, turn.since) : !earlier;
      return [
        ...(isNewDay ? [<Day key={`jour-${key}`} at={turn.since} />] : []),
        turn.text ? <TutorText key={key} isWriting text={turn.text} language={course.language} lexicon={lexicon} /> : <Thinking key="attente" />,
      ];
    }
    if (outgoing) return outgoing.state === "failed" ? [] : [<Thinking key="attente" />];
    // Un arrêt brutal du serveur emporte une réponse sans laisser d'échec derrière lui.
    const isUnanswered = isKnown && (entries.length === 0 || entries.at(-1)!.kind === "learner");
    return isUnanswered ? [<Unanswered key="sans-reponse" course={course.id} text="Le tuteur n’a pas répondu." canRetry={canAsk} />] : [];
  }

  return (
    <div className="relative min-h-0 flex-1">
      {/* Au clavier aussi, elle se fait défiler. */}
      <section
        ref={view}
        aria-label="La discussion"
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex
        tabIndex={0}
        onScroll={() => {
          onScroll();
          loadIfNear();
        }}
        className="@container-size relative h-full overflow-x-hidden overflow-y-auto overscroll-contain -outline-offset-2 [overflow-anchor:none] quiet-scroll"
      >
        <div ref={content} className="page-inset mx-auto max-w-[44rem]">
          {earlier && <Earlier isStuck={isStuck} onRetry={() => void loadEarlier()} />}
          {all.map((exchange, i) => (
            <ExchangeView
              key={exchange.key}
              exchange={exchange}
              course={course}
              lexicon={lexicon}
              hasWelcome={i === 0 && isFirst && isKnown && !earlier}
              isLast={exchange === last}
              canRetry={exchange === last && canAsk && !turn && !outgoing}
              end={end}
              live={exchange === last ? live() : null}
              news={exchange === last && outgoing && <OutgoingNews outgoing={outgoing} onResend={lesson.resend} onTakeBack={onTakeBack} />}
            />
          ))}
        </div>
      </section>
      {/* Le texte s'efface avant la saisie, au lieu d'être coupé net. */}
      <div aria-hidden className="pointer-events-none absolute inset-x-0 bottom-0 h-5 bg-linear-to-t from-paper" />
      {!isKnown && <Skeleton className="page-inset absolute inset-x-0 top-8 mx-auto max-w-[44rem]" />}
      {isFar && (
        <button
          type="button"
          aria-label="Aller à la fin"
          title="Aller à la fin"
          onClick={goToEnd}
          className="absolute bottom-3 left-1/2 grid size-11 -translate-x-1/2 animate-appear place-items-center rounded-full border border-line bg-paper text-soft shadow-float transition-colors hover:text-ink"
        >
          <ArrowDown size={20} aria-hidden />
        </button>
      )}
    </div>
  );
}

type ExchangeViewProps = {
  exchange: Exchange;
  course: Course;
  lexicon: Lexicon;
  hasWelcome: boolean;
  /** Le dernier échange porte la fin de la discussion, et ce qui s'y passe. */
  isLast: boolean;
  end: Ref<HTMLDivElement>;
  live: ReactElement[] | null;
  /** Une réponse échouée peut être relancée. */
  canRetry: boolean;
  /** Ce qu'il en est du message que la personne vient d'envoyer. */
  news: ReactNode;
};

/**
 * Un échange. Le dernier a au moins la hauteur de l'écran : ce que la personne vient de dire peut monter tout en haut, et la
 * réponse s'écrit dessous sans que rien ne bouge. Si elle a parlé longtemps, la réponse garde pour elle 60 % de l'écran.
 */
const ExchangeView = memo(function ExchangeView({ exchange: { items }, course, lexicon, hasWelcome, isLast, end, live, canRetry, news }: ExchangeViewProps) {
  const [first] = items;
  const said = first?.entry.kind === "learner" ? first.entry : null;
  const answers = said ? items.slice(1) : items;
  const rows = [...answers.flatMap(({ key, entry, isNewDay }) => [isNewDay && <Day key={`jour-${key}`} at={entry.at} />, row({ key, entry })]), ...(live ?? [])].filter(Boolean);

  /** Le texte que le tuteur écrit devient celui qu'il a écrit : même place, même clé, rien ne se redessine. */
  function row({ key, entry }: Pick<Item, "key" | "entry">): ReactElement | null {
    switch (entry.kind) {
      case "tutor":
        return <TutorText key={key} text={entry.text} language={course.language} lexicon={lexicon} />;
      case "learned":
      case "corrected":
        return <LearnedMark key={key} title={entry.title} notion={entry.notion} isCorrected={entry.kind === "corrected"} />;
      case "failure":
        return <Unanswered key={key} course={course.id} text={entry.text} retryAt={entry.retryAt} canRetry={canRetry} />;
      case "learner":
        return null;
    }
  }

  return (
    // La marge du bas garde hors de l'écran le bord de ce qui finit l'échange, quand le suivant monte tout en haut.
    <div className={cx("pt-5 pb-1", isLast && "min-h-[100cqh]")}>
      {hasWelcome && <Welcome />}
      {said && (
        <div className="grid gap-4">
          {first?.isNewDay && <Day at={said.at} />}
          <LearnerText text={said.text} language={course.language} />
          {news}
        </div>
      )}
      <div data-answer className={cx("flex flex-col gap-[1.15rem]", rows.length > 0 && (said !== null || hasWelcome) && "pt-6", isLast && "min-h-[60cqh] pb-4")}>
        {rows}
        {isLast && <div ref={end} />}
      </div>
    </div>
  );
});

/** Au-dessus de ce qu'on a : la suite arrive, ou n'est pas venue. */
const Earlier = ({ isStuck, onRetry }: { isStuck: boolean; onRetry: () => void }) => (
  <div className="flex h-20 items-center justify-center gap-3 text-small text-soft">
    {isStuck ? (
      <>
        Le début ne vient pas.
        <Button small icon={RotateCw} onClick={onRetry}>
          Réessayer
        </Button>
      </>
    ) : (
      <span className="animate-late">On remonte plus haut…</span>
    )}
  </div>
);
