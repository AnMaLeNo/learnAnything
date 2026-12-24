import type { Language } from "../api/types";
import { NBSP } from "../lib/text";

/** Ce qu'un appui écrit à la place de la personne, dans la langue de son parcours : c'est elle qui parle au tuteur. */
type Phrases = {
  known: string;
  lost: string;
  example: string;
  /** Après un jour sans venir. */
  resume: string;
  explain: (notion: string) => string;
  quiz: (notion: string) => string;
};

const PHRASES: Record<Language, Phrases> = {
  fr: {
    known: "Je connais déjà",
    lost: "Je n’ai pas compris",
    example: "Un autre exemple",
    resume: "Rappelle-moi où on en était",
    explain: (notion) => `Réexplique-moi «${NBSP}${notion}${NBSP}».`,
    quiz: (notion) => `Interroge-moi sur «${NBSP}${notion}${NBSP}».`,
  },
  en: {
    known: "I already know this",
    lost: "I didn’t understand",
    example: "Another example",
    resume: "Remind me where we were",
    explain: (notion) => `Explain “${notion}” to me again.`,
    quiz: (notion) => `Quiz me on “${notion}”.`,
  },
  es: {
    known: "Esto ya lo sé",
    lost: "No lo he entendido",
    example: "Otro ejemplo",
    resume: "Recuérdame dónde estábamos",
    explain: (notion) => `Vuelve a explicarme «${notion}».`,
    quiz: (notion) => `Hazme preguntas sobre «${notion}».`,
  },
  de: {
    known: "Das kenne ich schon",
    lost: "Das habe ich nicht verstanden",
    example: "Noch ein Beispiel",
    resume: "Wo waren wir stehen geblieben?",
    explain: (notion) => `Erkläre mir „${notion}“ noch einmal.`,
    quiz: (notion) => `Frag mich zu „${notion}“ ab.`,
  },
  it: {
    known: "Lo so già",
    lost: "Non ho capito",
    example: "Un altro esempio",
    resume: "Ricordami dove eravamo rimasti",
    explain: (notion) => `Rispiegami «${notion}».`,
    quiz: (notion) => `Interrogami su «${notion}».`,
  },
  pt: {
    known: "Já sei isto",
    lost: "Não entendi",
    example: "Outro exemplo",
    resume: "Onde é que estávamos?",
    explain: (notion) => `Explica-me «${notion}» outra vez.`,
    quiz: (notion) => `Faz-me perguntas sobre «${notion}».`,
  },
  nl: {
    known: "Dat weet ik al",
    lost: "Ik heb het niet begrepen",
    example: "Nog een voorbeeld",
    resume: "Waar waren we gebleven?",
    explain: (notion) => `Leg “${notion}” nog eens uit.`,
    quiz: (notion) => `Overhoor me over “${notion}”.`,
  },
  pl: {
    known: "Już to znam",
    lost: "Nie rozumiem",
    example: "Jeszcze jeden przykład",
    resume: "Przypomnij mi, na czym skończyliśmy",
    explain: (notion) => `Wyjaśnij mi jeszcze raz „${notion}”.`,
    quiz: (notion) => `Przepytaj mnie z tematu „${notion}”.`,
  },
  ru: {
    known: "Я это уже знаю",
    lost: "Мне непонятно",
    example: "Ещё один пример",
    resume: "Напомни, где мы остановились",
    explain: (notion) => `Объясни мне ещё раз «${notion}».`,
    quiz: (notion) => `Проверь меня по теме «${notion}».`,
  },
  uk: {
    known: "Я це вже знаю",
    lost: "Мені незрозуміло",
    example: "Ще один приклад",
    resume: "Нагадай, де ми зупинилися",
    explain: (notion) => `Поясни мені ще раз «${notion}».`,
    quiz: (notion) => `Перевір мене з теми «${notion}».`,
  },
  ar: {
    known: "أعرف هذا من قبل",
    lost: "لم أفهم",
    example: "مثال آخر",
    resume: "ذكّرني أين توقفنا",
    explain: (notion) => `اشرح لي «${notion}» مرة أخرى.`,
    quiz: (notion) => `اختبرني في «${notion}».`,
  },
  tr: {
    known: "Bunu zaten biliyorum",
    lost: "Anlamadım",
    example: "Bir örnek daha",
    resume: "Nerede kaldığımızı hatırlat",
    explain: (notion) => `“${notion}” konusunu bana tekrar açıkla.`,
    quiz: (notion) => `Beni “${notion}” konusunda sına.`,
  },
  zh: {
    known: "这个我已经会了",
    lost: "我没听懂",
    example: "再举一个例子",
    resume: "提醒我上次讲到哪里了",
    explain: (notion) => `再给我讲一遍“${notion}”。`,
    quiz: (notion) => `考考我“${notion}”。`,
  },
  ja: {
    known: "それはもう知っています",
    lost: "よくわかりませんでした",
    example: "もう一つ例をください",
    resume: "どこまで進んだか教えてください",
    explain: (notion) => `「${notion}」をもう一度説明してください。`,
    quiz: (notion) => `「${notion}」について問題を出してください。`,
  },
};

export const phrasesIn = (language: Language): Phrases => PHRASES[language];
