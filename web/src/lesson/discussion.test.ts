import { describe, expect, it } from "vitest";
import type { Entry, Live } from "../api/types";
import { failure, learned, learner, notion, tutor } from "../test/factory";
import { currentTitle, type Discussion, isBetweenNotions, receive, UNKNOWN, withEarlier } from "./discussion";

const open = (entries: Entry[], change: Partial<Discussion> = {}): Discussion => ({ isKnown: true, entries, earlier: false, turn: null, ...change });
const opened = (entries: Entry[], { earlier = false, follows = false, turn = null }: { earlier?: boolean; follows?: boolean; turn?: Discussion["turn"] } = {}): Live => ({
  type: "opened",
  page: { entries, earlier },
  follows,
  turn,
});
const ids = ({ entries }: Discussion) => entries.map(({ id }) => id);
const after = (discussion: Discussion, ...events: Live[]) => events.reduce(receive, discussion);

describe("la discussion, à mesure que le flux arrive", () => {
  it("commence par ce que donne le serveur", () => {
    const discussion = receive(UNKNOWN, opened([tutor(4, "Bonjour")], { earlier: true, turn: { since: 0, text: "Voi" } }));
    expect(discussion).toEqual({ isKnown: true, entries: [tutor(4, "Bonjour")], earlier: true, turn: { since: 0, text: "Voi" } });
  });

  it("suit une réponse : elle s'écrit, finit, et une autre peut suivre dans le même tour", () => {
    const start = after(open([learner(1, "5")]), { type: "turn", turn: { since: 0, text: "" } }, { type: "text", text: "C'est " }, { type: "text", text: "juste." });
    expect(start.turn?.text).toBe("C'est juste.");
    const written = after(start, { type: "entry", entry: tutor(2, "C'est juste.") });
    expect(ids(written)).toEqual([1, 2]);
    expect(written.turn).toEqual({ since: 0, text: "" });
    const pill = after(written, { type: "text", text: "## Sui" }, { type: "entry", entry: learned(3, 1, "Moyenne") });
    expect(pill.turn?.text).toBe("## Sui");
    expect(after(pill, { type: "turn", turn: null }).turn).toBeNull();
  });

  it("reprend le message à son début quand le tuteur le recommence", () => {
    const writing = open([learner(1, "5")], { turn: { since: 0, text: "C'est ju" } });
    expect(after(writing, { type: "turn", turn: { since: 0, text: "" } }, { type: "text", text: "Oui" }).turn?.text).toBe("Oui");
  });

  it("ne garde pas deux fois le même élément", () => {
    const discussion = open([learner(1, "5")]);
    expect(after(discussion, { type: "entry", entry: learner(1, "5") })).toBe(discussion);
  });

  it("retire une réponse échouée qu'on relance", () => {
    expect(ids(after(open([learner(1, "5"), failure(2, "Raté.")]), { type: "dropped", entry: 2 }))).toEqual([1]);
  });

  it("laisse les notions à d'autres", () => {
    const discussion = open([learner(1, "5")]);
    expect(after(discussion, { type: "notion", notion: notion(1, "Moyenne") })).toBe(discussion);
  });
});

describe("après une coupure", () => {
  it("complète ce que la page avait, sans perte ni doublon", () => {
    const before = open([tutor(1, "a"), learner(2, "b")], { turn: { since: 0, text: "à moitié" } });
    const resumed = receive(before, opened([tutor(3, "c")], { follows: true, earlier: true, turn: { since: 5, text: "neuf" } }));
    expect(ids(resumed)).toEqual([1, 2, 3]);
    expect(resumed.turn).toEqual({ since: 5, text: "neuf" });
    // Ce que le serveur dit d'« avant » porte sur ses éléments, pas sur les nôtres.
    expect(resumed.earlier).toBe(false);
  });

  it("repart à neuf si l'élément qu'elle avait n'est plus là : un autre écran a relancé la réponse échouée", () => {
    const before = open([learner(1, "a"), failure(2, "Raté.")]);
    const replaced = receive(before, opened([learner(1, "a"), tutor(3, "c")], { earlier: true }));
    expect(ids(replaced)).toEqual([1, 3]);
    expect(replaced.earlier).toBe(true);
  });

  it("reçoit ce qui précède, sans répéter ce qu'elle a", () => {
    const fuller = withEarlier(open([tutor(5, "e")], { earlier: true }), { entries: [tutor(3, "c"), tutor(5, "e")], earlier: false });
    expect(ids(fuller)).toEqual([3, 5]);
    expect(fuller.earlier).toBe(false);
  });
});

describe("la notion en cours", () => {
  const at = (entries: Entry[], { text, learned = [] }: { text?: string; learned?: string[] } = {}) =>
    currentTitle(
      open(entries, { turn: text === undefined ? null : { since: 0, text } }),
      learned.map((title, i) => notion(i + 1, title)),
    );
  const MEAN = tutor(1, "On commence.\n\n## Moyenne\n\nPartager.\n\n### Un détail\n\n```\n## du code\n```");

  it("est le dernier titre que le tuteur a écrit, même quelques messages plus tôt", () => {
    expect(at([MEAN])).toBe("Moyenne");
    expect(at([MEAN, learner(2, "?"), tutor(3, "Autrement dit…")])).toBe("Moyenne");
    expect(at([MEAN, learner(2, "5"), tutor(3, "Juste.\n\n> [!appris] Moyenne\n\n## Carré\n\nMultiplier.")])).toBe("Carré");
    expect(at([])).toBeNull();
  });

  it("n'est plus rien une fois apprise, jusqu'à la suivante", () => {
    const done = [MEAN, learner(2, "5"), tutor(3, "Juste.\n\n> [!appris] Moyenne")];
    expect(at(done, { learned: ["Moyenne "] })).toBeNull();
    expect(at(done, { learned: ["Moyenne"], text: "## Carr" })).toBeNull();
    expect(at(done, { learned: ["Moyenne"], text: "## Carré\n" })).toBe("Carré");
  });

  it("s'annonce entre la notion apprise et le titre de la suivante", () => {
    const writing = (text: string) => isBetweenNotions(open([MEAN], { turn: { since: 0, text } }));
    expect(writing("Juste.\n")).toBe(false);
    expect(writing("Juste.\n> [!appris] Moyenne\n")).toBe(true);
    expect(isBetweenNotions(open([MEAN]))).toBe(false);
  });
});
