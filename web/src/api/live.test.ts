import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { tutor } from "../test/factory";
import { FakeLine } from "../test/line";
import { followCourse, type Line } from "./live";
import type { Live } from "./types";

const OPENED: Live = { type: "opened", page: { entries: [tutor(7, "Bonjour")], earlier: false }, follows: false, turn: null };

/** Laisse passer du temps, et ce qui en découle. */
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const lines = () => FakeLine.all.length;

describe("suivre un parcours", () => {
  let events: string[];
  let states: Line[];
  let known: number | null;
  let answer: (path: string, signal?: AbortSignal | null) => Response;
  let stop: () => void;

  const follow = async () => {
    stop = followCourse("a", {
      after: () => known,
      onEvent: ({ type }) => events.push(type),
      onLine: (line) => states.at(-1) !== line && states.push(line),
    });
    await wait(0);
  };

  beforeEach(() => {
    vi.useFakeTimers();
    FakeLine.all.length = 0;
    [events, states, known] = [[], [], null];
    answer = (path, signal) => new Response(new FakeLine(path, signal).body);
    vi.stubGlobal("fetch", async (path: string, { signal }: RequestInit) => answer(path, signal));
  });
  afterEach(() => stop());

  it("lit les évènements, même coupés en morceaux, et passe les signes de vie", async () => {
    await follow();
    const text = `: \n\ndata: ${JSON.stringify(OPENED)}\n\ndata: {"type":"te`;
    FakeLine.last.write(text.slice(0, 30));
    FakeLine.last.write(text.slice(30));
    FakeLine.last.write('xt","text":"é"}\r\n\r\n');
    await wait(0);
    expect(events).toEqual(["opened", "text"]);
    expect(states).toEqual(["open"]);
    expect(FakeLine.last.path).toBe("/api/courses/a/live");
  });

  it("se rebranche après une coupure, de moins en moins vite, en disant ce que la page a", async () => {
    await follow();
    FakeLine.last.send(OPENED);
    await wait(0);
    known = 7;
    FakeLine.last.cut();
    await wait(499);
    expect(states).toEqual(["open", "lost"]);
    expect(lines()).toBe(1);
    await wait(1);
    expect(lines()).toBe(2);
    expect(FakeLine.last.after).toBe(7);
    FakeLine.last.cut();
    await wait(999);
    expect(lines()).toBe(2);
    await wait(1);
    expect(lines()).toBe(3);
    // Une fois rebranchée, la prochaine coupure repart d'une courte attente.
    FakeLine.last.send(OPENED);
    await wait(0);
    FakeLine.last.cut();
    await wait(500);
    expect(lines()).toBe(4);
    expect(events).toEqual(["opened", "opened"]);
  });

  it("n'attend jamais plus de quinze secondes", async () => {
    answer = () => new Response("Bad gateway", { status: 502 });
    await follow();
    const asked = vi.spyOn(globalThis, "fetch");
    await wait(120_000);
    const before = asked.mock.calls.length;
    await wait(15_000);
    expect(asked.mock.calls.length).toBe(before + 1);
  });

  it("se méfie d'une ligne qui se tait, pas d'une ligne qui n'a rien à dire", async () => {
    await follow();
    FakeLine.last.send(OPENED);
    for (let i = 0; i < 6; i += 1) {
      // oxlint-disable-next-line no-await-in-loop
      await wait(5000);
      FakeLine.last.beat();
    }
    await wait(11_000);
    expect(lines()).toBe(1);
    await wait(2000);
    expect(lines()).toBe(2);
    expect(FakeLine.all[0]!.isClosed).toBe(true);
    expect(states).toEqual(["open", "lost"]);
  });

  it("se rebranche sans attendre au retour sur la page, si un signe a manqué", async () => {
    await follow();
    FakeLine.last.send(OPENED);
    await wait(3000);
    document.dispatchEvent(new Event("visibilitychange"));
    await wait(0);
    expect(lines()).toBe(1);
    // Un téléphone endormi : le temps passe, aucun minuteur ne tourne.
    vi.setSystemTime(Date.now() + 60_000);
    document.dispatchEvent(new Event("visibilitychange"));
    await wait(0);
    expect(lines()).toBe(2);
  });

  it("se rebranche toujours quand le réseau revient, même si la ligne a encore l'air d'aller", async () => {
    await follow();
    FakeLine.last.send(OPENED);
    await wait(1000);
    window.dispatchEvent(new Event("online"));
    await wait(0);
    expect(lines()).toBe(2);
    expect(FakeLine.all[0]!.isClosed).toBe(true);
    FakeLine.last.send(OPENED);
    await wait(0);
    expect(states).toEqual(["open", "lost", "open"]);
  });

  it("n'attend pas la fin de la pause quand le réseau revient", async () => {
    await follow();
    for (let i = 0; i < 4; i += 1) {
      FakeLine.last.cut();
      // oxlint-disable-next-line no-await-in-loop
      await wait(i === 3 ? 0 : 500 * 2 ** i);
    }
    const before = lines();
    window.dispatchEvent(new Event("online"));
    await wait(0);
    expect(lines()).toBe(before + 1);
  });

  it("s'arrête quand le parcours n'existe plus, mais pas quand un relais répond 404 à la place du serveur", async () => {
    answer = () => new Response("404 page not found", { status: 404 });
    await follow();
    expect(states).toEqual(["lost"]);
    answer = () => Response.json({ message: "Ce parcours n'existe pas.", reason: "not-found" }, { status: 404 });
    await wait(500);
    expect(states).toEqual(["lost", "missing"]);
    answer = (path, signal) => new Response(new FakeLine(path, signal).body);
    window.dispatchEvent(new Event("online"));
    await wait(60_000);
    expect(lines()).toBe(0);
  });

  it.each([
    ["la connexion a expiré", () => new Response("", { status: 401 })],
    ["le serveur ne veut pas de ce navigateur", () => Response.json({ message: "Deux connexions se mélangent ici.", reason: "foreign" }, { status: 403 })],
  ])("n'insiste pas quand %s, mais réessaie au retour sur la page", async (_, refuse) => {
    answer = refuse;
    const asked = vi.spyOn(globalThis, "fetch");
    await follow();
    await wait(60_000);
    expect(asked).toHaveBeenCalledOnce();
    expect(states).toEqual(["refused"]);
    answer = (path, signal) => new Response(new FakeLine(path, signal).body);
    document.dispatchEvent(new Event("visibilitychange"));
    await wait(0);
    FakeLine.last.send(OPENED);
    await wait(0);
    expect(states).toEqual(["refused", "open"]);
  });

  it("ne laisse rien derrière lui", async () => {
    await follow();
    FakeLine.last.send(OPENED);
    await wait(0);
    stop();
    await wait(60_000);
    window.dispatchEvent(new Event("online"));
    await wait(0);
    expect(lines()).toBe(1);
    expect(FakeLine.last.isClosed).toBe(true);
    expect(states).toEqual(["open"]);
  });
});
