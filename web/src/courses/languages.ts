import type { Language } from "../api/types";

/** Les langues d'un parcours, chacune dans la sienne. */
export const LANGUAGES: Record<Language, string> = {
  fr: "Français",
  en: "English",
  es: "Español",
  de: "Deutsch",
  it: "Italiano",
  pt: "Português",
  nl: "Nederlands",
  pl: "Polski",
  ru: "Русский",
  uk: "Українська",
  ar: "العربية",
  tr: "Türkçe",
  zh: "中文",
  ja: "日本語",
};

const isKnown = (language: string): language is Language => Object.hasOwn(LANGUAGES, language);

/** La première des langues du navigateur que le tuteur parle. */
export const browserLanguage = (): Language => navigator.languages.map((tag) => tag.slice(0, 2).toLowerCase()).find(isKnown) ?? "fr";
