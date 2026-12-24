/** Ce qui a été dit, et combien de temps ça a duré. */
export type Recording = { voice: Blob; seconds: number };

/** Le micro ouvert, qui enregistre. */
export type Microphone = {
  /** Le niveau du son à cet instant, de 0 à 1. */
  level: () => number;
  /** Rend le micro, et ce qui a été dit. */
  stop: () => Promise<Recording>;
  /** Rend le micro, et ne garde rien. */
  drop: () => void;
};

/** Du plus économe au seul que Safari sache faire. */
const FORMATS = ["audio/webm;codecs=opus", "audio/ogg;codecs=opus", "audio/mp4"];
/** De la parole, pas de la musique : dix minutes font 2,4 Mo. */
const BITS_PER_SECOND = 32_000;

/** Ce navigateur sait enregistrer. */
export const canRecord = (): boolean => "mediaDevices" in navigator && "MediaRecorder" in window;

/**
 * Demande le micro, et commence à enregistrer. `onEnd` : le navigateur l'a repris de lui-même (micro débranché, appel
 * téléphonique) ; ce qui a été dit jusque-là se récupère par `stop`.
 */
export async function openMicrophone(onEnd: () => void): Promise<Microphone> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
  });
  // Tant qu'une piste est ouverte, le navigateur montre qu'on écoute : on la rend dans tous les cas.
  const release: (() => void)[] = [() => stream.getTracks().forEach((track) => track.stop())];
  const giveBack = () => release.splice(0).forEach((undo) => undo());
  try {
    const mimeType = FORMATS.find((format) => MediaRecorder.isTypeSupported(format));
    const recorder = new MediaRecorder(stream, { mimeType, audioBitsPerSecond: BITS_PER_SECOND });
    const chunks: Blob[] = [];
    recorder.addEventListener("dataavailable", ({ data }) => data.size > 0 && chunks.push(data));
    const since = Date.now();
    const over = new Promise<Recording>((resolve) => {
      recorder.addEventListener("stop", () => {
        giveBack();
        resolve({ voice: new Blob(chunks, { type: recorder.mimeType || mimeType }), seconds: (Date.now() - since) / 1000 });
        onEnd();
      });
    });
    const { level, close } = listen(stream);
    release.push(close, keepScreenOn());
    recorder.start();
    const stop = () => {
      if (recorder.state !== "inactive") recorder.stop();
      return over;
    };
    return { level, stop, drop: () => void stop() };
  } catch (error) {
    giveBack();
    throw error;
  }
}

/** Mesure le son. Sans cela, on enregistre quand même : le niveau reste à zéro. */
function listen(stream: MediaStream): { level: () => number; close: () => void } {
  try {
    const context = new AudioContext();
    // Safari le crée endormi, même après un appui.
    void context.resume();
    const analyser = context.createAnalyser();
    analyser.fftSize = 1024;
    context.createMediaStreamSource(stream).connect(analyser);
    const samples = new Float32Array(analyser.fftSize);
    return {
      level() {
        analyser.getFloatTimeDomainData(samples);
        const power = samples.reduce((sum, sample) => sum + sample * sample, 0) / samples.length;
        // Une voix posée fait à peu près 0,1 ; la racine donne aussi à voir un murmure.
        return Math.min(1, Math.sqrt(Math.sqrt(power) * 4));
      },
      close: () => void context.close(),
    };
  } catch {
    return { level: () => 0, close: () => undefined };
  }
}

/** L'écran d'un téléphone qui s'éteint coupe le micro : on le garde allumé, là où le navigateur sait le faire. */
function keepScreenOn(): () => void {
  let lock: WakeLockSentinel | undefined;
  let isOver = false;
  const hold = async () => {
    if (!("wakeLock" in navigator) || document.visibilityState !== "visible") return;
    // Refusé quand la batterie est basse : tant pis.
    lock = await navigator.wakeLock.request("screen").catch(() => undefined);
    if (isOver) void lock?.release();
  };
  // Le navigateur le relâche dès qu'on quitte la page.
  const onReturn = () => void hold();
  document.addEventListener("visibilitychange", onReturn);
  void hold();
  return () => {
    isOver = true;
    document.removeEventListener("visibilitychange", onReturn);
    void lock?.release();
  };
}
