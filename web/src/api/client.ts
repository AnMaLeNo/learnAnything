import { heed, shutsOut } from "./standing";
import type { Admin, Course, CourseForm, Explanation, Limits, Me, Message, Notion, OwnLimits, Page, Reason, Refusal, Transcript } from "./types";

/** Une erreur dont la phrase se montre telle quelle. */
class ApiError extends Error {
  /** Pourquoi le serveur refuse ; `null` s'il n'a pas répondu. */
  readonly reason: Reason | null;

  constructor(message: string, reason: Reason | null) {
    super(message);
    this.reason = reason;
  }
}

const unreachable = () => new ApiError("Le serveur ne répond pas.", null);

const RETRYABLE = new Set<Reason | null>([null, "unavailable", "internal"]);

export const reasonOf = (error: Error): Reason | null => (error instanceof ApiError ? error.reason : null);

/** Redemander n'y changerait rien. */
export const isFinal = (error: Error): boolean => !RETRYABLE.has(reasonOf(error));

/** Le serveur n'écoute plus cette page, quoi qu'elle demande. */
export const isShutOut = (error: Error): boolean => shutsOut(reasonOf(error));

/** Pourquoi un geste n'a pas abouti. Ce qui vaut pour toute la page y est déjà dit en entier : là où l'on a appuyé, un mot suffit. */
export function brief(error: Error): string {
  switch (reasonOf(error)) {
    case "signed-out":
      return "Ta connexion a expiré.";
    case "foreign":
      return "Le serveur a refusé.";
    default:
      return error.message;
  }
}

/** Sans réponse au bout de ce temps, il n'y en aura pas : un téléphone qui change de réseau laisse des demandes en l'air. */
const PATIENCE = 20_000;
/** Une voix prend plus de temps : le serveur, lui, laisse 90 secondes à Gemini. */
const PATIENCE_FOR_VOICE = 120_000;

type Request = { method?: "GET" | "POST" | "PUT" | "DELETE"; body?: unknown; headers?: HeadersInit; signal?: AbortSignal; patience?: number };

/** Une réponse du serveur, ou l'erreur à montrer. */
async function ask(path: string, { method = "GET", body, headers, signal, patience = PATIENCE }: Request): Promise<Response> {
  const json = body === undefined || body instanceof Blob ? { body } : { headers: { "content-type": "application/json" }, body: JSON.stringify(body) };
  const limit = new AbortController();
  const timer = setTimeout(() => limit.abort(), patience);
  signal?.addEventListener("abort", () => limit.abort());
  let response: Response;
  try {
    response = await fetch(`/api${path}`, { method, headers, signal: limit.signal, ...json });
  } catch (error) {
    if (signal?.aborted) throw error;
    throw unreachable();
  } finally {
    clearTimeout(timer);
  }
  const refusal = response.ok ? null : await refusalIn(response);
  heed(response, refusal);
  if (response.ok) return response;
  throw refusal ? new ApiError(refusal.message, refusal.reason) : unreachable();
}

/** Pourquoi le serveur refuse. Rien : un relais a répondu à sa place, le temps d'une mise à jour par exemple. */
async function refusalIn(response: Response): Promise<Refusal | null> {
  // Un 401 peut venir de la porte, avant le serveur : elle n'écrit pas de refus.
  if (response.status === 401) return { message: "Ta connexion a expiré. Ce que tu as écrit est gardé.", reason: "signed-out" };
  const { message, reason } = ((await response.json().catch(() => null)) ?? {}) as Partial<Refusal>;
  return message && reason ? { message, reason } : null;
}

async function call<Reply>(path: string, request: Request = {}): Promise<Reply> {
  const response = await ask(path, request);
  try {
    return (await response.json()) as Reply;
  } catch {
    throw unreachable();
  }
}

/** Un ordre dont la réponse est vide. */
const order = async (path: string, request: Request): Promise<void> => void (await ask(path, request));

const course = (id: string) => `/courses/${encodeURIComponent(id)}`;

export const api = {
  me: (signal?: AbortSignal) => call<Me>("/me", { signal }),

  courses: (signal?: AbortSignal) => call<Course[]>("/courses", { signal }),
  createCourse: (form: CourseForm) => call<Course>("/courses", { method: "POST", body: form }),
  saveCourse: (id: string, form: CourseForm) => call<Course>(course(id), { method: "PUT", body: form }),
  removeCourse: (id: string) => order(course(id), { method: "DELETE" }),

  /** Le flux d'un parcours, depuis cet élément s'il est donné. */
  async live(id: string, after: number | null, signal: AbortSignal): Promise<ReadableStream<Uint8Array<ArrayBuffer>>> {
    const response = await ask(`${course(id)}/live${after === null ? "" : `?after=${after}`}`, { signal });
    if (!response.body) throw unreachable();
    return response.body;
  },
  entries: (id: string, before: number) => call<Page>(`${course(id)}/entries?before=${before}`),
  send: (id: string, message: Message) => order(`${course(id)}/messages`, { method: "POST", body: message }),
  retry: (id: string) => order(`${course(id)}/retry`, { method: "POST" }),
  /** `seconds` : la durée mesurée par la page. */
  dictate: (id: string, voice: Blob, seconds: number) =>
    call<Transcript>(`${course(id)}/dictations`, {
      method: "POST",
      body: voice,
      headers: { "content-type": voice.type, "x-duration": seconds.toFixed(1) },
      patience: PATIENCE_FOR_VOICE,
    }),

  notions: (signal?: AbortSignal) => call<Notion[]>("/notions", { signal }),
  explanation: (id: number, signal?: AbortSignal) => call<Explanation>(`/notions/${id}`, { signal }),

  /** Pour ce mois-là, ou le mois en cours. */
  admin: (month: string | null, signal?: AbortSignal) => call<Admin>(`/admin${month ? `?month=${month}` : ""}`, { signal }),
  setLimits: (limits: Limits) => order("/admin/limits", { method: "PUT", body: limits }),
  setOwnLimits: (person: number, limits: OwnLimits) => order(`/admin/people/${person}/limits`, { method: "PUT", body: limits }),
};
