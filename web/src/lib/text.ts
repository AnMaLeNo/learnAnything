/** Un espace insécable : devant « : », « ; », « ? », « ! » et « % », dans les guillemets, entre un nombre et son unité. */
export const NBSP = "\u00a0";

/** Une phrase, avec les espaces et les apostrophes d'un texte français : celles du serveur, et celles qu'on écrit dans le code. */
export const french = (sentence: string): string =>
  sentence
    .replace(/ ([:;?!»%])/g, `${NBSP}$1`)
    .replaceAll("« ", `«${NBSP}`)
    .replace(/(\p{L})'(?=[\p{L}«])/gu, "$1’");

/** Un nom entre guillemets. */
export const quoted = (name: string): string => `«${NBSP}${name}${NBSP}»`;

/** « 1 notion », « 3 notions ». En français, le pluriel commence à deux. */
export const counted = (count: number, one: string, many = `${one}s`): string => `${count}${NBSP}${count > 1 ? many : one}`;

/** Un nombre écrit à la française, avec au plus tant de décimales : « 5,5 ». */
export const number = (value: number, digits = 0): string => value.toLocaleString("fr-FR", { maximumFractionDigits: digits });

/** Une part, de 0 à 1 : « 38 % ». Ni « 0 % » quand on a commencé, ni « 100 % » quand il en reste. */
export function percent(part: number): string {
  const rounded = Math.round(part * 100);
  return `${part > 0 && part < 1 ? Math.min(99, Math.max(1, rounded)) : rounded}${NBSP}%`;
}

/** Sans accents ni majuscules : ce qu'on compare quand on cherche. */
export const plain = (text: string): string => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Tous les mots cherchés sont-ils dans ces textes ? */
export function matches(query: string, ...texts: string[]): boolean {
  const text = plain(texts.join(" "));
  return plain(query)
    .split(/\s+/)
    .every((word) => text.includes(word));
}
