import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { address, back, composer, read, tell, visit } from "../test/app";
import { course, learned, notion, NOON, tutor } from "../test/factory";
import { setWide } from "../test/setup";

const LESSON = "/parcours/a";
const MEAN = notion(5, "Moyenne", { rank: 3, learnedAt: new Date(2026, 11, 5, 10).getTime() });
const ELSEWHERE = notion(30, "Accord majeur", { course: "b", rank: 1 });
const courses = [course("a", { name: "Statistiques", goal: "Tout comprendre.", start: "L'addition" }), course("b", { name: "Guitare" })];
const notions = [notion(3, "Addition", { rank: 1 }), notion(4, "Division", { rank: 2 }), MEAN, ELSEWHERE];
const explanations = {
  "GET /notions/5": { text: "On **partage** après une division. Comme un accord majeur.", correctedAt: NOON },
  "GET /notions/4": { text: "Partager.", correctedAt: null },
  "GET /notions/30": { text: "Trois sons.", correctedAt: null },
};
const open = (at = LESSON, change = {}) => visit({ at, courses, notions, entries: [tutor(1, "## Carré\n\nMoyenne des carrés.")], routes: explanations, ...change });

const path = () => screen.getByRole("list", { name: "Notions apprises" });
const link = (name: string, inside: HTMLElement = path()) => within(inside).getByRole("link", { name });

describe("le chemin", () => {
  it("va de l'objectif au point de départ, la dernière notion apprise en haut", async () => {
    await open();
    const side = screen.getByRole("complementary", { name: "Le chemin" });
    expect(read(within(side).getByRole("heading", { level: 2 }))).toBe("3 notions");
    expect(side).toHaveTextContent(/L’objectif.*Tout comprendre\..*En ce moment.*Carré.*Moyenne.*Division.*Addition.*Le point de départ.*L’addition/);
    expect(within(path()).getAllByRole("link").map(read)).toEqual(["3Moyenne", "2Division", "1Addition"]);
  });

  it("reçoit la notion qui vient d'être apprise", async () => {
    await open();
    await tell({ type: "notion", notion: notion(9, "Carré", { rank: 4 }) }, { type: "entry", entry: learned(2, 9, "Carré") });
    expect(within(path()).getAllByRole("link").map(read)[0]).toBe("4Carré");
    expect(link("Carré").closest("li")).toHaveClass("animate-land");
    expect(link("Moyenne").closest("li")).not.toHaveClass("animate-land");
    expect(screen.queryByText("En ce moment")).toBeNull();
  });

  it("se cherche au-delà de douze notions, sans les accents", async () => {
    expect((await open(), screen.queryByRole("searchbox"))).toBeNull();
    const many = Array.from({ length: 13 }, (_, i) => notion(i + 1, i === 7 ? "Écart-type" : `Notion ${i + 1}`));
    const { user } = await open(LESSON, { notions: many });
    await user.type(screen.getByRole("searchbox", { name: "Chercher une notion" }), "ecart");
    const found = await screen.findByRole("list", { name: "Notions trouvées" });
    expect(within(found).getAllByRole("link").map(read)).toEqual(["8Écart-type"]);
    await user.type(screen.getByRole("searchbox"), "xyz");
    expect(await screen.findByText("Aucune notion ne porte ce nom.")).toBeVisible();
  });
});

describe("la fiche d'une notion", () => {
  it("s'ouvre d'un mot de la leçon, à côté d'elle, et se referme par « retour »", async () => {
    const { user } = await open();
    await user.click(link("Moyenne", screen.getByRole("main")));
    expect(address()).toBe("/parcours/a/notions/5");
    expect(screen.getByRole("heading", { level: 2, name: "Moyenne" })).toHaveFocus();
    expect(screen.getByText(/^Apprise le 5.décembre · notion 3 · corrigée aujourd’hui$/)).toBeVisible();
    expect((await screen.findByText("partage")).tagName).toBe("STRONG");
    expect(composer()).toBeVisible();
    await back();
    expect(address()).toBe(LESSON);
    expect(path()).toBeVisible();
  });

  it("mène à d'autres sans quitter la leçon, et se ferme d'un coup", async () => {
    const { user } = await open();
    await user.click(link("Moyenne"));
    // Une notion d'un autre parcours s'ouvre ici aussi, et le dit.
    await user.click(await screen.findByRole("link", { name: "accord majeur" }));
    expect(address()).toBe("/parcours/a/notions/30");
    expect(screen.getByText(/dans Guitare$/)).toBeVisible();
    await back();
    expect(address()).toBe("/parcours/a/notions/5");
    // La précédente et la suivante prennent sa place : « retour » n'y repasse pas.
    await user.click(screen.getByRole("link", { name: "Notion précédente : Division" }));
    expect(address()).toBe("/parcours/a/notions/4");
    expect(screen.getByRole("link", { name: "Notion suivante : Moyenne" })).toBeVisible();
    expect(screen.getByRole("link", { name: "Notion précédente : Addition" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Le chemin" }));
    await waitFor(() => expect(address()).toBe(LESSON));
    expect(path()).toBeVisible();
    // Le clavier n'est pas perdu avec la fiche.
    expect(screen.getByRole("heading", { level: 2, name: /3.notions/ })).toHaveFocus();
  });

  it("écrit au tuteur à la place de la personne, qui envoie elle-même", async () => {
    const { user, asked } = await open("/parcours/a/notions/5");
    await user.type(composer(), "Je bloque.");
    await user.click(await screen.findByRole("button", { name: "Interroge-moi dessus" }));
    expect(composer()).toHaveValue("Je bloque.\nInterroge-moi sur «\u00a0Moyenne\u00a0».");
    expect(address()).toBe(LESSON);
    expect(asked.some(({ what }) => what.startsWith("POST"))).toBe(false);
  });

  it("dit qu'elle n'existe pas", async () => {
    await open("/parcours/a/notions/99");
    expect(await screen.findByText("Cette notion n’existe pas, ou plus.")).toBeVisible();
  });
});

describe("sur un téléphone", () => {
  it("le chemin est derrière un bouton, et monte par-dessus la leçon", async () => {
    setWide(false);
    const { user } = await open();
    expect(screen.queryByRole("list", { name: "Notions apprises" })).toBeNull();
    await user.click(screen.getByRole("link", { name: /3.notions/ }));
    expect(address()).toBe("/parcours/a/notions");
    const sheet = screen.getByRole("dialog", { name: "Le chemin" });
    await user.click(link("Moyenne", sheet));
    expect(screen.getByRole("dialog", { name: "Fiche" })).toBeVisible();
    await back();
    expect(address()).toBe("/parcours/a/notions");
    await user.click(link("Moyenne", screen.getByRole("dialog")));
    await user.click(screen.getByRole("button", { name: "Le chemin" }));
    await waitFor(() => expect(address()).toBe("/parcours/a/notions"));
    await user.click(link("Moyenne", screen.getByRole("dialog")));
    // Fermer revient à la leçon d'un coup, sans repasser par le chemin.
    await user.click(screen.getByRole("button", { name: "Fermer" }));
    await waitFor(() => expect(address()).toBe(LESSON));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("une fiche ouverte d'un mot de la leçon mène au chemin", async () => {
    setWide(false);
    const { user } = await open();
    await user.click(link("Moyenne", screen.getByRole("main")));
    await user.click(screen.getByRole("button", { name: "Le chemin" }));
    expect(address()).toBe("/parcours/a/notions");
    await back();
    expect(address()).toBe(LESSON);
  });

  it("une fiche ouverte directement se ferme sur sa leçon", async () => {
    setWide(false);
    const { user } = await open("/parcours/a/notions/5");
    await user.click(screen.getByRole("button", { name: "Fermer" }));
    expect(address()).toBe(LESSON);
  });
});
