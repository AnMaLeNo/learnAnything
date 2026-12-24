import { ArrowUp, Mic, MicOff, RotateCw, X } from "lucide-react";
import { memo, type ReactNode, useEffect, useRef } from "react";
import { useMe } from "../api/queries";
import type { Course, DictationAllowance, Me } from "../api/types";
import { useOccupied } from "../app/upToDate";
import { Button, IconButton } from "../components/Button";
import { Notice } from "../components/Notice";
import { DictationBar } from "../dictation/DictationBar";
import { canRecord } from "../dictation/microphone";
import { useDictation } from "../dictation/useDictation";
import { cx } from "../lib/classes";
import { useNow } from "../lib/now";
import { hasRealKeyboard } from "../lib/screen";
import { around, calendarDay, stopwatch } from "../lib/time";
import { readDraft, useDraft, writeDraft } from "./drafts";

const FIELD = "saisie";

/** Amène le clavier à la fin de ce qui est écrit ; sur un téléphone, il cacherait la leçon. */
export function focusComposer() {
  const field = document.getElementById(FIELD);
  if (!(field instanceof HTMLTextAreaElement) || !hasRealKeyboard()) return;
  field.focus();
  field.setSelectionRange(field.value.length, field.value.length);
}

type ComposerProps = {
  course: Course;
  /** Le tuteur peut recevoir un message : il ne répond pas déjà, et rien n'est en route. */
  canSend: boolean;
  onSend: (text: string) => void;
  /** Au-dessus de la saisie, tant que rien n'y est écrit. */
  starters: ReactNode;
};

/** Ce que la personne écrit, ou dicte, au tuteur. */
export const Composer = memo(function Composer({ course, canSend, onSend, starters }: ComposerProps) {
  const { data: me } = useMe();
  const draft = useDraft(course.id);

  function send() {
    const text = readDraft(course.id).trim();
    if (!text || !canSend) return;
    onSend(text);
    writeDraft(course.id, "");
    // Le clavier d'un téléphone se range : la réponse a besoin de la place. Avec une souris, on reste où l'on écrit.
    if (hasRealKeyboard()) focusComposer();
    else document.getElementById(FIELD)?.blur();
  }
  const { dictation, dictaphone } = useDictation(course.id, send);
  const { step } = dictation;
  const isDictating = step !== "idle" && step !== "failed";
  useOccupied(step !== "idle");
  // La saisie revient avec ce qui a été dit : on le relit, et on le corrige au clavier.
  const wasDictating = useRef(false);
  useEffect(() => {
    if (wasDictating.current && !isDictating) focusComposer();
    wasDictating.current = isDictating;
  }, [isDictating]);

  if (me?.tutor.exhausted) return <Exhausted me={me} />;
  return (
    <>
      {!draft && !isDictating && starters}
      {step === "failed" && (
        <Notice
          tone="bad"
          className="mb-2.5"
          actions={
            <>
              <Button small icon={RotateCw} onClick={() => void dictaphone.retry()}>
                Réessayer
              </Button>
              <Button small look="danger" onClick={dictaphone.discard}>
                Jeter
              </Button>
            </>
          }
        >
          {`${dictation.why} Ta voix est gardée (${stopwatch(dictation.recording.seconds)}).`}
        </Notice>
      )}
      {step === "idle" && dictation.note && (
        <div role="status" className="mb-2 flex items-start gap-2 pl-4 text-small text-soft">
          <p className="flex-1 py-1.5">{dictation.note}</p>
          <IconButton label="Fermer ce message" icon={X} size={17} onClick={dictaphone.discard} />
        </div>
      )}
      <div className="rounded-[1.375rem] border-[1.5px] border-edge/60 bg-paper p-1.5 shadow-[0_1px_0_var(--shade)] transition-colors has-[textarea:focus]:border-green">
        {isDictating ? (
          <DictationBar dictation={dictation} level={dictaphone.level} canSend={canSend} onCancel={dictaphone.cancel} onFinish={(toSend) => void dictaphone.finish(toSend)} />
        ) : (
          <div className="flex items-end gap-1">
            <Field course={course} draft={draft} />
            {me && canRecord() && <Microphone dictation={me.dictation} isBusy={step === "failed"} onStart={() => void dictaphone.start()} />}
            <button
              type="button"
              aria-label="Envoyer"
              title={canSend ? "Envoyer" : "Le tuteur répond : tu pourras envoyer après"}
              disabled={!canSend || !draft.trim()}
              onClick={send}
              className="grid size-10 shrink-0 place-items-center rounded-full bg-green text-on-green transition-opacity hover:opacity-90 disabled:opacity-35 pointer-coarse:size-11"
            >
              <ArrowUp size={21} aria-hidden />
            </button>
          </div>
        )}
      </div>
      {/* Après un échec, c'est la phrase du serveur qui dit ce qu'il en est. */}
      {me && canRecord() && step !== "failed" && <DictationNews dictation={me.dictation} renewsOn={me.renewsOn} />}
    </>
  );
});

/**
 * La saisie grandit avec le texte, jusqu'à 40 % de la hauteur. Une copie invisible du texte, dans la même case, lui donne sa
 * hauteur : la mesurer en la repliant ferait perdre sa place à la discussion, dans Safari. Entrée va à la ligne, rien de plus :
 * seul le bouton envoie.
 */
function Field({ course, draft }: { course: Course; draft: string }) {
  const text = "col-start-1 row-start-1 min-w-0 px-2.5 py-2 text-body wrap-anywhere whitespace-pre-wrap pointer-coarse:py-2.5 pointer-coarse:text-[1rem]";
  return (
    <div className="grid min-w-0 flex-1">
      <textarea
        id={FIELD}
        aria-label="Ta réponse"
        placeholder="Ta réponse…"
        dir="auto"
        lang={course.language}
        rows={1}
        enterKeyHint="enter"
        autoComplete="off"
        value={draft}
        onChange={(event) => writeDraft(course.id, event.target.value)}
        className={cx(text, "resize-none overflow-y-auto bg-transparent outline-none quiet-scroll")}
      />
      {/* L'espace garde sa hauteur à une dernière ligne encore vide. */}
      <div aria-hidden className={cx(text, "invisible max-h-[calc(var(--height)*0.4)] overflow-hidden")}>
        {draft}{" "}
      </div>
    </div>
  );
}

type MicrophoneProps = {
  dictation: DictationAllowance;
  /** Une voix attend d'être transcrite, ou jetée. */
  isBusy: boolean;
  onStart: () => void;
};

function Microphone({ dictation: { state }, isBusy, onStart }: MicrophoneProps) {
  if (state === "off") return null;
  const Icon = state === "ready" ? Mic : MicOff;
  return (
    <button
      type="button"
      aria-label={state === "ready" ? "Dicter" : "Dictée indisponible"}
      title={state === "ready" ? "Dicter" : undefined}
      disabled={state !== "ready" || isBusy}
      onClick={onStart}
      className="grid size-10 shrink-0 place-items-center rounded-full text-soft transition-colors hover:bg-sunk hover:text-ink disabled:bg-transparent disabled:opacity-50 pointer-coarse:size-11"
    >
      <Icon size={21} aria-hidden />
    </button>
  );
}

/** Le micro qui ne marche pas le dit avant qu'on parle. */
function DictationNews({ dictation: { state, backAt }, renewsOn }: { dictation: DictationAllowance; renewsOn: string }) {
  const now = useNow();
  const news =
    state === "exhausted" ? `Tu as dicté toutes tes minutes du mois. Le micro revient ${calendarDay(renewsOn)}.` : state === "paused" ? `La dictée revient ${backAt ? around(backAt, now) : "bientôt"}.` : null;
  return news && <p className="mt-1.5 px-4 text-tiny text-soft">{news}</p>;
}

const Exhausted = ({ me }: { me: Me }) => (
  <Notice>Tu as utilisé tout ton tuteur de ce mois-ci. Il revient {calendarDay(me.renewsOn)}&nbsp;; d’ici là, tu peux tout relire.</Notice>
);
