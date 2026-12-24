import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { address, No, read, visit } from "../test/app";
import { admin, course, DAY, NOON, notion, person } from "../test/factory";

beforeEach(() => void vi.useFakeTimers({ shouldAdvanceTime: true, now: NOON }));

describe("mes notions", () => {
  const courses = [course("a", { name: "Statistiques" }), course("b", { name: "Guitare" })];
  const notions = [notion(1, "Écart-type", { learnedAt: NOON - 3 * DAY }), notion(2, "Accord", { course: "b", learnedAt: NOON - 60_000 }), notion(3, "Moyenne", { learnedAt: NOON - 30_000 })];

  it("les range par jour, tous parcours confondus, la dernière en tête", async () => {
    await visit({ at: "/notions", courses, notions });
    expect(screen.getAllByRole("heading", { level: 2 }).map(read)).toEqual(["Aujourd’hui", "Lundi 21 décembre"]);
    expect(screen.getAllByRole("listitem").map(read)).toEqual(["MoyenneStatistiques", "AccordGuitare", "Écart-typeStatistiques"]);
    expect(screen.getByRole("link", { name: "Accord" })).toHaveAttribute("href", "/parcours/b/notions/2");
  });

  it("se cherchent, par leur nom ou celui du parcours", async () => {
    const { user } = await visit({ at: "/notions", courses, notions });
    const search = screen.getByRole("searchbox");
    await user.type(search, "ecart");
    await waitFor(() => expect(screen.getAllByRole("listitem").map(read)).toEqual(["Écart-typeStatistiques"]));
    await user.clear(search);
    await user.type(search, "guitare");
    await waitFor(() => expect(screen.getAllByRole("listitem").map(read)).toEqual(["AccordGuitare"]));
  });

  it("dit ce qui viendra ici, tant qu'il n'y a rien", async () => {
    await visit({ at: "/notions" });
    expect(await screen.findByText(/Chaque notion que tu comprends/)).toBeVisible();
  });
});

describe("mon compte", () => {
  it("dit où en sont les deux limites, et ce que l'appli garde", async () => {
    await visit({ at: "/compte" });
    expect(await screen.findByText("lea@exemple.fr")).toBeVisible();
    expect(screen.getByRole("link", { name: "Me déconnecter" })).toHaveAttribute("href", "https://auth.exemple.fr/sortir");
    expect(screen.getAllByRole("meter").map((gauge) => gauge.getAttribute("aria-valuetext")!.replaceAll("\u00a0", " "))).toEqual(["38 % de ton mois", "12 min sur 60"]);
    expect(read(screen.getByText(/repartent de zéro/))).toBe("Tes limites repartent de zéro le 1er janvier.");
    expect(screen.queryByRole("link", { name: /La gestion/ })).toBeNull();
  });

  it("dit ce que l'appli garde, chez qui ça passe, et qui peut le voir", async () => {
    const kept = async (change = {}) => {
      await visit({ at: "/compte", me: change });
      return read(await screen.findByRole("region", { name: "Ce que l’appli garde" }));
    };
    const guest = await kept();
    for (const fact of ["part chez Anthropic", "part chez Google", "elle peut tout lire, et écouter les voix gardées", "Il reste ton adresse, ce que tu as consommé et les pannes rencontrées"])
      expect(guest).toContain(fact);
    // Elle le sait : c'est sa machine.
    const owner = await kept({ owner: true });
    expect(owner).toContain("part chez Google");
    expect(owner).not.toContain("La personne qui tient le site");
    const silent = await kept({ dictation: { state: "off", backAt: null, minutes: 0, limit: null } });
    expect(silent).toContain("elle peut tout lire. ");
    expect(silent).not.toMatch(/Google|voix|dict/);
  });

  it("dit quand revient une dictée en pause", async () => {
    await visit({ at: "/compte", me: { dictation: { state: "paused", backAt: new Date(2026, 11, 25, 9, 0).getTime(), minutes: 12, limit: 60 } } });
    expect(read(await screen.findByText(/En pause/))).toBe("En pause : elle revient demain vers 9 h.");
  });

  it("d'un propriétaire, n'a pas de limite, et mène à la gestion", async () => {
    await visit({ at: "/compte", me: { owner: true, signOut: null, tutor: { used: null, exhausted: false }, dictation: { state: "ready", backAt: null, minutes: 41, limit: null } } });
    expect(await screen.findByText("Tu n’as pas de limite.")).toBeVisible();
    expect(screen.getByRole("link", { name: /La gestion/ })).toHaveAttribute("href", "/gestion");
    // Le serveur est à lui seul : il n'est connecté nulle part.
    expect(screen.queryByText("lea@exemple.fr")).toBeNull();
    expect(screen.queryByRole("meter")).toBeNull();
  });
});

describe("la gestion", () => {
  const people = [person(1, "ada@exemple.fr", { owner: true, dollars: 3.48 }), person(2, "lea@exemple.fr", { limits: { tutor: 10, dictation: null } })];
  const open = (change = {}, routes = {}) => visit({ at: "/gestion", me: { owner: true }, routes: { "GET /admin": admin({ people, ...change }), ...routes } });
  const limits = (name: string) => within(screen.getByRole("form", { name }));

  it("n'existe que pour le propriétaire", async () => {
    await visit({ at: "/gestion" });
    await waitFor(() => expect(address()).not.toBe("/gestion"));
  });

  it("change les limites d'une personne ; un champ vide reprend celle de tout le monde", async () => {
    const { user, asked } = await open();
    await screen.findByRole("heading", { level: 3, name: "lea@exemple.fr" });
    const lea = limits("Les limites de lea@exemple.fr");
    expect(lea.getByLabelText("Limite de tuteur")).toHaveValue("10");
    expect(lea.getByLabelText("Limite de dictée")).toHaveValue("");
    expect(lea.getByLabelText("Limite de dictée")).toHaveAttribute("placeholder", "60");
    expect(lea.queryByRole("button")).toBeNull();
    await user.clear(lea.getByLabelText("Limite de tuteur"));
    await user.type(lea.getByLabelText("Limite de dictée"), "7,5");
    await user.click(lea.getByRole("button", { name: "Enregistrer" }));
    expect(asked.find(({ what }) => what.startsWith("PUT"))).toEqual({ what: "PUT /admin/people/2/limits", body: { tutor: null, dictation: 7.5 } });
  });

  it("n'enregistre pas n'importe quoi, et dit pourquoi le serveur refuse", async () => {
    const { user } = await open({}, { "PUT /admin/limits": new No(400, "invalid", "Une limite ne peut pas être si grande.") });
    await screen.findByRole("heading", { level: 3, name: "lea@exemple.fr" });
    const common = limits("Les limites de tout le monde");
    const tutor = common.getByLabelText("Limite de tuteur");
    await user.type(tutor, " euros");
    expect(common.getByRole("button", { name: "Enregistrer" })).toBeDisabled();
    // Celles de tout le monde ne peuvent pas être vides : rien ne les remplacerait.
    await user.clear(tutor);
    expect(common.getByRole("button", { name: "Enregistrer" })).toBeDisabled();
    await user.type(tutor, "9999");
    await user.click(common.getByRole("button", { name: "Enregistrer" }));
    expect(await common.findByRole("alert")).toHaveTextContent("Une limite ne peut pas être si grande.");
  });

  it("se lit mois par mois, avec ce qui n'a pas marché", async () => {
    const incident = { id: 1, at: NOON - DAY, what: "tutor", person: "lea@exemple.fr", detail: "529 Overloaded" } as const;
    const { user } = await open({ incidents: [incident] }, { "GET /admin?month=2026-11": admin({ month: "2026-11", people: [] }) });
    expect(await screen.findByText("529 Overloaded")).toBeVisible();
    await user.selectOptions(screen.getByRole("combobox", { name: "Mois" }), "novembre 2026");
    expect(await screen.findByText("Rien ce mois-ci.")).toBeVisible();
    expect(screen.getByRole("link", { name: "auth.exemple.fr" })).toHaveAttribute("href", "https://auth.exemple.fr");
  });
});
