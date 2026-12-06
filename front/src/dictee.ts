// La dictée : le micro enregistre la voix, le back la fait transcrire, et le texte se pose dans la
// zone de saisie, où on le relit avant de l'envoyer. Un clic pour commencer, un clic pour finir.

import { $, tactile } from "./dom";
import { etat } from "./etat";

const micro = $<HTMLButtonElement>("micro");
const saisie = $<HTMLTextAreaElement>("texte");
const DICTEE_MAX = 10 * 60; // secondes : un micro oublié s'arrête tout seul

type Etat = "repos" | "ecoute" | "transcrit";
/** L'enregistrement en cours. */
let prise: { enregistreur: MediaRecorder; minuteur: number } | null = null;

function note(message: string): void {
  $("dictee-note").hidden = !message;
  $("dictee-note").textContent = message;
}

function etatMicro(nouveau: Etat, temps = ""): void {
  micro.dataset.etat = nouveau;
  micro.disabled = nouveau === "transcrit";
  micro.title = nouveau === "ecoute" ? "Arrêter et transcrire" : nouveau === "transcrit" ? "Transcription…" : "Dicter";
  micro.setAttribute("aria-label", micro.title);
  $("micro-temps").textContent = temps;
}

/** Vrai tant qu'une dictée est en cours : le micro écoute, ou sa transcription n'est pas revenue. */
export const dicteeEnCours = (): boolean => prise !== null || micro.dataset.etat === "transcrit";

/** Arrête le micro, s'il écoute : ce qui a été dit part à la transcription. */
export function arreterLeMicro(): void {
  prise?.enregistreur.stop();
}

/**
 * Branche le micro. `apres` est appelé à la fin de chaque dictée, avec `transcrite` : la
 * transcription est revenue (ou il n'y avait rien à transcrire).
 */
export function brancherDictee(apres: (transcrite: boolean) => void): void {
  const ajuster = (): void => { saisie.dispatchEvent(new Event("input")); };

  async function commencer(): Promise<void> {
    note("");
    micro.disabled = true; // le temps que le navigateur demande l'accord et ouvre le micro
    let flux: MediaStream;
    try {
      flux = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (e) {
      micro.disabled = false;
      const erreur = e as Error;
      return note(erreur.name === "NotAllowedError"
        ? "Le micro est refusé pour ce site : autorise-le dans les réglages du navigateur."
        : `Pas de micro utilisable : ${erreur.message}`);
    }
    const genre = ["audio/webm;codecs=opus", "audio/ogg;codecs=opus", "audio/mp4"].find((g) => MediaRecorder.isTypeSupported(g));
    const enregistreur = new MediaRecorder(flux, genre ? { mimeType: genre } : {});
    const morceaux: Blob[] = [];
    const debut = Date.now();
    enregistreur.addEventListener("dataavailable", (e) => { if (e.data.size) morceaux.push(e.data); });
    enregistreur.addEventListener("stop", () => {
      flux.getTracks().forEach((piste) => piste.stop()); // rend le micro : le témoin du navigateur s'éteint
      if (prise) clearInterval(prise.minuteur);
      prise = null;
      void transcrire(new Blob(morceaux, { type: enregistreur.mimeType || genre || "audio/webm" }), (Date.now() - debut) / 1000);
    });
    const minuteur = window.setInterval(() => {
      const s = Math.floor((Date.now() - debut) / 1000);
      if (s >= DICTEE_MAX) {
        // Ce qui a été dit jusque-là est transcrit, comme après un clic.
        note("Le micro s'est arrêté tout seul au bout de 10 minutes.");
        return enregistreur.stop(); // transcrit, mais pas envoyé : personne ne l'a demandé
      }
      etatMicro("ecoute", `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`);
    }, 500);
    prise = { enregistreur, minuteur };
    etatMicro("ecoute", "0:00");
    enregistreur.start();
  }

  async function transcrire(audio: Blob, duree: number): Promise<void> {
    let transcrite = !audio.size; // un enregistrement vide n'a rien à transcrire
    if (audio.size && etat.courant) {
      etatMicro("transcrit");
      try {
        const reponse = await fetch(`api/parcours/${etat.courant}/transcription`, {
          method: "POST",
          headers: { "Content-Type": audio.type, "X-Duree": duree.toFixed(1) },
          body: audio,
        });
        // Un refus du back dit pourquoi (une limite atteinte, Gemini qui refuse) ; une réponse qui
        // n'est pas de lui (la page d'erreur d'un proxy) n'a que son code.
        const donnees = (await reponse.json().catch(() => ({}))) as { texte?: string; erreur?: string };
        if (!reponse.ok) note(donnees.erreur || `La transcription a échoué (erreur ${reponse.status}).`);
        else {
          transcrite = true;
          const dit = (donnees.texte || "").trim();
          if (!dit) note("Je n'ai rien entendu.");
          else {
            const avant = saisie.value.trimEnd();
            saisie.value = avant ? `${avant} ${dit}` : dit;
            ajuster();
            if (!tactile()) saisie.focus(); // sur un téléphone, le clavier cacherait ce qu'on vient de dicter
          }
        }
      } catch {
        note("La transcription a échoué : le serveur est injoignable.");
      }
    }
    etatMicro("repos");
    apres(transcrite);
  }

  micro.addEventListener("click", () => {
    if (prise) prise.enregistreur.stop();
    else if (micro.dataset.etat === "repos") void commencer();
  });
}
