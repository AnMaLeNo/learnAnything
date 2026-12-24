import { CircleAlert, Info } from "lucide-react";
import type { ReactNode } from "react";
import { cx } from "../lib/classes";
import { french } from "../lib/text";

type NoticeProps = { tone?: "bad" | "info"; actions?: ReactNode; className?: string; children: ReactNode };

/** Quelque chose à savoir, là où ça se passe, et ce qu'on peut y faire. */
export function Notice({ tone = "info", actions, className, children }: NoticeProps) {
  const Icon = tone === "bad" ? CircleAlert : Info;
  return (
    <div
      role={tone === "bad" ? "alert" : undefined}
      className={cx("flex items-start gap-2.5 rounded-2xl px-4 py-3 text-body", tone === "bad" ? "bg-bad-tint" : "bg-sunk/75", className)}
    >
      <Icon size={19} className={cx("mt-[0.14em] shrink-0", tone === "bad" ? "text-bad" : "text-soft")} aria-hidden />
      <div className="min-w-0 flex-1">
        <div className="wrap-anywhere">{typeof children === "string" ? french(children) : children}</div>
        {actions && <div className="mt-2.5 flex flex-wrap gap-2">{actions}</div>}
      </div>
    </div>
  );
}
