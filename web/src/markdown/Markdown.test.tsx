import { render, screen, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router";
import { describe, expect, it } from "vitest";
import type { Notion } from "../api/types";
import { notion } from "../test/factory";
import { lexicon } from "./lexicon";
import { Markdown } from "./Markdown";
import { settle } from "./settle";

const MEAN = notion(3, "Moyenne");
const NEGATIVE = notion(2, "Nombres négatifs", { course: "b" });

/** Montre un texte du tuteur dans la leçon du parcours « a ». */
function show(text: string, { notions = [MEAN, NEGATIVE], except }: { notions?: Notion[]; except?: number } = {}) {
  const { container } = render(
    <MemoryRouter initialEntries={["/parcours/a"]}>
      <Routes>
        <Route path="/parcours/:course" element={<Markdown text={text} language="fr" lexicon={lexicon(notions, "a")} except={except} />} />
      </Routes>
    </MemoryRouter>,
  );
  return container.querySelector<HTMLElement>(".prose")!;
}

/** Le texte lu, sans les espaces insécables, qui ne se voient pas dans un essai. */
const read = (element: Element) => element.textContent.replace(/[\u00a0\u202f]/g, " ").trim();
const links = () => screen.queryAllByRole("link").map((link) => `${link.textContent} ${link.getAttribute("href")}`);

describe("un texte du tuteur", () => {
  it("n'interprète aucun HTML", () => {
    const prose = show('Un <b onclick="x()">mot</b> et <img src=x onerror=alert(1)>.\n\n<script>alert(1)</script>');
    expect(prose.querySelector("b, img, script")).toBeNull();
    expect(prose).toHaveTextContent('<b onclick="x()">mot</b>');
  });

  it("va à la ligne où le tuteur y va, et dans une case de tableau avec <br>", () => {
    const prose = show("3 × 2 = 6\n4 × 2 = 8\n\n| a |\n|---|\n| un<br>deux |");
    expect(prose.querySelectorAll("p > br")).toHaveLength(1);
    expect(prose.querySelectorAll("td > br")).toHaveLength(1);
    expect(prose.querySelector(".wide-table > table")).not.toBeNull();
  });

  it("garde un signe double avec le mot qui le précède", () => {
    expect(show("Combien ? Voici : « deux » !").textContent).toBe("Combien\u202f? Voici\u00a0: «\u00a0deux\u00a0»\u202f!");
  });

  it("donne à chaque bloc son sens de lecture", () => {
    const prose = show("مرحبا\n\n- واحد\n\nBonjour $x$");
    expect([...prose.children].map((block) => block.getAttribute("dir"))).toEqual(["auto", "auto", "auto"]);
    expect(prose.querySelector(".katex")?.parentElement).toHaveAttribute("dir", "ltr");
  });
});

describe("une formule", () => {
  it("s'écrit dans la phrase, et tient à sa ponctuation", () => {
    const prose = show("Ainsi ($x$), puis $y$ ? Et $z$ aussi.");
    const held = [...prose.querySelectorAll(".hold")];
    expect(held.map((hold) => [hold.firstChild?.textContent, hold.lastChild?.textContent])).toEqual([
      ["(", "),"],
      [expect.stringContaining("y"), "\u202f?"],
    ]);
    expect(prose.querySelectorAll(".katex")).toHaveLength(3);
  });

  it("s'affiche au centre quand elle est seule, d'où que viennent ses signes", () => {
    expect(show("$$a = b$$").querySelectorAll(".katex-display")).toHaveLength(1);
    expect(show("$$\na = b\n$$").querySelectorAll(".katex-display")).toHaveLength(1);
    expect(show("\\[a = b\\]").querySelectorAll(".katex-display")).toHaveLength(1);
  });

  it("illisible, se montre comme elle est écrite", () => {
    const prose = show("Soit $\\frac{1$ donc.");
    expect(prose.querySelector(".katex-error")).toHaveTextContent("\\frac{1");
  });

  it("laisse les prix tranquilles", () => {
    expect(read(show("Un livre à 10 $ et 20 $."))).toBe("Un livre à 10 $ et 20 $.");
  });
});

describe("la question", () => {
  it("est dans son encadré, avec ses formules", () => {
    show("Voilà.\n\n> [!question]\n> Combien font $2 + 3$ ?\n> Et pourquoi ?");
    const question = screen.getByRole("note", { name: "À toi" });
    expect(question).toHaveTextContent("Et pourquoi");
    expect(question.querySelector(".katex")).not.toBeNull();
    expect(question).not.toHaveTextContent("[!question]");
  });

  it("n'est pas n'importe quelle citation", () => {
    const prose = show("> Une citation.");
    expect(prose.querySelector("blockquote")).toHaveTextContent("Une citation.");
    expect(screen.queryByRole("note")).toBeNull();
  });
});

describe("un dessin", () => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 340 120"><title>Trois amis partagent</title><text>3 < 5 & 2</text><script>alert(1)</script></svg>';

  it("est une image, qui porte son titre et garde sa place", () => {
    const prose = show(`Regarde :\n\n\`\`\`svg\n${svg}\n\`\`\``);
    const image = screen.getByRole("img", { name: "Trois amis partagent" });
    expect(image).toHaveAttribute("src", expect.stringMatching(/^data:image\/svg\+xml,%3Csvg/));
    expect(decodeURIComponent(image.getAttribute("src")!)).toContain("3 &lt; 5 &amp; 2");
    expect([image.getAttribute("width"), image.getAttribute("height")]).toEqual(["340", "120"]);
    expect(prose.querySelector("svg.drawing, script")).toBeNull();
  });

  it("illisible, se dit", () => {
    show("```svg\nrien\n```");
    expect(screen.getByText(/illisible/)).toBeVisible();
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("s'annonce tant qu'il s'écrit, à la place qu'il prendra", () => {
    show(settle(`Regarde :\n\n\`\`\`svg\n${svg.slice(0, 90)}`));
    expect(screen.getByText("Un dessin arrive…")).toHaveStyle({ aspectRatio: "340 / 120" });
  });
});

describe("les notions apprises", () => {
  it("s'ouvrent depuis leur nom, la première fois, sans quitter ce parcours", () => {
    show("La moyenne, puis **la moyenne** d'un nombre négatif.");
    expect(links()).toEqual(["moyenne /parcours/a/notions/3", "nombre négatif /parcours/a/notions/2"]);
  });

  it("ne sont des liens ni dans un titre, ni dans une formule, du code ou un lien", () => {
    const prose = show("## Moyenne\n\n$\\text{moyenne}$, `moyenne`, [la moyenne](https://exemple.fr).\n\n```\nmoyenne\n```");
    expect(links()).toEqual(["la moyenne https://exemple.fr"]);
    expect(within(prose).getByRole("heading", { level: 2 })).toHaveTextContent("Moyenne");
  });

  it("ne renvoient pas vers la fiche qu'on lit", () => {
    show("La moyenne et un nombre négatif.", { except: 3 });
    expect(links()).toEqual(["nombre négatif /parcours/a/notions/2"]);
  });
});
