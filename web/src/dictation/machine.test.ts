import { describe, expect, it } from "vitest";
import { advance, type Dictation, type DictationEvent, IDLE } from "./machine";

const voice = new Blob(["une voix"]);
const recording = { voice, seconds: 4 };
const after = (...events: DictationEvent[]): Dictation => events.reduce(advance, IDLE);

const ASKED: DictationEvent = { type: "asked" };
const OPENED: DictationEvent = { type: "opened", at: 1000 };
const RECORDED: DictationEvent = { type: "recorded", recording, toSend: true };

describe("une dictée", () => {
  it("va de l'accord au texte", () => {
    expect(after(ASKED)).toEqual({ step: "asking" });
    expect(after(ASKED, OPENED)).toEqual({ step: "listening", since: 1000 });
    expect(after(ASKED, OPENED, RECORDED)).toEqual({ step: "transcribing", recording, toSend: true, note: null });
    expect(after(ASKED, OPENED, RECORDED, { type: "transcribed", text: "cinq" })).toEqual(IDLE);
  });

  it("dit pourquoi le micro ne s'ouvre pas", () => {
    expect(after(ASKED, { type: "denied", why: "Bloqué." })).toEqual({ step: "idle", note: "Bloqué." });
  });

  it("garde la voix quand la transcription échoue, et ne l'envoie pas d'elle-même ensuite", () => {
    const failed = after(ASKED, OPENED, RECORDED, { type: "refused", why: "Raté." });
    expect(failed).toEqual({ step: "failed", recording, why: "Raté." });
    expect(advance(failed, { type: "retried" })).toMatchObject({ step: "transcribing", recording, toSend: false });
    expect(advance(failed, { type: "discarded" })).toEqual(IDLE);
    // Une autre dictée n'efface pas celle-là.
    expect(advance(failed, ASKED)).toBe(failed);
  });

  it("ne fait rien transcrire d'un appui trop court, ni d'un micro muet", () => {
    for (const blank of [{ voice, seconds: 0.6 }, { voice: new Blob([]), seconds: 4 }]) {
      expect(after(ASKED, OPENED, { ...RECORDED, recording: blank })).toMatchObject({ step: "idle", note: expect.stringContaining("trop court") });
    }
  });

  it("dit quand rien n'a été entendu, et pourquoi elle s'est arrêtée seule", () => {
    expect(after(ASKED, OPENED, RECORDED, { type: "transcribed", text: "" })).toMatchObject({ note: expect.stringContaining("rien entendu") });
    expect(after(ASKED, OPENED, { ...RECORDED, note: "Dix minutes." }, { type: "transcribed", text: "cinq" })).toEqual({ step: "idle", note: "Dix minutes." });
  });

  it("n'écoute plus ce qui arrive après qu'on a annulé", () => {
    expect(after(ASKED, { type: "cancelled" }, OPENED)).toEqual(IDLE);
    expect(after(ASKED, OPENED, { type: "cancelled" }, RECORDED)).toEqual(IDLE);
    expect(after({ type: "transcribed", text: "cinq" }, { type: "refused", why: "Raté." })).toBe(IDLE);
  });
});
