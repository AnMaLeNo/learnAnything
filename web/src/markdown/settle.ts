import { callout, closes, fence } from "./reading";

// Pendant que le tuteur écrit, son message s'arrête n'importe où : au milieu d'une formule, d'un dessin, d'un mot en gras.
// Montrer ces morceaux tels quels ferait clignoter des dollars et des étoiles. `settle` rend le texte tel qu'on peut le
// montrer : ce qui n'est pas fini attend, ou se ferme.

/** Le langage du bloc de code qui remplace un dessin pas encore fini. Il ne contient que son cadre (`viewBox`). */
export const COMING = "dessin-en-cours";

/** Ce qui précède le contenu d'une ligne : des retraits, et les `>` d'une citation. */
const PREFIX = /^(?:\s|>)*/;
/** Une ligne qui n'est encore que des signes : un titre, une puce, un filet, un encadré qui s'annoncent. */
const ANNOUNCED = /^(?:#{1,6}|[-+*=_~`|:$]+|\d{1,9}[.)]|\[(?:![a-z]*\]?)?)?\s*$/i;
/** Une ligne qui commence un bloc : rien d'ouvert avant elle ne s'y continue. */
const STARTS_BLOCK = /^(?:#{1,6}\s|[-+*]\s|\d{1,9}[.)]\s|\|)/;
/** Un `$` qui n'ouvre pas une formule, même si rien ne l'a encore dit : « $20 ou », ou plus long qu'aucune formule. */
const PRICE = /^\$(?:\d[\d.,]*\s+\p{L}{2}|[^]{160})/u;

const prefix = (line: string): string => PREFIX.exec(line)![0];
const content = (line: string): string => line.slice(prefix(line).length);

type Block = { start: number; kind: "drawing" | "formula" | "code"; isClosedBy: (line: string) => boolean };

/** Le bloc de plusieurs lignes que cette ligne ouvre : du code, un dessin, une formule. */
function opened(line: string, start: number): Block | null {
  const code = fence(line);
  if (code) {
    const kind = code.language === "svg" ? "drawing" : code.language === "math" ? "formula" : "code";
    return { start, kind, isClosedBy: (line) => closes(code, line) };
  }
  return /^\$\$[^$]*$/.test(line) ? { start, kind: "formula", isClosedBy: (line) => line.includes("$$") } : null;
}

export function settle(text: string): string {
  const lines = text.split("\n");
  // Le nom d'une notion apprise ne se montre qu'entier.
  if (callout(lines.at(-1)!, "appris") !== null) lines.pop();
  let block: Block | null = null;
  /** La première ligne après le dernier bloc fini. */
  let free = 0;
  for (const [i, line] of lines.entries()) {
    if (!block) block = opened(content(line), i);
    else if (block.isClosedBy(content(line))) {
      block = null;
      free = i + 1;
    }
  }
  if (!block) return finished(lines, free).join("\n");
  const before = finished(lines.slice(0, block.start), free);
  if (block.kind === "formula") return before.join("\n");
  if (block.kind === "drawing") {
    const quote = prefix(lines[block.start]!);
    // Annoncé une fois son cadre connu, un instant plus tard : sa place ne changera plus.
    const box = /viewBox=["']([\d\s.,-]+)["']/.exec(lines.slice(block.start).join("\n"))?.[1];
    return box ? [...lines.slice(0, block.start), `${quote}\`\`\`${COMING}`, quote + box, `${quote}\`\`\``].join("\n") : before.join("\n");
  }
  // La fermeture du bloc qui s'annonce n'est pas du code.
  return lines.slice(0, ANNOUNCED.test(content(lines.at(-1)!)) ? -1 : undefined).join("\n");
}

/** Des lignes sans bloc ouvert, dont les premières, jusqu'à `free`, sont finies : reste à finir la dernière. */
function finished(lines: string[], free: number): string[] {
  let end = lines.length;
  while (end > free && ANNOUNCED.test(content(lines[end - 1]!))) end -= 1;
  // Une ligne de tableau toute seule n'est encore que des barres.
  const isRow = (i: number) => i >= free && content(lines[i] ?? "").startsWith("|");
  if (isRow(end - 1) && !isRow(end - 2)) end -= 1;
  if (end <= free) return lines.slice(0, end);

  // Un mot en gras, une formule peuvent courir sur plusieurs lignes, pas d'un bloc à l'autre.
  let start = end - 1;
  while (start > free && !STARTS_BLOCK.test(content(lines[start]!)) && content(lines[start - 1]!)) start -= 1;
  return [...lines.slice(0, start), finish(lines.slice(start, end).join("\n"))];
}

type Marks = { marks: string; at: number };

const CLOSINGS: Record<string, string> = { $$: "$$", "\\(": "\\)", "\\[": "\\]", $: "$" };

const isSpace = (char: string | undefined) => char === undefined || /\s/.test(char);
const isWord = (char: string | undefined) => char !== undefined && /[\p{L}\p{N}]/u.test(char);

/** Juste après la fin de la formule qui s'ouvre à cette place ; `null` si elle n'est pas encore là. */
function endOfFormula(text: string, opening: string, at: number): number | null {
  const closing = CLOSINGS[opening]!;
  for (let i = at + opening.length; i < text.length; i += 1) {
    if (text.startsWith(closing, i)) return i + closing.length;
    if (text[i] === "\\") i += 1;
  }
  return null;
}

/** Ferme le gras, l'italique et le code encore ouverts ; retire une formule et un lien pas finis. */
function finish(text: string): string {
  const open: Marks[] = [];
  let i = 0;
  while (i < text.length) {
    const rest = text.slice(i);
    const char = text[i]!;
    const opening = Object.keys(CLOSINGS).find((marks) => rest.startsWith(marks));
    // Les règles d'un `$` seul sont celles de `formulas.ts`.
    if (opening && !(opening === "$" && rest.length > 1 && isSpace(rest[1]))) {
      const end = endOfFormula(text, opening, i);
      if (end === null && !PRICE.test(rest)) return close(text.slice(0, i), open);
      const isPrice = end === null || (opening === "$" && (isSpace(text[end - 2]) || /\d/.test(text[end] ?? "")));
      i = isPrice ? i + 1 : end;
    } else if (char === "\\") {
      if (rest.length === 1) return close(text.slice(0, i), open);
      i += 2;
    } else if (char === "`") {
      const marks = /^`+/.exec(rest)![0];
      const end = text.indexOf(marks, i + marks.length);
      if (end === -1) return close(text, [...open, { marks, at: i }]);
      i = end + marks.length;
    } else if (char === "[") {
      const link = /^\[([^[\]]*)(?:\]?$|\]\([^)]*$)/.exec(rest);
      if (link) return close(text.slice(0, i) + link[1]!, open);
      i += 1;
    } else if (char === "*" || char === "_" || char === "~") {
      const marks = rest.slice(0, rest.length - rest.replace(/^(.)\1*/, "").length);
      meet(open, { marks, at: i }, text);
      i += marks.length;
    } else {
      i += 1;
    }
  }
  return close(text, open);
}

/** Des étoiles : elles ferment celles qui sont ouvertes, s'ouvrent à leur tour, ou ne sont que des étoiles. */
function meet(open: Marks[], { marks, at }: Marks, text: string) {
  const before = text[at - 1];
  const after = text[at + marks.length];
  const last = open.at(-1);
  if (last?.marks[0] === marks[0] && !isSpace(before)) {
    if (marks.length >= last!.marks.length) open.pop();
    // `**gras*` : la première des deux qui ferment ; l'autre arrive.
    else if (after === undefined) last!.marks = last!.marks.slice(marks.length);
    return;
  }
  // Une étoile suivie d'un espace est une puce ; « x_1 » n'ouvre rien ; un seul « ~ » veut dire « environ ».
  if (isSpace(after) && after !== undefined) return;
  if ((marks[0] === "_" && isWord(before)) || marks === "~") return;
  open.push({ marks, at });
}

function close(text: string, open: Marks[]): string {
  let kept = text.trimEnd();
  for (const { marks, at } of open.toReversed()) {
    // Rien n'est encore écrit derrière elles : elles attendent.
    if (kept.length <= at + marks.length) kept = kept.slice(0, at).trimEnd();
    else kept += marks;
  }
  return kept;
}
