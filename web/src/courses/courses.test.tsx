import { act, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { address, No, read, visit } from "../test/app";
import { course, DAY, me, NOON, notion } from "../test/factory";

beforeEach(() => void vi.useFakeTimers({ shouldAdvanceTime: true, now: NOON }));

const field = (name: RegExp) => screen.getByRole("textbox", { name });
const GOAL = /Qu’est-ce que tu veux apprendre/;
const START = /Par où commencer/;
const NAME = /Son nom/;

describe("mes parcours", () => {
  it("dit où en est chacun, et à qui c'est", async () => {
    await visit({
      at: "/parcours",
      courses: [
        course("a", { name: "Statistiques", notions: 27, latest: "Carré d'un nombre", activeAt: NOON - 2 * DAY }),
        course("b", { name: "Guitare", awaiting: "retry" }),
      ],
    });
    const [stats, guitar] = screen.getAllByRole("listitem");
    expect(read(stats!)).toContain("27 notions, la dernière : Carré d'un nombre");
    expect(read(stats!)).toContain("À toi de répondreCommencé le 5 décembreDernier échange il y a 2 jours");
    expect(read(guitar!)).toContain("Aucune notion pour l’instantLe tuteur n’a pas répondu");
    expect(within(guitar!).getByRole("link", { name: "Guitare" })).toHaveAttribute("href", "/parcours/b");
    expect(within(guitar!).getByRole("link", { name: "Modifier Guitare" })).toHaveAttribute("href", "/parcours/b/reglages");
  });
});

describe("commencer un parcours", () => {
  it("ne remplit rien d'avance, que la langue du navigateur", async () => {
    vi.spyOn(navigator, "languages", "get").mockReturnValue(["br", "ru-RU", "fr"]);
    await visit({ at: "/parcours/nouveau", courses: [] });
    expect([field(GOAL), field(START), field(NAME)].map((one) => (one as HTMLInputElement).value)).toEqual(["", "", ""]);
    expect(screen.getByRole("combobox", { name: /Dans quelle langue/ })).toHaveDisplayValue("Русский");
    expect(screen.getByText(/un tuteur t’apprend ce que tu veux/)).toBeVisible();
    expect(screen.getByRole("button", { name: "Commencer" })).toBeDisabled();
  });

  it("crée le parcours, et y va ; « retour » ne revient pas au formulaire", async () => {
    const created = course("neuf", { name: "La guitare", awaiting: "tutor" });
    const { user, asked } = await visit({ at: "/parcours/nouveau", routes: { "POST /courses": created } });
    expect(screen.queryByText(/un tuteur t’apprend ce que tu veux/)).toBeNull();
    await user.type(field(GOAL), "  Jouer de la guitare\nsans solfège ");
    await user.selectOptions(screen.getByRole("combobox"), "en");
    await user.click(screen.getByRole("button", { name: "Commencer" }));
    await waitFor(() => expect(address()).toBe("/parcours/neuf"));
    expect(asked.find(({ what }) => what === "POST /courses")!.body).toEqual({ goal: "Jouer de la guitare\nsans solfège", start: null, name: null, language: "en" });
    expect(Object.keys(localStorage).filter((key) => key.startsWith("nouveau-parcours"))).toEqual([]);
  });

  it("dit pourquoi le serveur refuse, et garde ce qu'on a écrit, même la page rechargée", async () => {
    const routes = { "POST /courses": new No(429, "tutor-limit", "Tu as utilisé tout ton tuteur.") };
    const { user } = await visit({ at: "/parcours/nouveau", routes });
    await user.type(field(GOAL), "La guitare");
    await user.type(field(START), "Le son");
    await user.click(screen.getByRole("button", { name: "Commencer" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Tu as utilisé tout ton tuteur.");
    await visit({ at: "/parcours/nouveau" });
    expect(field(GOAL)).toHaveValue("La guitare");
    expect(field(START)).toHaveValue("Le son");
  });

  it("ne montre à personne ce qu'une autre a commencé dans le même navigateur", async () => {
    const at = "/parcours/nouveau";
    const { user } = await visit({ at, me: { email: "lea@exemple.fr" } });
    await user.type(field(GOAL), "Mon offre de stage");
    await visit({ at, me: { email: "bob@exemple.fr" } });
    expect(field(GOAL)).toHaveValue("");
    await visit({ at, me: { email: "lea@exemple.fr" } });
    expect(field(GOAL)).toHaveValue("Mon offre de stage");
  });

  it("attend de savoir qui est là pour montrer le formulaire", async () => {
    let arrive = () => undefined as void;
    const routes = { "GET /me": () => new Promise((resolve) => (arrive = () => resolve(me()))) };
    await visit({ at: "/parcours/nouveau", routes });
    expect(screen.queryAllByRole("textbox")).toEqual([]);
    await act(async () => arrive());
    expect(field(GOAL)).toBeVisible();
  });

  it("prévient avant qu'on remplisse, quand le mois est fini", async () => {
    await visit({ at: "/parcours/nouveau", me: { tutor: { used: 1, exhausted: true } } });
    expect(await screen.findByText(/un nouveau parcours pourra commencer le 1er janvier/)).toBeVisible();
  });
});

describe("modifier un parcours", () => {
  const stats = course("a", { name: "Statistiques", goal: "La moyenne.", start: "L'addition", notions: 2 });
  const open = (routes = {}) => visit({ at: "/parcours/a/reglages", courses: [stats, course("b")], notions: [notion(1, "Addition"), notion(2, "Division"), notion(3, "Son", { course: "b" })], routes });

  it("part de ce qu'il est, et revient à la leçon", async () => {
    const { user, asked } = await open({ "PUT /courses/a": { ...stats, name: "Stats" } });
    expect([GOAL, START, NAME].map((name) => (field(name) as HTMLInputElement).value)).toEqual(["La moyenne.", "L'addition", "Statistiques"]);
    await user.clear(field(START));
    await user.clear(field(NAME));
    await user.type(field(NAME), "Stats");
    await user.click(screen.getByRole("button", { name: "Enregistrer" }));
    await waitFor(() => expect(address()).toBe("/parcours/a"));
    expect(asked.find(({ what }) => what === "PUT /courses/a")!.body).toEqual({ goal: "La moyenne.", start: null, name: "Stats", language: "fr" });
    expect(screen.getByRole("heading", { level: 1, name: "Stats" })).toBeVisible();
  });

  it("ne se supprime qu'après avoir dit ce qui sera perdu", async () => {
    localStorage.setItem("brouillon:a", "Je crois");
    const { user, asked, server } = await open();
    await user.click(screen.getByRole("button", { name: "Supprimer…" }));
    const dialog = within(screen.getByRole("dialog", { name: /^Supprimer «.Statistiques.».\?$/ }));
    expect(read(dialog.getByText(/Tu vas perdre/))).toBe("Tu vas perdre 2 notions apprises et toute la discussion. On ne pourra pas revenir en arrière.");
    await user.click(dialog.getByRole("button", { name: "Annuler" }));
    expect(asked.some(({ what }) => what.startsWith("DELETE"))).toBe(false);

    await user.click(screen.getByRole("button", { name: "Supprimer…" }));
    server.routes["DELETE /courses/a"] = new No(503, "unavailable", "L'appli redémarre.");
    await user.click(screen.getByRole("button", { name: "Supprimer pour de bon" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("L’appli redémarre.");
    delete server.routes["DELETE /courses/a"];

    await user.click(screen.getByRole("button", { name: "Supprimer…" }));
    await user.click(screen.getByRole("button", { name: "Supprimer pour de bon" }));
    await waitFor(() => expect(address()).toBe("/parcours"));
    expect(screen.getAllByRole("listitem")).toHaveLength(1);
    expect(localStorage.getItem("brouillon:a")).toBeNull();
  });
});
