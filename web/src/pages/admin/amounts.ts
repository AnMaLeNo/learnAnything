import { NBSP, number } from "../../lib/text";

/** Un nombre écrit à la main, avec une virgule ou un point : « 5,50 ». Vide : `null`. Autre chose, ou négatif : `undefined`. */
export function readAmount(text: string): number | null | undefined {
  const typed = text.trim().replace(",", ".");
  if (!typed) return null;
  const amount = Number(typed);
  return Number.isFinite(amount) && amount >= 0 ? amount : undefined;
}

/** Comme on le tape : « 5,5 », vide pour rien. */
export const writeAmount = (amount: number | null): string => (amount === null ? "" : String(amount).replace(".", ","));

export const dollars = (amount: number): string => `${amount.toLocaleString("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}${NBSP}$`;
export const minutes = (amount: number): string => `${number(amount)}${NBSP}min`;
