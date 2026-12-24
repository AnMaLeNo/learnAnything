import { act, cleanup, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { composer, No, said, sendButton, visit, wait } from "../test/app";
import { course, me, NOON, notion, tutor } from "../test/factory";
import { plugMicrophone } from "../test/microphone";
import { dictaphoneOf } from "./dictaphone";

// La dictée dans la leçon. Un parcours par essai : une voix en attente y resterait d'un essai à l'autre.
let id = 0;
let microphone: ReturnType<typeof plugMicrophone>;

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true, now: NOON });
  microphone = plugMicrophone();
  id += 1;
});

const button = (name: string) => screen.getByRole("button", { name });

async function open(options: Parameters<typeof visit>[0] = {}, reply: unknown = { text: "ça fait cinq" }) {
  const name = `dictee-${id}`;
  const order = `POST /courses/${name}/dictations`;
  const visited = await visit({
    at: `/parcours/${name}`,
    courses: [course(name)],
    notions: [notion(1, "Moyenne", { course: name })],
    entries: [tutor(1, "Combien ?")],
    ...options,
    routes: { [order]: reply, ...options.routes },
  });
  const dictated = () => visited.asked.filter(({ what }) => what === order);
  const sent = () => visited.asked.filter(({ what }) => what.endsWith("/messages")).map(({ body }) => (body as { text: string }).text);
  /** Appuie sur le micro, et parle pendant tant de secondes. */
  const speak = async (seconds: number) => {
    await visited.user.click(button("Dicter"));
    await screen.findByText("Le micro écoute.");
    await wait(seconds * 1000);
  };
  return { ...visited, name, order, dictated, sent, speak };
}

describe("dicter", () => {
  it("pose le texte à la suite de ce qui est écrit, et rend le micro", async () => {
    const { user, speak, dictated } = await open();
    await user.type(composer(), "Je crois que ");
    await speak(3);
    expect(microphone.open).toBe(1);
    expect(microphone.options).toEqual({ mimeType: "audio/mp4", audioBitsPerSecond: 32_000 });
    expect(screen.queryByRole("textbox", { name: "Ta réponse" })).toBeNull();
    await user.click(button("Terminer"));
    await waitFor(() => expect(composer()).toHaveValue("Je crois que ça fait cinq"));
    expect(composer()).toHaveFocus();
    expect(microphone.open).toBe(0);
    expect((dictated()[0]!.body as Blob).type).toBe("audio/mp4");
  });

  it("envoie dès que c'est écrit, si on finit par « Envoyer »", async () => {
    const { user, speak, sent } = await open();
    await speak(3);
    await user.click(sendButton());
    await waitFor(() => expect(sent()).toEqual(["ça fait cinq"]));
    expect(said()).toEqual(["ça fait cinq"]);
    expect(composer()).toHaveValue("");
  });

  it("n'envoie rien si la transcription échoue ; la voix attend qu'on réessaie", async () => {
    const { user, speak, sent, dictated, server, order } = await open({}, new No(503, "dictation-failed", "La transcription n'a pas marché."));
    await user.type(composer(), "Je crois que");
    await speak(4);
    await user.click(sendButton());
    expect(await screen.findByText(/La transcription n’a pas marché\. Ta voix est gardée \(0:04\)\./)).toBeVisible();
    expect(composer()).toHaveValue("Je crois que");
    expect(button("Dicter")).toBeDisabled();
    server.routes[order] = { text: "ça fait cinq" };
    await user.click(button("Réessayer"));
    await waitFor(() => expect(composer()).toHaveValue("Je crois que ça fait cinq"));
    expect(dictated()[1]!.body).toBe(dictated()[0]!.body);
    expect(sent()).toEqual([]);
  });

  it("dit la phrase du serveur quand il y en a eu trop, et elle seule ; la voix reste à réessayer", async () => {
    const tooMany = new No(429, "dictation-limit", "Tu as déjà dicté 200 fois aujourd'hui. Réessaie demain.");
    const { user, speak, server, order } = await open({}, tooMany);
    await speak(4);
    await user.click(button("Terminer"));
    expect(await screen.findByText("Tu as déjà dicté 200 fois aujourd’hui. Réessaie demain. Ta voix est gardée (0:04).")).toBeVisible();
    server.routes["GET /me"] = me({ dictation: { state: "exhausted", backAt: null, minutes: 60, limit: 60 } });
    await user.click(button("Réessayer"));
    await screen.findByText(/Réessaie demain/);
    expect(screen.queryByText(/toutes tes minutes/)).toBeNull();
    server.routes[order] = { text: "ça fait cinq" };
    await user.click(button("Réessayer"));
    await waitFor(() => expect(composer()).toHaveValue("ça fait cinq"));
  });

  it("laisse jeter une voix qu'on ne veut plus", async () => {
    const { user, speak } = await open({}, new No(503, "dictation-failed", "Raté."));
    await speak(3);
    await user.click(button("Terminer"));
    await user.click(await screen.findByRole("button", { name: "Jeter" }));
    expect(screen.queryByText(/Ta voix est gardée/)).toBeNull();
    expect(button("Dicter")).toBeEnabled();
  });

  it("s'annule sans rien demander au serveur", async () => {
    const { user, speak, dictated } = await open();
    await user.type(composer(), "Je crois que");
    await speak(3);
    await user.click(button("Annuler"));
    expect(composer()).toHaveValue("Je crois que");
    expect(dictated()).toEqual([]);
    expect(microphone.open).toBe(0);
  });

  it("ne transcrit pas un appui par erreur, et le dit", async () => {
    const { user, speak, dictated } = await open();
    await speak(0.2);
    await user.click(button("Terminer"));
    expect(await screen.findByText(/C’était trop court/)).toBeVisible();
    expect(dictated()).toEqual([]);
  });

  it("compte à rebours dans la dernière minute", async () => {
    const { speak } = await open();
    await speak(1);
    expect(screen.getByText("0:01")).toBeVisible();
    vi.setSystemTime(Date.now() + 9.5 * 60_000);
    await wait(300);
    expect(screen.getByText("encore 0:28")).toBeVisible();
  });

  it("s'arrête de lui-même au bout de dix minutes, et transcrit ce qui a été dit", async () => {
    const { name } = await open();
    // Sans l'écran : dix minutes d'ondes à dessiner prendraient de vraies secondes.
    cleanup();
    const dictaphone = dictaphoneOf(name);
    await dictaphone.start();
    await wait(10 * 60_000 - 1000);
    expect(dictaphone.read().step).toBe("listening");
    await wait(1000);
    expect(dictaphone.read()).toEqual({ step: "idle", note: expect.stringContaining("arrêté tout seul au bout de 10 minutes") });
    expect(microphone.open).toBe(0);
    expect(localStorage.getItem(`brouillon:${name}`)).toBe("ça fait cinq");
  });

  it("transcrit ce qui a été dit quand le navigateur reprend le micro", async () => {
    const { speak } = await open();
    await speak(3);
    act(() => microphone.recorder!.stop());
    await waitFor(() => expect(composer()).toHaveValue("ça fait cinq"));
  });

  it("n'écoute plus une fois la leçon quittée, mais ne perd pas ce qui a été dit", async () => {
    const { user, speak, name } = await open();
    await speak(3);
    await user.click(screen.getByRole("link", { name: "Mes parcours" }));
    expect(microphone.open).toBe(0);
    await waitFor(() => expect(localStorage.getItem(`brouillon:${name}`)).toBe("ça fait cinq"));
  });
});

describe("le micro", () => {
  it.each([
    ["NotAllowedError", /bloqué pour ce site.*autorise le micro/],
    ["NotFoundError", /Aucun micro/],
    ["NotReadableError", /pris par une autre application/],
  ])("dit pourquoi il ne s'ouvre pas : %s", async (name, text) => {
    const { user } = await open();
    microphone.ask = () => Promise.reject(new DOMException("", name));
    await user.click(button("Dicter"));
    expect(await screen.findByText(text)).toBeVisible();
    expect(button("Dicter")).toBeEnabled();
  });

  it("se rend si on annule pendant que le navigateur demande", async () => {
    const { user, dictated } = await open();
    let accept = () => undefined as void;
    microphone.ask = () => new Promise((resolve) => (accept = resolve));
    await user.click(button("Dicter"));
    await user.click(button("Annuler"));
    await act(async () => accept());
    expect(microphone.open).toBe(0);
    expect(dictated()).toEqual([]);
  });

  it("dit avant qu'on parle qu'il ne marche pas, et quand il revient", async () => {
    const paused = { state: "paused", backAt: new Date(2026, 11, 25, 9, 0).getTime(), minutes: 3, limit: 60 } as const;
    await open({ me: { dictation: paused } });
    expect(button("Dictée indisponible")).toBeDisabled();
    expect(screen.getByText("La dictée revient demain vers 9 h.", { normalizer: (text) => text.replaceAll("\u00a0", " ") })).toBeVisible();
    await open({ me: { dictation: { ...paused, state: "exhausted", backAt: null } } });
    expect(screen.getByText(/Tu as dicté toutes tes minutes du mois/)).toBeVisible();
  });

  it("ne se montre pas là où il n'y a pas de dictée", async () => {
    await open({ me: { dictation: { state: "off", backAt: null, minutes: 0, limit: null } } });
    expect(screen.queryByRole("button", { name: /Dict/ })).toBeNull();
  });
});
