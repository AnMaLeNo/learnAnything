import type { Recording } from "./microphone";

/** Où en est une dictée. */
export type Dictation =
  /** `note` : ce qui vient de se passer, quand ça ne se voit pas. */
  | { step: "idle"; note: string | null }
  /** Le navigateur demande l'accord de la personne. */
  | { step: "asking" }
  | { step: "listening"; since: number }
  /** `toSend` : le message part dès que le texte est là. */
  | { step: "transcribing"; recording: Recording; toSend: boolean; note: string | null }
  /** Rien n'est perdu : la voix est encore là. */
  | { step: "failed"; recording: Recording; why: string };

export type DictationEvent =
  | { type: "asked" }
  /** Le micro ne s'est pas ouvert. */
  | { type: "denied"; why: string }
  | { type: "opened"; at: number }
  | { type: "cancelled" }
  | { type: "recorded"; recording: Recording; toSend: boolean; note?: string }
  | { type: "transcribed"; text: string }
  | { type: "refused"; why: string }
  | { type: "retried" }
  | { type: "discarded" };

export const IDLE: Dictation = { step: "idle", note: null };

/** En deçà, l'appui était une erreur : Gemini inventerait de quoi remplir le vide. */
const SHORTEST = 0.7;

const idle = (note: string | null): Dictation => ({ step: "idle", note });

/** Ce qui n'a pas de sens à une étape n'y change rien : une réponse peut arriver après qu'on a tout annulé. */
export function advance(dictation: Dictation, event: DictationEvent): Dictation {
  switch (event.type) {
    case "asked":
      return dictation.step === "idle" ? { step: "asking" } : dictation;
    case "denied":
      return dictation.step === "asking" ? idle(event.why) : dictation;
    case "opened":
      return dictation.step === "asking" ? { step: "listening", since: event.at } : dictation;
    case "cancelled":
      return dictation.step === "asking" || dictation.step === "listening" ? IDLE : dictation;
    case "recorded": {
      if (dictation.step !== "listening") return dictation;
      const { recording, toSend, note = null } = event;
      if (recording.seconds < SHORTEST || recording.voice.size === 0) return idle("C’était trop court. Appuie sur le micro, parle, puis sur « Terminer ».");
      return { step: "transcribing", recording, toSend, note };
    }
    case "transcribed":
      if (dictation.step !== "transcribing") return dictation;
      return idle(event.text ? dictation.note : "On n’a rien entendu. Vérifie que ton micro n’est pas coupé.");
    case "refused":
      return dictation.step === "transcribing" ? { step: "failed", recording: dictation.recording, why: event.why } : dictation;
    case "retried":
      return dictation.step === "failed" ? { step: "transcribing", recording: dictation.recording, toSend: false, note: null } : dictation;
    case "discarded":
      return dictation.step === "failed" || dictation.step === "idle" ? IDLE : dictation;
  }
}
