import { describe, expect, it } from "vitest";
import { callout, heading, partsOf, readLines } from "./reading";

const MESSAGE = `C'est juste : il reste 32 visiteurs.

> [!appris] Soustraction

## Division

Partager.

\`\`\`
> [!appris] du code
\`\`\`

> [!question]
> Combien par caisse ?`;

it("sait où sont les blocs de code", () => {
  const covered = (text: string) => readLines(text).map(({ isCode }) => Number(isCode)).join("");
  expect(covered("a\n```svg\n<svg>\n```\nb")).toBe("01110");
  // Un bloc plus long en contient un plus court.
  expect(covered("````\n```\n````\nb")).toBe("1110");
  expect(covered("~~~\n```\n~~~\nb")).toBe("1110");
  expect(covered("```code``` sur une ligne\nb")).toBe("00");
});

it("lit un titre sans ses marques", () => {
  expect([heading("## La division", 2), heading("## **Note** ##", 2), heading("## C#", 2)]).toEqual(["La division", "Note", "C#"]);
  expect([heading("### Un détail", 2), heading("##collé", 2), heading("## ", 2)]).toEqual([null, null, null]);
});

it("reconnaît un encadré à sa marque", () => {
  expect(callout("> [!appris] La pente ", "appris")).toBe("La pente");
  expect(callout(" >[!Question]", "question")).toBe("");
  expect(callout("> [!question] Combien ?", "appris")).toBeNull();
  expect(callout("> Une citation", "question")).toBeNull();
});

describe("les morceaux d'un message", () => {
  const read = (message: string) => partsOf(message).map((part) => (part.kind === "text" ? part.text.trim() : `[${part.title}]`));

  it("le coupent à chaque notion déclarée apprise", () => {
    const [before, after] = MESSAGE.split("\n\n> [!appris] Soustraction\n\n");
    expect(read(MESSAGE)).toEqual([before, "[Soustraction]", after]);
    expect(read("> [!appris] **Addition**\n> [!appris]  La   pente")).toEqual(["[Addition]", "[La pente]"]);
    expect(read("> [!appris]\nSuite.")).toEqual(["Suite."]);
  });

  it("gardent leur place quand le message s'allonge", () => {
    const keys = (message: string) => partsOf(message).map(({ key }) => key);
    expect(keys("Juste.")).toEqual(["texte-0"]);
    expect(keys("Juste.\n> [!appris] A\n## B")).toEqual(["texte-0", "appris-1", "texte-2"]);
  });
});
