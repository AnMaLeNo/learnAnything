import { ArrowUp, LoaderCircle } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "../components/Button";
import { stopwatch } from "../lib/time";
import { LONGEST } from "./dictaphone";
import type { Dictation } from "./machine";

type DictationBarProps = {
  dictation: Dictation;
  /** Le niveau du son à cet instant, de 0 à 1. */
  level: () => number;
  /** Le tuteur peut recevoir un message. */
  canSend: boolean;
  onCancel: () => void;
  onFinish: (toSend: boolean) => void;
};

/** Ce qui prend la place de la saisie pendant qu'on dicte. */
export function DictationBar({ dictation, level, canSend, onCancel, onFinish }: DictationBarProps) {
  if (dictation.step === "transcribing") {
    return (
      <p role="status" className="flex min-h-11 items-center gap-3 px-2.5 text-soft">
        <LoaderCircle size={19} className="animate-spin text-green" aria-hidden />
        {dictation.toSend ? "On écrit ce que tu as dit, puis on l’envoie…" : "On écrit ce que tu as dit…"}
      </p>
    );
  }
  const isListening = dictation.step === "listening";
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
      <div role="status" className="flex h-11 min-w-44 flex-1 items-center gap-3 px-2.5">
        {isListening ? (
          <>
            <span className="sr-only">Le micro écoute.</span>
            <Elapsed since={dictation.since} />
            <Waves level={level} />
          </>
        ) : (
          <span className="text-soft">Autorise le micro…</span>
        )}
      </div>
      <div className="ml-auto flex items-center gap-1">
        <Button small look="quiet" onClick={onCancel}>
          Annuler
        </Button>
        {isListening && (
          <>
            <Button small onClick={() => onFinish(false)}>
              Terminer
            </Button>
            <Button small look="primary" icon={ArrowUp} disabled={!canSend} onClick={() => onFinish(true)} className="ml-1 max-[22rem]:[&_svg]:hidden">
              Envoyer
            </Button>
          </>
        )}
      </div>
    </div>
  );
}

/** Le temps écoulé ; dans la dernière minute, celui qui reste. */
function Elapsed({ since }: { since: number }) {
  const [seconds, setSeconds] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setSeconds((Date.now() - since) / 1000), 250);
    return () => clearInterval(timer);
  }, [since]);
  const left = LONGEST - seconds;
  if (left <= 60) return <span className="font-medium whitespace-nowrap text-amber tabular-nums">encore {stopwatch(Math.max(0, left))}</span>;
  return <span className="min-w-9 font-medium tabular-nums">{stopwatch(seconds)}</span>;
}

const BARS = Array.from({ length: 72 }, (_, i) => i);
const EVERY = 80;
/** Dans le silence, un point : on voit que le micro écoute, et qu'il n'entend rien. */
const height = (level: number) => `scaleY(${Math.max(0.12, level)})`;

/** La voix, telle que le micro la capte depuis quelques secondes : de quoi voir qu'il entend. */
function Waves({ level }: { level: () => number }) {
  const bars = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Douze fois par seconde, sans passer par React : la plus ancienne repart au bout, à la hauteur du moment.
    const timer = setInterval(() => {
      const oldest = bars.current!.firstElementChild as HTMLElement;
      oldest.style.transform = height(level());
      bars.current!.append(oldest);
    }, EVERY);
    return () => clearInterval(timer);
  }, [level]);
  return (
    <div ref={bars} aria-hidden className="flex h-7 min-w-0 flex-1 items-center justify-end gap-0.5 overflow-hidden mask-l-from-80%">
      {BARS.map((bar) => (
        <span key={bar} className="h-full w-0.75 shrink-0 rounded-full bg-green" style={{ transform: height(0) }} />
      ))}
    </div>
  );
}
