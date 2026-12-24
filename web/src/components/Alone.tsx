import type { ReactNode } from "react";
import { Mark } from "./Mark";

/** Une page qui n'a qu'une chose à dire, et un geste à proposer. */
export const Alone = ({ title, children }: { title: string; children: ReactNode }) => (
  <main className="grid min-h-dvh content-center justify-items-center gap-5 px-6 py-10 text-center">
    <Mark className="size-10 text-green" />
    <h1 className="max-w-md font-book text-heading text-balance wrap-anywhere">{title}</h1>
    {children}
  </main>
);
