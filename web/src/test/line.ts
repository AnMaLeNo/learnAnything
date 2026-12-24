import type { Live } from "../api/types";

const encoder = new TextEncoder();

/** Une ligne ouverte par la page sur le flux d'un parcours, tenue en main : on y fait passer des évènements, et on la coupe. */
export class FakeLine {
  static readonly all: FakeLine[] = [];
  readonly path: string;
  isClosed = false;
  private stream!: ReadableStreamDefaultController<Uint8Array>;
  readonly body: ReadableStream<Uint8Array>;

  constructor(path: string, signal: AbortSignal | null | undefined) {
    this.path = path;
    this.body = new ReadableStream<Uint8Array>({ start: (controller) => void (this.stream = controller) });
    signal?.addEventListener("abort", () => this.end(() => this.stream.error(new DOMException("", "AbortError"))));
    FakeLine.all.push(this);
  }

  static get last(): FakeLine {
    const last = FakeLine.all.at(-1);
    if (!last) throw new Error("La page n'a pas ouvert le flux.");
    return last;
  }

  /** Le dernier élément que la page a dit avoir ; `null` : rien. */
  get after(): number | null {
    const after = new URLSearchParams(this.path.split("?")[1]).get("after");
    return after === null ? null : Number(after);
  }

  send(...events: Live[]) {
    this.write(events.map((event) => `data: ${JSON.stringify(event)}\n\n`).join(""));
  }

  /** Un signe de vie, qui ne dit rien d'autre. */
  beat() {
    this.write(": \n\n");
  }

  write(text: string) {
    this.stream.enqueue(encoder.encode(text));
  }

  cut() {
    this.end(() => this.stream.error(new TypeError("network error")));
  }

  private end(finish: () => void) {
    if (this.isClosed) return;
    this.isClosed = true;
    finish();
  }
}
