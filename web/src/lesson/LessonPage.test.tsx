import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Message, Page } from "../api/types";
import { address, composer, cut, No, opened, read, said, sendButton, tell, visit, wait } from "../test/app";
import { course, DAY, failure, learned, learner, MINUTE, NOON, notion, tutor } from "../test/factory";
import { FakeLine } from "../test/line";

const LESSON = "/parcours/a";
const QUESTION = tutor(1, "## Moyenne\n\nOn partage.\n\n> [!question]\n> La moyenne de 4 et 6 ?");
const starters = () => within(screen.getByRole("list", { name: "Débuts de réponse", hidden: true })).queryAllByRole("button");
const ORDER = "POST /courses/a/messages";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true, now: NOON });
});
afterEach(() => vi.useRealTimers());

describe("la discussion", () => {
  it("montre ce qui s'est dit, et ce qui a été appris", async () => {
    await visit({ at: LESSON, notions: [notion(1, "Moyenne")], entries: [QUESTION, learner(2, "5"), tutor(3, "C'est **juste**."), learned(4, 1, "Moyenne")] });
    expect(screen.getByRole("note", { name: "À toi" })).toHaveTextContent("La moyenne de 4 et 6");
    expect(said()).toEqual(["5"]);
    expect(screen.getByText("juste").tagName).toBe("STRONG");
    expect(screen.getByRole("link", { name: "Notion apprise : Moyenne" })).toHaveAttribute("href", "/parcours/a/notions/1");
    expect(screen.getByText("Aujourd’hui")).toBeVisible();
  });

  it("écrit la réponse à mesure, sans marque nue, et sans refaire ce qui est déjà affiché", async () => {
    await visit({ at: LESSON, entries: [QUESTION, learner(2, "5")], turn: { since: NOON, text: "" } });
    expect(screen.getByText("Le tuteur réfléchit")).toBeVisible();
    expect(sendButton()).toBeDisabled();
    await tell({ type: "text", text: "C'est **jus" });
    const strong = screen.getByText("jus");
    expect(strong.tagName).toBe("STRONG");
    await tell({ type: "text", text: "te** : $x" });
    await tell({ type: "entry", entry: tutor(3, "C'est **juste** : $x$.") });
    // Le message fini prend la place de celui qui s'écrivait : c'est le même élément.
    expect(screen.getByText("juste")).toBe(strong);
    await tell({ type: "turn", turn: null });
    expect(screen.queryByText("Le tuteur réfléchit")).toBeNull();
  });

  it("montre la notion apprise à sa place dans le message, dès que sa ligne est entière", async () => {
    await visit({ at: LESSON, entries: [QUESTION, learner(2, "5")], turn: { since: NOON, text: "C'est juste.\n\n> [!appris] Moy" } });
    const juste = screen.getByText("C'est juste.");
    expect(screen.queryByText(/Moy$/)).toBeNull();
    await tell({ type: "text", text: "enne\n" });
    // Sa fiche n'est pas encore là : la pastille n'y mène pas.
    expect(screen.getByLabelText("Notion apprise : Moyenne").tagName).toBe("P");
    await tell({ type: "notion", notion: notion(1, "Moyenne") }, { type: "text", text: "\n## Carré\n\nMul" });
    expect(screen.getByRole("link", { name: "Notion apprise : Moyenne" })).toHaveAttribute("href", "/parcours/a/notions/1");
    expect(screen.getByRole("heading", { level: 2, name: "Carré" })).toBeVisible();
    expect(screen.getByRole("heading", { level: 2, name: /1.notion/ })).toBeVisible();
    await tell({ type: "entry", entry: tutor(3, "C'est juste.\n\n> [!appris] Moyenne\n\n## Carré\n\nMultiplier.") }, { type: "turn", turn: null });
    expect(screen.getByText("C'est juste.")).toBe(juste);
    expect(screen.getByText("Multiplier.")).toBeVisible();
    expect(screen.getAllByRole("link", { name: "Notion apprise : Moyenne" })).toHaveLength(1);
  });

  it("garde le premier message à sa place quand il est fini", async () => {
    await visit({ at: LESSON, entries: [], turn: { since: NOON, text: "On commence.\n\n## Add" } });
    const start = screen.getByText("On commence.");
    expect(screen.getByText("Aujourd’hui")).toBeVisible();
    await tell({ type: "entry", entry: tutor(1, "On commence.\n\n## Addition") }, { type: "turn", turn: null });
    expect(screen.getByText("On commence.")).toBe(start);
    expect(screen.getAllByText("Aujourd’hui")).toHaveLength(1);
  });

  it("va chercher ce qui précède quand on remonte", async () => {
    let deliver: (page: Page) => void = () => undefined;
    const { asked } = await visit({
      at: LESSON,
      entries: [learner(5, "la suite"), tutor(6, "Oui.")],
      earlier: true,
      routes: { "GET /courses/a/entries?before=5": () => new Promise((resolve) => (deliver = resolve)) },
    });
    await waitFor(() => expect(asked.map(({ what }) => what)).toContain("GET /courses/a/entries?before=5"));
    await act(async () => deliver({ entries: [QUESTION, learner(2, "le début")], earlier: false }));
    await waitFor(() => expect(said()).toEqual(["le début", "la suite"]));
    expect(asked.filter(({ what }) => what.includes("entries"))).toHaveLength(1);
  });

  it("dit comment ça marche, dans le premier parcours seulement", async () => {
    const courses = [course("a"), course("b", { createdAt: NOON })];
    await visit({ at: LESSON, courses, entries: [QUESTION] });
    expect(screen.getByRole("list", { name: "Comment ça marche" })).toBeVisible();
    await visit({ at: "/parcours/b", courses, entries: [QUESTION] });
    expect(screen.queryByRole("list", { name: "Comment ça marche" })).toBeNull();
  });
});

describe("envoyer", () => {
  it("ne se fait que par le bouton : Entrée va à la ligne", async () => {
    const { user, asked } = await visit({ at: LESSON, entries: [QUESTION] });
    await user.type(composer(), "4 + 6 = 10{Enter}10 / 2 = 5{Control>}{Enter}{/Control}");
    expect(composer()).toHaveValue("4 + 6 = 10\n10 / 2 = 5");
    expect(asked.some(({ what }) => what === ORDER)).toBe(false);
    await user.click(sendButton());
    expect(asked.at(-1)).toEqual({ what: ORDER, body: { text: "4 + 6 = 10\n10 / 2 = 5", key: expect.any(String) } });
    expect(composer()).toHaveValue("");
  });

  it("montre le message tout de suite, une seule fois quand le flux le rapporte", async () => {
    const { user, asked } = await visit({ at: LESSON, entries: [QUESTION] });
    await user.type(composer(), "5");
    await user.click(sendButton());
    expect(said()).toEqual(["5"]);
    const bubble = screen.getByText("5");
    const { key } = asked.at(-1)!.body as Message;
    await tell({ type: "entry", entry: learner(2, "5", key) }, { type: "turn", turn: { since: NOON, text: "" } });
    expect(said()).toEqual(["5"]);
    expect(screen.getByText("5")).toBe(bubble);
  });

  it("se fait aussi sans https, où le navigateur prête moins d'outils", async () => {
    const getRandomValues = crypto.getRandomValues.bind(crypto);
    vi.stubGlobal("crypto", { getRandomValues });
    const { user, asked } = await visit({ at: LESSON, entries: [QUESTION] });
    await user.type(composer(), "5");
    await user.click(sendButton());
    expect(asked.at(-1)).toEqual({ what: ORDER, body: { text: "5", key: expect.stringMatching(/^[0-9a-f]{32}$/) } });
  });

  it("garde un message refusé, et le renvoie avec la même clé", async () => {
    const { user, asked, server } = await visit({ at: LESSON, entries: [QUESTION], routes: { [ORDER]: new No(503, "unavailable", "L'appli redémarre.") } });
    await user.type(composer(), "5");
    await user.click(sendButton());
    expect(await screen.findByText("L’appli redémarre.")).toBeVisible();
    delete server.routes[ORDER];
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    const [first, second] = asked.filter(({ what }) => what === ORDER).map(({ body }) => body as Message);
    expect(second).toEqual(first);
    expect(screen.queryByText("L’appli redémarre.")).toBeNull();
  });

  it("le rend à la saisie, à la suite de ce qu'on y a écrit depuis", async () => {
    const { user } = await visit({ at: LESSON, entries: [QUESTION], routes: { [ORDER]: new No(400, "invalid", "C'est trop long.") } });
    await user.type(composer(), "5");
    await user.click(sendButton());
    await screen.findByText("C’est trop long.");
    await user.type(composer(), "En fait,");
    // Tant qu'il attend, un autre ne peut pas prendre sa place.
    expect(sendButton()).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Modifier" }));
    expect(composer()).toHaveValue("En fait,\n5");
    expect(said()).toEqual([]);
  });

  it("repart tout seul quand la liaison revient", async () => {
    const { user, asked, server } = await visit({ at: LESSON, entries: [QUESTION] });
    server.isDown = true;
    await cut();
    await user.type(composer(), "5");
    await user.click(sendButton());
    expect(await screen.findByText("Le serveur ne répond pas.")).toBeVisible();
    server.isDown = false;
    await wait(2000);
    await tell(opened([], { follows: true }));
    await waitFor(() => expect(asked.filter(({ what }) => what === ORDER)).toHaveLength(1));
    expect(screen.queryByText("Le serveur ne répond pas.")).toBeNull();
  });

  it("repart tout seul après une coupure trop courte pour rompre le flux, une seule fois et avec la même clé", async () => {
    const { user, asked, server } = await visit({ at: LESSON, entries: [QUESTION] });
    server.isDown = true;
    await user.type(composer(), "5");
    await user.click(sendButton());
    expect(await screen.findByText("Le serveur ne répond pas.")).toBeVisible();
    const { key } = JSON.parse(localStorage.getItem("envoi:a")!) as Message;
    server.isDown = false;
    await act(async () => window.dispatchEvent(new Event("online")));
    expect(FakeLine.all).toHaveLength(2);
    await tell(opened([], { follows: true }));
    await tell({ type: "entry", entry: learner(2, "5", key) });
    await tell(opened([], { follows: true }));
    expect(asked.filter(({ what }) => what === ORDER)).toEqual([{ what: ORDER, body: { text: "5", key } }]);
    expect(said()).toEqual(["5"]);
    expect(screen.queryByText("Le serveur ne répond pas.")).toBeNull();
  });

  it("repart tout seul s'il s'est perdu pendant que la liaison se rétablissait", async () => {
    const { user, asked, server } = await visit({ at: LESSON, entries: [QUESTION], routes: { [ORDER]: () => new Promise(() => undefined) } });
    await user.type(composer(), "5");
    await user.click(sendButton());
    // Le réseau lâche sans le dire : la ligne se tait, la page en ouvre une autre.
    await wait(13_000);
    expect(FakeLine.all).toHaveLength(2);
    await tell(opened([], { follows: true }));
    delete server.routes[ORDER];
    await wait(8000);
    const [first, ...others] = asked.filter(({ what }) => what === ORDER);
    expect(others).toEqual([first]);
    expect(screen.queryByText("Le serveur ne répond pas.")).toBeNull();
  });

  it("n'attend pas sans fin une réponse qui ne viendra pas", async () => {
    const { user } = await visit({ at: LESSON, entries: [QUESTION], routes: { [ORDER]: () => new Promise(() => undefined) } });
    await user.type(composer(), "5");
    await user.click(sendButton());
    await wait(19_000);
    expect(screen.getByText("Le tuteur réfléchit")).toBeVisible();
    await wait(1500);
    expect(screen.getByText("Le serveur ne répond pas.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Réessayer" })).toBeEnabled();
  });

  it("oublie un message que le serveur avait bien reçu, même si sa réponse s'est perdue", async () => {
    const { user, server } = await visit({ at: LESSON, entries: [QUESTION] });
    let key = "";
    server.routes[ORDER] = (message: Message) => {
      key = message.key;
      throw new TypeError("Failed to fetch");
    };
    await user.type(composer(), "5");
    await user.click(sendButton());
    await screen.findByText("Le serveur ne répond pas.");
    await tell({ type: "entry", entry: learner(2, "5", key) });
    expect(said()).toEqual(["5"]);
    expect(screen.queryByText("Le serveur ne répond pas.")).toBeNull();
  });
});

describe("ce qui n'est pas parti", () => {
  it("est gardé parcours par parcours, même si la page se ferme", async () => {
    const courses = [course("a"), course("b")];
    const { user } = await visit({ at: LESSON, courses, entries: [QUESTION] });
    await user.type(composer(), "Je crois que");
    await visit({ at: "/parcours/b", courses, entries: [QUESTION] });
    expect(composer()).toHaveValue("");
    await visit({ at: LESSON, courses, entries: [QUESTION] });
    expect(composer()).toHaveValue("Je crois que");
  });
});

describe("les débuts de phrase", () => {
  it("s'écrivent dans la saisie, et disparaissent dès qu'on écrit", async () => {
    const { user, asked } = await visit({ at: LESSON, entries: [QUESTION] });
    expect(starters().map(read)).toEqual(["Je connais déjà", "Je n’ai pas compris", "Un autre exemple"]);
    await user.click(screen.getByRole("button", { name: "Je n’ai pas compris" }));
    expect(composer()).toHaveValue("Je n’ai pas compris ");
    expect(screen.queryByRole("list", { name: "Débuts de réponse" })).toBeNull();
    expect(asked.some(({ what }) => what === ORDER)).toBe(false);
  });

  it("proposent de reprendre le fil après un jour sans venir, dans la langue du parcours", async () => {
    const old = { ...QUESTION, at: NOON - DAY - MINUTE };
    await visit({ at: LESSON, entries: [old] });
    expect(starters().map(read)[0]).toBe("Rappelle-moi où on en était");
    await visit({ at: LESSON, courses: [course("a", { language: "ru" })], entries: [old] });
    expect(starters().map(read)[0]).toBe("Напомни, где мы остановились");
  });

  it("se cachent tant que ce n'est pas à la personne de répondre", async () => {
    await visit({ at: LESSON, entries: [QUESTION, learner(2, "5")], turn: { since: NOON, text: "" } });
    expect(screen.getByRole("list", { name: "Débuts de réponse", hidden: true })).toHaveClass("invisible");
  });
});

describe("quand le tuteur ne répond pas", () => {
  it("dit pourquoi, quand réessayer, et relance", async () => {
    const { user, asked } = await visit({ at: LESSON, entries: [learner(1, "5"), failure(2, "Trop de monde lui parle.", NOON + 90 * MINUTE)] });
    const alert = screen.getByRole("alert");
    expect(read(alert)).toContain("Trop de monde lui parle. Il revient vers 13 h 30.");
    await user.click(within(alert).getByRole("button", { name: "Réessayer" }));
    expect(asked.at(-1)!.what).toBe("POST /courses/a/retry");
    await tell({ type: "dropped", entry: 2 }, { type: "turn", turn: { since: NOON, text: "" } });
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("Le tuteur réfléchit")).toBeVisible();
  });

  it("ne dit plus quand il revient, une fois l'heure passée", async () => {
    await visit({ at: LESSON, entries: [learner(1, "5"), failure(2, "Trop de monde lui parle.", NOON - MINUTE)] });
    expect(read(screen.getByRole("alert"))).toBe("Trop de monde lui parle.Réessayer");
  });

  it("propose de réessayer même quand rien ne dit ce qui s'est passé", async () => {
    await visit({ at: LESSON, entries: [learner(1, "5")] });
    expect(within(screen.getByRole("alert")).getByRole("button", { name: "Réessayer" })).toBeEnabled();
    await visit({ at: LESSON, entries: [] });
    expect(screen.getByRole("alert")).toHaveTextContent("Le tuteur n’a pas répondu.");
  });

  it("laisse écrire autre chose, et montre les deux messages à la suite", async () => {
    const { user, asked } = await visit({ at: LESSON, entries: [learner(1, "5"), failure(2, "Raté.")] });
    await user.type(composer(), "ou plutôt 6");
    await user.click(sendButton());
    const { key } = asked.at(-1)!.body as Message;
    await tell({ type: "dropped", entry: 2 }, { type: "entry", entry: learner(3, "ou plutôt 6", key) }, { type: "turn", turn: { since: NOON, text: "" } });
    expect(said()).toEqual(["5", "ou plutôt 6"]);
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

it("à la limite du mois, laisse tout relire et n'écrit plus", async () => {
  await visit({ at: LESSON, me: { tutor: { used: 1, exhausted: true } }, entries: [learner(1, "5"), failure(2, "Raté.")] });
  expect(await screen.findByText(/Il revient le 1er janvier/)).toBeVisible();
  expect(screen.queryByRole("textbox", { name: "Ta réponse" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Réessayer" })).toBeNull();
});

describe("la liaison", () => {
  it("ne dit qu'elle est perdue que si ça dure, et reprend sans rien perdre", async () => {
    await visit({ at: LESSON, entries: [QUESTION, learner(2, "5")], turn: { since: NOON, text: "C'est ju" } });
    vi.stubGlobal("fetch", async () => {
      throw new TypeError("Failed to fetch");
    });
    await cut();
    await wait(2500);
    expect(screen.queryByText("Connexion perdue, on réessaie…")).toBeNull();
    await wait(1000);
    expect(screen.getByText("Connexion perdue, on réessaie…")).toBeVisible();
    // Ce qu'on avait reste sous les yeux.
    expect(screen.getByText(/C'est ju/)).toBeVisible();
    vi.stubGlobal("fetch", async (path: string, { signal }: RequestInit) => new Response(new FakeLine(path, signal).body));
    await wait(8000);
    expect(FakeLine.last.after).toBe(2);
    await tell(opened([tutor(3, "C'est juste.")], { follows: true, earlier: true }));
    expect(screen.queryByText("Connexion perdue, on réessaie…")).toBeNull();
    expect(screen.getByText("C'est juste.")).toBeVisible();
    expect(said()).toEqual(["5"]);
  });

  it("se ferme quand on quitte la leçon", async () => {
    const { user } = await visit({ at: LESSON, entries: [QUESTION] });
    await user.click(screen.getByRole("link", { name: "Mes parcours" }));
    expect(address()).toBe("/parcours");
    expect(FakeLine.last.isClosed).toBe(true);
  });

  it("s'ouvre sur ce qu'on avait quitté, le temps que le flux le complète", async () => {
    const { user } = await visit({ at: LESSON, entries: [QUESTION] });
    await user.click(screen.getByRole("link", { name: "Mes parcours" }));
    fireEvent.click(await screen.findByRole("link", { name: "Parcours a" }));
    expect(screen.getByRole("note", { name: "À toi" })).toBeVisible();
    await waitFor(() => expect(FakeLine.last.after).toBe(1));
  });
});
