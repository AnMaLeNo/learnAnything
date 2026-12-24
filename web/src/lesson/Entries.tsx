import { useMutation } from "@tanstack/react-query";
import { Check, PenLine, RotateCw } from "lucide-react";
import { useDeferredValue } from "react";
import { Link } from "react-router";
import { api, brief } from "../api/client";
import { useCourseNotions } from "../api/queries";
import type { Language } from "../api/types";
import { places } from "../app/places";
import { Button } from "../components/Button";
import { Notice } from "../components/Notice";
import { cx } from "../lib/classes";
import { useNow } from "../lib/now";
import { french } from "../lib/text";
import { around, dayTitle } from "../lib/time";
import type { Lexicon } from "../markdown/lexicon";
import { Markdown } from "../markdown/Markdown";
import { partsOf, tidy } from "../markdown/reading";
import { settle } from "../markdown/settle";
import { Title } from "../markdown/Title";
import { usePanel } from "../path/usePanel";
import type { Outgoing } from "./outgoing";

/** Le jour, quand il change. */
export function Day({ at }: { at: number }) {
  const now = useNow();
  return <p className="text-center text-tiny text-soft">{dayTitle(at, now)}</p>;
}

/** Ce que la personne a écrit. */
export const LearnerText = ({ text, language }: { text: string; language: Language }) => (
  <p dir="auto" lang={language} className="ml-auto w-fit max-w-[85%] rounded-[1.15rem] rounded-br-[0.35rem] bg-sunk px-4 py-2.5 whitespace-pre-wrap wrap-anywhere">
    {text}
  </p>
);

type OutgoingNewsProps = {
  outgoing: Outgoing;
  onResend: () => void;
  /** Remet le texte dans la saisie. */
  onTakeBack: () => void;
};

/** Un message qui n'est pas parti n'est pas perdu. */
export function OutgoingNews({ outgoing, onResend, onTakeBack }: OutgoingNewsProps) {
  if (outgoing.state !== "failed") return null;
  return (
    <div role="alert" className="flex flex-wrap items-center justify-end gap-x-3 gap-y-2 text-small">
      <span className="text-bad">{french(outgoing.why)}</span>
      <span className="flex gap-2">
        <Button small onClick={onTakeBack}>
          Modifier
        </Button>
        <Button small icon={RotateCw} onClick={onResend}>
          Réessayer
        </Button>
      </span>
    </div>
  );
}

type TutorTextProps = {
  text: string;
  /** Il est encore en train de l'écrire. */
  isWriting?: boolean;
  language: Language;
  lexicon: Lexicon;
};

/** Ce que le tuteur a écrit, ou écrit : du texte, coupé par les notions qu'il y déclare apprises. */
export function TutorText({ text, isWriting, language, lexicon }: TutorTextProps) {
  // Il écrit plus vite qu'un téléphone ne met en page : on saute alors des étapes, sans bloquer le doigt.
  const shown = useDeferredValue(isWriting ? settle(text) : text);
  return partsOf(shown).map((part) =>
    part.kind === "text" ? <Markdown key={part.key} text={part.text} language={language} lexicon={lexicon} /> : <DeclaredMark key={part.key} title={part.title} />,
  );
}

/** Une notion que le tuteur déclare apprise dans son message. Sa fiche est celle qui porte ce titre, un instant plus tard. */
function DeclaredMark({ title }: { title: string }) {
  const notion = useCourseNotions(usePanel().course)?.findLast((one) => tidy(one.title) === title);
  return <LearnedMark title={title} notion={notion?.id ?? null} />;
}

type LearnedMarkProps = {
  title: string;
  /** Sa fiche ; `null` tant qu'elle n'en a pas. */
  notion: number | null;
  /** Elle l'était déjà : son explication a été refaite. */
  isCorrected?: boolean;
};

/** Une notion vient d'être apprise : sa pastille ouvre sa fiche. */
export function LearnedMark({ title, notion, isCorrected }: LearnedMarkProps) {
  const { course, further } = usePanel();
  const Icon = isCorrected ? PenLine : Check;
  const name = `${isCorrected ? "Explication refaite" : "Notion apprise"} : ${title}`;
  const look = "flex w-fit max-w-full items-center gap-2 rounded-[1.1rem] bg-green-tint py-1.5 pr-4 pl-3 text-small font-strong text-green pointer-coarse:min-h-11";
  const content = (
    <>
      <Icon size={17} strokeWidth={2.4} className="shrink-0" aria-hidden />
      <span className="wrap-anywhere">
        <Title>{title}</Title>
        {isCorrected && <span className="font-normal"> · explication refaite</span>}
      </span>
    </>
  );
  if (notion === null) {
    return (
      <p aria-label={name} className={look}>
        {content}
      </p>
    );
  }
  return (
    <Link to={places.notion(course, notion)} state={further} aria-label={name} className={cx(look, "transition-colors hover:bg-green hover:text-on-green")}>
      {content}
    </Link>
  );
}

/** Le tuteur se met à répondre. Une attente d'un instant ne se dit pas. */
export const Thinking = () => (
  <p className="flex animate-late items-center gap-2.5 text-soft">
    Le tuteur réfléchit
    <span aria-hidden className="flex gap-1">
      {[0, 0.2, 0.4].map((delay) => (
        <span key={delay} className="size-1.5 animate-wait rounded-full bg-current" style={{ animationDelay: `${delay}s` }} />
      ))}
    </span>
  </p>
);

type UnansweredProps = {
  course: string;
  /** Ce qui s'est passé. */
  text: string;
  retryAt?: number | null;
  /** On peut relancer d'ici : c'est la fin de la discussion, et la personne a encore droit au tuteur. */
  canRetry: boolean;
};

/** Le tuteur n'a pas répondu. */
export function Unanswered({ course, text, retryAt, canRetry }: UnansweredProps) {
  const now = useNow();
  const retry = useMutation({ mutationFn: () => api.retry(course) });
  return (
    <Notice
      tone="bad"
      actions={
        canRetry && (
          <Button small icon={RotateCw} busy={retry.isPending || retry.isSuccess} onClick={() => retry.mutate()}>
            Réessayer
          </Button>
        )
      }
    >
      {french(text)}
      {/* Passée, l'heure ne dirait plus rien de vrai. */}
      {retryAt && retryAt > now && ` Il revient ${around(retryAt, now)}.`}
      {retry.error && <p className="mt-1 text-bad">{french(brief(retry.error))}</p>}
    </Notice>
  );
}
