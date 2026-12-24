import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";
import { resetStanding } from "../api/standing";
import type { Course, Entry, Live, Me, Notion, Reason, Turn } from "../api/types";
import { App } from "../app/App";
import * as make from "./factory";
import { FakeLine } from "./line";

// L'application entière, à une adresse, devant un serveur en mémoire.

/** Une réponse en erreur, avec la phrase à montrer. */
export class No {
  readonly status: number;
  readonly reason: Reason;
  readonly message: string;
  constructor(status: number, reason: Reason, message: string) {
    this.status = status;
    this.reason = reason;
    this.message = message;
  }
}

/** Ce que répond le serveur à « POST /courses » ; une fonction reçoit le corps de la demande. */
type Routes = Record<string, unknown>;

type Visit = {
  at?: string;
  me?: Partial<Me>;
  courses?: Course[];
  notions?: Notion[];
  /** La discussion du parcours ouvert ; `null` : le flux s'ouvre et ne dit rien encore. */
  entries?: Entry[] | null;
  earlier?: boolean;
  turn?: Turn | null;
  routes?: Routes;
  /** Le serveur refuse tout ce que la page demande, avec cette phrase. */
  refusal?: No | null;
};

/** Le premier évènement d'un flux. */
export const opened = (entries: Entry[], change: Partial<Extract<Live, { type: "opened" }>> & { earlier?: boolean } = {}): Live => {
  const { earlier = false, ...rest } = change;
  return { type: "opened", page: { entries, earlier }, follows: false, turn: null, ...rest };
};

/** Ouvre l'application, ou la recharge. `asked` retient ce qu'elle a demandé, avec le corps ; `server` se règle en route. */
export async function visit({ at = "/", me, courses = [make.course("a")], notions = [], entries = [], earlier, turn = null, routes = {}, refusal = null }: Visit = {}) {
  cleanup();
  FakeLine.all.length = 0;
  resetStanding();
  const asked: { what: string; body: unknown }[] = [];
  const known: Routes = { "GET /me": make.me(me), "GET /courses": courses, "GET /notions": notions, ...routes };
  const server = { routes: known, version: "un", isDown: false, isSignedOut: false, refusal };

  vi.stubGlobal("fetch", async (path: string, { method = "GET", body, signal }: RequestInit = {}) => {
    if (server.isDown) throw new TypeError("Failed to fetch");
    // La porte répond avant le serveur : ni version, ni refus écrit.
    if (server.isSignedOut) return new Response(null, { status: 401 });
    const headers = { "x-version": server.version };
    const what = `${method} ${path.replace("/api", "")}`;
    const sent: unknown = typeof body === "string" ? JSON.parse(body) : body;
    asked.push({ what, body: sent });
    if (server.refusal) return refuse(server.refusal, headers);
    if (/\/live(\?|$)/.test(path) && !known[what]) return new Response(new FakeLine(path, signal).body, { headers });
    const answer = known[what];
    const reply: unknown = typeof answer === "function" ? await unlessDropped(answer(sent), signal) : answer;
    if (reply instanceof No) return refuse(reply, headers);
    if (reply === undefined) return new Response(null, { status: method === "GET" ? 404 : 204, headers });
    return Response.json(reply, { headers });
  });
  window.history.replaceState(null, "", at);
  render(<App />);
  const user = userEvent.setup({ delay: null });
  await waitFor(() => {
    if (!document.querySelector("main h1, main h2")) throw new Error("La page ne se montre pas encore.");
  });
  if (FakeLine.all.length > 0 && entries) await tell(opened(entries, { earlier, turn }));
  return { user, asked, server };
}

const refuse = ({ message, reason, status }: No, headers: HeadersInit) => Response.json({ message, reason }, { status, headers });

/** Une réponse, sauf si la page renonce à l'attendre. */
const unlessDropped = (reply: unknown, signal: AbortSignal | null | undefined): Promise<unknown> =>
  new Promise((resolve, reject) => {
    signal?.addEventListener("abort", () => reject(new DOMException("", "AbortError")));
    Promise.resolve(reply).then(resolve, reject);
  });

/** Le serveur dit quelque chose à la leçon ouverte. */
export const tell = (...events: Live[]) => act(async () => FakeLine.last.send(...events));
export const cut = () => act(async () => FakeLine.last.cut());

/** Laisse passer du temps, et ce qui en découle. À utiliser avec `vi.useFakeTimers`. */
export const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

export const address = () => decodeURIComponent(window.location.pathname);
/** Le geste « retour » ; jsdom ne le fait qu'un peu plus tard. */
export const back = () =>
  act(async () => {
    const gone = new Promise((resolve) => window.addEventListener("popstate", resolve, { once: true }));
    window.history.back();
    await gone;
  });

/** Le texte lu, sans les espaces insécables, qui ne se voient pas dans un essai. */
export const read = (element: Element) => element.textContent.replace(/[\u00a0\u202f]/g, " ").trim();

// --- La leçon ---------------------------------------------------------------------------------------------------

export const composer = () => screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Ta réponse" });
export const sendButton = () => screen.getByRole("button", { name: "Envoyer" });
/** Ce que la personne a dit, tel que la discussion le montre. */
export const said = () => [...screen.getByRole("region", { name: "La discussion" }).querySelectorAll("p[dir=auto].ml-auto")].map((bubble) => bubble.textContent);
