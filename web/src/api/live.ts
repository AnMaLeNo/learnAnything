import { api, isShutOut, reasonOf } from "./client";
import type { Live } from "./types";

/** Le serveur donne signe de vie toutes les cinq secondes : à ce silence-là, la ligne est morte, même si rien ne le dit. */
const SILENCE = 12_000;
/** De retour sur la page, un seul signe manqué suffit pour ne pas attendre. */
const ONE_MISSED = 6000;
const FIRST_PAUSE = 500;
const LONGEST_PAUSE = 15_000;

/** `missing` : ce parcours n'existe pas, ou plus. `refused` : le serveur n'écoute plus cette page, qui le dit par ailleurs. */
export type Line = "open" | "lost" | "missing" | "refused";

type Follower = {
  /** Le dernier élément que la page a, au moment de se brancher ; `null` : rien encore. */
  after: () => number | null;
  onEvent: (event: Live) => void;
  onLine: (line: Line) => void;
};

/**
 * Suit un parcours, et se rebranche de lui-même : sur une coupure, quand la ligne se tait, quand on revient sur la page (un
 * téléphone endormi garde l'air d'être branché), et quand le réseau revient. Rend de quoi s'arrêter.
 */
export function followCourse(course: string, { after, onEvent, onLine }: Follower): () => void {
  let connection = new AbortController();
  /** Branché, ou en train de se brancher ; faux pendant la pause avant l'essai suivant. */
  let isTrying = false;
  let heard = 0;
  let failures = 0;
  let pause: ReturnType<typeof setTimeout> | undefined;

  async function connect() {
    clearTimeout(pause);
    connection.abort();
    connection = new AbortController();
    const { signal } = connection;
    isTrying = true;
    heard = Date.now();
    try {
      const stream = await api.live(course, after(), signal);
      for await (const message of messages(stream, () => (heard = Date.now()))) {
        if (signal.aborted) return;
        const event = JSON.parse(message) as Live;
        if (event.type === "opened") {
          failures = 0;
          onLine("open");
        }
        onEvent(event);
      }
    } catch (problem) {
      if (signal.aborted) return;
      const error = problem as Error;
      if (reasonOf(error) === "not-found") {
        stop();
        onLine("missing");
        return;
      }
      if (isShutOut(error)) {
        // Inutile d'insister ; mais la personne a pu y remédier dans un autre onglet, et revenir.
        isTrying = false;
        onLine("refused");
        return;
      }
    }
    if (signal.aborted) return;
    isTrying = false;
    onLine("lost");
    pause = setTimeout(() => void connect(), Math.min(FIRST_PAUSE * 2 ** failures, LONGEST_PAUSE));
    failures += 1;
  }

  function reconnectIfSilentFor(longest: number) {
    if (Date.now() - heard < longest) return;
    onLine("lost");
    void connect();
  }
  const watchdog = setInterval(() => isTrying && reconnectIfSilentFor(SILENCE), 1000);
  const onReturn = () => {
    if (document.visibilityState !== "visible") return;
    if (isTrying) reconnectIfSilentFor(ONE_MISSED);
    else void connect();
  };
  /** Une coupure plus courte qu'un signe de vie ne se voit pas ici, mais elle a emporté ce qui était en chemin : `opened` le dira. */
  const onNetwork = () => {
    onLine("lost");
    void connect();
  };
  document.addEventListener("visibilitychange", onReturn);
  // Le navigateur a pu garder la page telle quelle, flux coupé, pendant qu'on était sur une autre.
  window.addEventListener("pageshow", onReturn);
  window.addEventListener("online", onNetwork);
  void connect();

  function stop() {
    clearTimeout(pause);
    clearInterval(watchdog);
    document.removeEventListener("visibilitychange", onReturn);
    window.removeEventListener("pageshow", onReturn);
    window.removeEventListener("online", onNetwork);
    connection.abort();
  }
  return stop;
}

/** Les messages d'un flux `text/event-stream`. `onSign` : quelque chose est arrivé, ne serait-ce qu'un signe de vie. */
async function* messages(stream: ReadableStream<Uint8Array<ArrayBuffer>>, onSign: () => void): AsyncGenerator<string> {
  const reader = stream.getReader();
  const decoder = new TextDecoder();
  let rest = "";
  for (;;) {
    // oxlint-disable-next-line no-await-in-loop
    const { value, done } = await reader.read();
    if (done) return;
    onSign();
    rest += decoder.decode(value, { stream: true });
    const blocks = rest.split(/\r?\n\r?\n/);
    rest = blocks.pop()!;
    for (const block of blocks) {
      const data = block.split(/\r?\n/).filter((line) => line.startsWith("data:"));
      if (data.length > 0) yield data.map((line) => line.slice(5)).join("\n");
    }
  }
}
