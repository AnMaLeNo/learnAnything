import { vi } from "vitest";

/** Un enregistreur tenu en main : il rend ce qu'il a « entendu » quand on l'arrête, comme celui du navigateur. */
class FakeRecorder extends EventTarget {
  static isTypeSupported = (type: string) => type === "audio/mp4";
  state = "inactive";
  readonly mimeType: string;

  constructor(_stream: MediaStream, options: MediaRecorderOptions) {
    super();
    this.mimeType = options.mimeType ?? "";
    microphone.options = options;
    microphone.recorder = this;
  }

  start() {
    this.state = "recording";
  }

  stop() {
    this.state = "inactive";
    this.dispatchEvent(Object.assign(new Event("dataavailable"), { data: new Blob([microphone.heard]) }));
    this.dispatchEvent(new Event("stop"));
  }
}

const microphone = {
  heard: "une voix",
  options: undefined as MediaRecorderOptions | undefined,
  recorder: undefined as FakeRecorder | undefined,
  /** Les pistes pas encore rendues : tant qu'il en reste, le navigateur montre qu'on écoute. */
  open: 0,
  /** Ce que le navigateur répond quand on demande le micro. */
  ask: (): Promise<void> | void => undefined,
};

/** Un micro que la personne a autorisé, sauf si `ask` dit autrement. */
export function plugMicrophone() {
  Object.assign(microphone, { heard: "une voix", options: undefined, recorder: undefined, open: 0, ask: () => undefined });
  vi.stubGlobal("MediaRecorder", FakeRecorder);
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: {
      async getUserMedia() {
        await microphone.ask();
        microphone.open += 1;
        return { getTracks: () => [{ stop: () => (microphone.open -= 1) }] };
      },
    },
  });
  return microphone;
}
