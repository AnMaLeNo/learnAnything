import { api, brief } from "../api/client";
import { addToDraft } from "../lesson/drafts";
import { advance, type Dictation, type DictationEvent, IDLE } from "./machine";
import { type Microphone, openMicrophone } from "./microphone";

/** Un micro oublié s'arrête de lui-même. */
export const LONGEST = 10 * 60;

/** Pourquoi le micro ne s'est pas ouvert, et ce qu'on peut y faire. */
function whyDenied({ name }: Error): string {
  switch (name) {
    case "NotAllowedError":
      return "Le micro est bloqué pour ce site. Appuie sur l’icône à côté de l’adresse de la page, autorise le micro, puis réessaie.";
    case "NotFoundError":
      return "Aucun micro n’est branché à cet appareil.";
    case "NotReadableError":
      return "Le micro est pris par une autre application. Ferme-la, puis réessaie.";
    default:
      return "Le micro ne s’ouvre pas dans ce navigateur.";
  }
}

/** Ce que fait la leçon, quand elle est à l'écran. */
type Page = {
  /** Envoie le brouillon : la dictée a été finie par « Envoyer ». */
  onSend: () => void;
  /** Une dictée a abouti, ou non : ses minutes sont comptées, et le micro ne marche peut-être plus. */
  onSettled: () => void;
};

/**
 * Le micro d'un parcours : il écoute, fait transcrire, et pose le texte à la suite du brouillon. Il vit hors de la leçon :
 * la quitter arrête d'écouter, mais ce qui a été dit arrive quand même dans le brouillon.
 */
class Dictaphone {
  readonly #course: string;
  readonly #listeners = new Set<() => void>();
  #state: Dictation = IDLE;
  #microphone: Microphone | null = null;
  #limit: ReturnType<typeof setTimeout> | undefined;
  #page: Page | null = null;

  constructor(course: string) {
    this.#course = course;
  }

  readonly subscribe = (notify: () => void) => {
    this.#listeners.add(notify);
    return () => void this.#listeners.delete(notify);
  };
  readonly read = () => this.#state;
  /** La leçon arrive à l'écran ; rend de quoi la quitter. Le micro n'écoute pas une page qui ne le montre plus. */
  readonly attach = (page: Page) => {
    this.#page = page;
    return () => {
      this.#page = null;
      void this.finish(false);
    };
  };
  readonly level = () => this.#microphone?.level() ?? 0;

  readonly start = async () => {
    if (this.#state.step !== "idle") return;
    this.#advance({ type: "asked" });
    try {
      const microphone = await openMicrophone(() => this.finish(false));
      // On a pu annuler pendant que le navigateur demandait.
      if (this.read().step !== "asking") return microphone.drop();
      this.#microphone = microphone;
      this.#advance({ type: "opened", at: Date.now() });
      this.#limit = setTimeout(() => this.finish(false, "Le micro s’est arrêté tout seul au bout de 10 minutes. Voici ce que tu as dit."), LONGEST * 1000);
    } catch (error) {
      this.#advance({ type: "denied", why: whyDenied(error as Error) });
    }
  };

  /** Arrête d'écouter, et fait transcrire. */
  readonly finish = async (toSend: boolean, note?: string) => {
    const microphone = this.#release();
    if (!microphone) return;
    this.#advance({ type: "recorded", recording: await microphone.stop(), toSend, note });
    await this.#transcribe();
  };

  readonly cancel = () => {
    this.#release()?.drop();
    this.#advance({ type: "cancelled" });
  };

  readonly retry = () => {
    this.#advance({ type: "retried" });
    return this.#transcribe();
  };

  /** Oublie la voix qui n'a pas pu être transcrite, ou le mot qui disait ce qui s'est passé. */
  readonly discard = () => this.#advance({ type: "discarded" });

  #release(): Microphone | null {
    clearTimeout(this.#limit);
    const microphone = this.#microphone;
    this.#microphone = null;
    return microphone;
  }

  async #transcribe() {
    if (this.#state.step !== "transcribing") return;
    const { recording, toSend } = this.#state;
    try {
      const { text } = await api.dictate(this.#course, recording.voice, recording.seconds);
      if (text) addToDraft(this.#course, text);
      this.#advance({ type: "transcribed", text });
      if (text && toSend) this.#page?.onSend();
    } catch (error) {
      this.#advance({ type: "refused", why: brief(error as Error) });
    }
    this.#page?.onSettled();
  }

  #advance(event: DictationEvent) {
    const next = advance(this.#state, event);
    if (next === this.#state) return;
    this.#state = next;
    this.#listeners.forEach((tell) => tell());
  }
}

const dictaphones = new Map<string, Dictaphone>();

/** Un parcours, un micro : une voix pas encore transcrite y attend qu'on revienne. */
export function dictaphoneOf(course: string): Dictaphone {
  const dictaphone = dictaphones.get(course) ?? new Dictaphone(course);
  dictaphones.set(course, dictaphone);
  return dictaphone;
}
