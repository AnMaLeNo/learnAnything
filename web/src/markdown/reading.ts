// Le peu de Markdown qu'on lit ligne à ligne, comme le fait le serveur (`markdown.rs`) : les blocs de code, les titres, les
// encadrés du tuteur.

/** La ligne qui ouvre un bloc de code : ses marques, et son langage. */
type Fence = { marks: string; language: string };

/** « ```code``` » sur une seule ligne n'ouvre rien. */
export function fence(line: string): Fence | null {
  const [, marks, rest] = /^\s*(`{3,}|~{3,})(.*)$/.exec(line) ?? [];
  if (marks === undefined || rest === undefined || (marks.startsWith("`") && rest.includes("`"))) return null;
  return { marks, language: rest.trim().split(/\s/)[0]! };
}

/** Cette ligne ferme-t-elle le bloc que ces marques ont ouvert ? Elle en porte au moins autant, et rien d'autre. */
export function closes({ marks }: Fence, line: string): boolean {
  const found = line.trim();
  return found.length >= marks.length && found === marks[0]!.repeat(found.length);
}

/** Les lignes d'un texte, chacune avec : est-elle dans un bloc de code ? */
export function readLines(text: string): { line: string; isCode: boolean }[] {
  let open: Fence | null = null;
  return text.split("\n").map((line) => {
    const before = open;
    if (!open) open = fence(line);
    else if (closes(open, line)) open = null;
    return { line, isCode: before !== null || open !== null };
  });
}

/** Le texte d'un titre de ce rang : `## La division ##`. Des dièses à la fin le ferment s'ils en sont séparés : « C# » est un nom. */
export function heading(line: string, depth: number): string | null {
  const marks = `${"#".repeat(depth)} `;
  if (!line.startsWith(marks)) return null;
  return line.slice(marks.length).trim().replace(/\s+#+$/, "").replace(/^\*+|\*+$/g, "").trim() || null;
}

/** Ce qui suit la marque d'un encadré, `> [!marque]`, sur sa ligne ; `null` si ce n'en est pas un. */
export function callout(line: string, mark: string): string | null {
  const [, name, rest] = /^\s*>\s*\[!([^\]]*)\](.*)$/.exec(line) ?? [];
  return name?.trim().toLowerCase() === mark ? rest!.trim() : null;
}

/** Un titre de notion, sans les espaces en trop : c'est ainsi que deux titres se comparent. */
export const tidy = (title: string): string => title.trim().split(/\s+/).join(" ");

/** Un morceau d'un message du tuteur : du texte, ou une notion qu'il y déclare apprise, seule sur sa ligne. */
type Part = { key: string } & ({ kind: "text"; text: string } | { kind: "learned"; title: string });

export function partsOf(message: string): Part[] {
  const parts: Part[] = [];
  let lines: string[] = [];
  const endText = () => {
    const text = lines.join("\n");
    if (text.trim()) parts.push({ key: `texte-${parts.length}`, kind: "text", text });
    lines = [];
  };
  for (const { line, isCode } of readLines(message)) {
    const title = isCode ? null : callout(line, "appris");
    if (title === null) {
      lines.push(line);
      continue;
    }
    endText();
    const declared = tidy(title.replace(/^\*+|\*+$/g, ""));
    // Sans titre, ce n'est rien.
    if (declared) parts.push({ key: `appris-${parts.length}`, kind: "learned", title: declared });
  }
  endText();
  return parts;
}
