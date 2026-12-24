import { cx } from "../lib/classes";

type GaugeProps = {
  label: string;
  /** Ce qui est pris, de 0 à 1. */
  part: number;
  /** Le même, écrit. */
  text: string;
};

/** Où l'on en est d'une limite. */
export function Gauge({ label, part, text }: GaugeProps) {
  const isFull = part >= 1;
  return (
    <div>
      <p className="flex items-baseline justify-between gap-4">
        <span className="font-medium">{label}</span>
        <span className={cx("text-small tabular-nums", isFull ? "font-strong text-bad" : "text-soft")}>{text}</span>
      </p>
      <div role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(Math.min(1, part) * 100)} aria-valuetext={text} className="mt-2 h-2 overflow-hidden rounded-full bg-sunk">
        <div className={cx("h-full rounded-full", isFull ? "bg-bad" : "bg-green")} style={{ width: `${Math.min(1, part) * 100}%`, minWidth: part > 0 ? "0.5rem" : 0 }} />
      </div>
    </div>
  );
}
