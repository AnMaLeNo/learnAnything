import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { page } from "../lib/page";
import { address, composer, cut, No, said, sendButton, tell, visit, wait } from "../test/app";
import { course, learner, notion, tutor } from "../test/factory";
import { setWide } from "../test/setup";

const two = [course("a"), course("b")];

describe("l'accueil", () => {
  it("mène au dernier parcours ouvert sur cet appareil", async () => {
    await visit({ at: "/parcours/b", courses: two });
    await visit({ courses: two });
    expect(address()).toBe("/parcours/b");
  });

  it("à défaut, à ses parcours ; à défaut, à en commencer un", async () => {
    localStorage.setItem("dernier-parcours", "supprimé");
    await visit({ courses: two });
    expect(address()).toBe("/parcours");
    await visit({ courses: [] });
    expect(address()).toBe("/parcours/nouveau");
  });

  it("dit que le serveur ne répond pas, et réessaie", async () => {
    let isDown = true;
    const { user } = await visit({
      at: "/parcours",
      routes: { "GET /courses": () => (isDown ? new No(503, "unavailable", "L'appli redémarre.") : two) },
    });
    expect(await screen.findByText("L’appli redémarre.")).toBeVisible();
    isDown = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByRole("link", { name: "Parcours a" })).toBeVisible();
  });
});

it("dit qu'un parcours n'existe pas, qu'on y arrive ou qu'il disparaisse", async () => {
  const { user } = await visit({ at: "/parcours/x", entries: null });
  expect(screen.getByRole("heading", { name: "Ce parcours n’existe pas, ou plus." })).toBeVisible();
  await user.click(screen.getByRole("link", { name: "Mes parcours" }));
  expect(address()).toBe("/parcours");
});

describe("la connexion expirée", () => {
  it("propose de se reconnecter, et garde ce qu'on écrivait", async () => {
    const reload = vi.spyOn(page, "reload").mockImplementation(() => undefined);
    const { user, server } = await visit({ at: "/parcours/a", entries: [tutor(1, "Bonjour.")] });
    await user.type(composer(), "Ma réponse");
    server.isSignedOut = true;
    await user.click(sendButton());
    expect(await screen.findByText("Ta connexion a expiré. Ce que tu as écrit est gardé.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(reload).toHaveBeenCalledOnce();

    await visit({ at: "/parcours/a", entries: [tutor(1, "Bonjour.")] });
    expect(screen.getByText("Ma réponse")).toBeVisible();
    expect(screen.getByText("Ce message n’est pas parti.")).toBeVisible();
  });
});

describe("un serveur qui ne veut pas de ce navigateur", () => {
  const FOREIGN = new No(403, "foreign", "Deux connexions se mélangent ici : ferme-les toutes les deux, puis reconnecte-toi.");
  let reload: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    reload = vi.spyOn(page, "reload").mockImplementation(() => undefined);
  });

  it.each(["/", "/parcours", "/parcours/nouveau", "/parcours/a", "/parcours/a/reglages", "/notions", "/compte", "/gestion"])(
    "sa phrase se lit une fois, telle quelle, sans rien redemander ni recharger : %s",
    async (at) => {
      const { user, asked } = await visit({ at, refusal: FOREIGN });
      expect(await screen.findByText(FOREIGN.message)).toBeVisible();
      const before = asked.length;
      await wait(5 * 60_000);
      expect(asked).toHaveLength(before);
      expect(reload).not.toHaveBeenCalled();
      // Une fois le ménage fait, c'est la personne qui recharge.
      await user.click(screen.getByRole("button", { name: "Recharger" }));
      expect(reload).toHaveBeenCalledOnce();
    },
  );

  it("se dit en pleine leçon sans rien cacher du message, qui repart quand c'est réglé", async () => {
    const { user, server, asked } = await visit({ at: "/parcours/a", entries: [tutor(1, "Bonjour.")] });
    await user.type(composer(), "Ma réponse");
    [server.refusal, server.version] = [FOREIGN, "deux"];
    await user.click(sendButton());
    expect(await screen.findByText(FOREIGN.message)).toBeVisible();
    expect(said()).toEqual(["Ma réponse"]);
    expect(screen.getByText("Le serveur a refusé.")).toBeVisible();
    await cut();
    await wait(1000);
    const before = asked.length;
    await wait(5 * 60_000);
    expect(asked).toHaveLength(before);
    expect(reload).not.toHaveBeenCalled();

    server.refusal = null;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await waitFor(() => expect(screen.queryByText(FOREIGN.message)).toBeNull());
    expect(asked.at(-1)!.what).toBe("POST /courses/a/messages");
  });

  it("ne laisse pas de vide derrière lui quand il écoute de nouveau", async () => {
    const card = { at: "/parcours/a/notions/1", notions: [notion(1, "Moyenne")], entries: [tutor(1, "Bonjour.")] };
    const { user, server } = await visit({ ...card, routes: { "GET /notions/1": FOREIGN } });
    expect(await screen.findByRole("button", { name: "Recharger" })).toBeVisible();
    await user.type(composer(), "Ma réponse");
    await user.click(sendButton());
    await waitFor(() => expect(screen.queryByRole("button", { name: "Recharger" })).toBeNull());
    server.routes["GET /notions/1"] = { text: "Le partage.", correctedAt: null };
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(await screen.findByText("Le partage.")).toBeVisible();
  });

  it("n'est pas relancé par le micro qui doit revenir", async () => {
    const dictation = { state: "paused", backAt: Date.now() + 10_000, minutes: 3, limit: 60 } as const;
    const { server, asked } = await visit({ at: "/compte", me: { dictation } });
    server.refusal = FOREIGN;
    await wait(11_000);
    expect(screen.getByText(FOREIGN.message)).toBeVisible();
    const before = asked.length;
    await wait(5 * 60_000);
    expect(asked).toHaveLength(before);
  });

  it("se dit aussi dans le volet d'un téléphone, qui couvre la page", async () => {
    setWide(false);
    await visit({ at: "/parcours/a/notions/1", notions: [notion(1, "Moyenne")], entries: [tutor(1, "Bonjour.")], routes: { "GET /notions/1": FOREIGN } });
    const sheet = within(await screen.findByRole("dialog", { name: "Fiche" }));
    expect(await sheet.findByText(FOREIGN.message)).toBeVisible();
    expect(sheet.getByRole("button", { name: "Recharger" })).toBeVisible();
  });
});

describe("la version de la page", () => {
  it("se recharge quand le serveur a changé, une fois la réponse finie", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const reload = vi.spyOn(page, "reload").mockImplementation(() => undefined);
    const { server } = await visit({ at: "/parcours/a", entries: [learner(1, "5")], turn: { since: 0, text: "C'est" } });
    server.version = "deux";
    await cut();
    await wait(600);
    await tell({ type: "opened", page: { entries: [], earlier: false }, follows: true, turn: { since: 0, text: "C'est ju" } });
    await wait(5000);
    expect(reload).not.toHaveBeenCalled();
    await tell({ type: "entry", entry: tutor(2, "C'est juste.") }, { type: "turn", turn: null });
    await wait(1100);
    expect(reload).toHaveBeenCalled();
  });

  it("attend que le formulaire soit envoyé, ou vidé", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const reload = vi.spyOn(page, "reload").mockImplementation(() => undefined);
    const { user, server } = await visit({ at: "/parcours/nouveau" });
    const goal = screen.getByRole("textbox", { name: /Qu’est-ce que tu veux apprendre/ });
    await user.type(goal, "La guitare");
    server.version = "deux";
    server.routes["POST /courses"] = new No(400, "invalid", "Non.");
    await user.click(screen.getByRole("button", { name: "Commencer" }));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("Non."));
    await wait(3000);
    expect(reload).not.toHaveBeenCalled();
    await user.clear(goal);
    await wait(1100);
    expect(reload).toHaveBeenCalled();
  });

  it("ne prend pas un relais pour une nouvelle version", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const reload = vi.spyOn(page, "reload").mockImplementation(() => undefined);
    await visit({ at: "/parcours/a" });
    vi.stubGlobal("fetch", async () => new Response("404 page not found", { status: 404 }));
    await cut();
    await wait(5000);
    expect(reload).not.toHaveBeenCalled();
  });
});
