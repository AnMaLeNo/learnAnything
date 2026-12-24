import type { FormEvent, ReactNode } from "react";
import { brief } from "../api/client";
import type { CourseForm, Language } from "../api/types";
import { Button } from "../components/Button";
import { Field, Input, Select, TextArea } from "../components/Field";
import { Notice } from "../components/Notice";
import { LANGUAGES } from "./languages";

/** Ce que la personne écrit ; un champ laissé vide est vide, pas absent. */
export type Answers = { goal: string; start: string; name: string; language: Language };

const formOf = ({ goal, start, name, language }: Answers): CourseForm => ({ goal: goal.trim(), start: start.trim() || null, name: name.trim() || null, language });

type CourseFieldsProps = {
  answers: Answers;
  onChange: (answers: Answers) => void;
  /** Elle a d'autres parcours, dont le tuteur connaît les notions. */
  hasOthers: boolean;
  /** Le geste, sur le bouton. */
  action: string;
  busy: boolean;
  error: Error | null;
  onSubmit: (form: CourseForm) => void;
  /** Les autres gestes, à côté du principal. */
  children?: ReactNode;
};

/** Les quatre questions d'un parcours, dans l'ordre où elles viennent. Rien n'y est rempli d'avance, que la langue. */
export function CourseFields({ answers, onChange, hasOthers, action, busy, error, onSubmit, children }: CourseFieldsProps) {
  const set = (change: Partial<Answers>) => onChange({ ...answers, ...change });
  function submit(event: FormEvent) {
    event.preventDefault();
    if (answers.goal.trim() && !busy) onSubmit(formOf(answers));
  }
  return (
    <form onSubmit={submit} className="grid gap-8">
      <Field
        isQuestion
        label={<>Qu’est-ce que tu veux apprendre&nbsp;?</>}
        hint={<>Avec tes mots, ou colle un texte entier&nbsp;: une offre de stage, le sujet d’un projet, le programme d’un examen.</>}
      >
        <TextArea value={answers.goal} onChange={(goal) => set({ goal })} required rows={3} className="min-h-28" />
      </Field>
      <Field
        isQuestion
        isOptional
        label={<>Par où commencer&nbsp;?</>}
        hint={
          <>
            Laisse vide si tu ne sais pas&nbsp;: le tuteur part de la première brique qui te manque.
            {hasOthers && " Il connaît déjà les notions de tes autres parcours."}
          </>
        }
      >
        <TextArea value={answers.start} onChange={(start) => set({ start })} rows={1} />
      </Field>
      <div className="grid gap-8 wide:grid-cols-[1fr_1.4fr] wide:gap-6">
        <Field isQuestion label={<>Dans quelle langue&nbsp;?</>}>
          <Select value={answers.language} onChange={(language) => set({ language: language as Language })}>
            {Object.entries(LANGUAGES).map(([code, name]) => (
              <option key={code} value={code} lang={code}>
                {name}
              </option>
            ))}
          </Select>
        </Field>
        <Field isQuestion isOptional label="Son nom, court">
          <Input value={answers.name} onChange={(name) => set({ name })} maxLength={80} dir="auto" placeholder="Sinon, le début de l’objectif" />
        </Field>
      </div>
      {error && <Notice tone="bad">{brief(error)}</Notice>}
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" look="primary" busy={busy} disabled={!answers.goal.trim()}>
          {action}
        </Button>
        {children}
      </div>
    </form>
  );
}
