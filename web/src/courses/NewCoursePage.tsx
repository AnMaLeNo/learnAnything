import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useNavigate } from "react-router";
import { api } from "../api/client";
import { putCourse, useCourses, useMe } from "../api/queries";
import type { Course, Me } from "../api/types";
import { Page } from "../app/Frame";
import { places } from "../app/places";
import { useOccupied } from "../app/upToDate";
import { Loaded } from "../components/Loaded";
import { Mark } from "../components/Mark";
import { Notice } from "../components/Notice";
import { recall, remember } from "../lib/memory";
import { calendarDay } from "../lib/time";
import { type Answers, CourseFields } from "./CourseFields";
import { browserLanguage } from "./languages";

/**
 * Où est gardé ce qu'une personne a commencé à remplir : coller une offre de stage, puis perdre la page, ce serait recommencer.
 * Elle n'est peut-être pas seule à se servir de ce navigateur : chacun retrouve ce qui est à lui.
 */
const draftOf = ({ email }: Me) => `nouveau-parcours:${email}`;

const blank = (): Answers => ({ goal: "", start: "", name: "", language: browserLanguage() });
const isBlank = ({ goal, start, name }: Answers) => !goal && !start && !name;

export function NewCoursePage() {
  const courses = useCourses();
  const me = useMe();
  return (
    <Page title="Commencer un parcours">
      <Loaded query={courses}>{(all) => <Loaded query={me}>{(learner) => <NewCourse key={learner.email} me={learner} courses={all} />}</Loaded>}</Loaded>
    </Page>
  );
}

function NewCourse({ me, courses }: { me: Me; courses: Course[] }) {
  const client = useQueryClient();
  const navigate = useNavigate();
  const kept = draftOf(me);
  const [answers, setAnswers] = useState((): Answers => ({ ...blank(), ...(JSON.parse(recall(kept) ?? "{}") as Partial<Answers>) }));

  const create = useMutation({
    mutationFn: api.createCourse,
    onSuccess: (course) => {
      remember(kept, null);
      putCourse(client, course);
      void navigate(places.lesson(course.id), { replace: true });
    },
  });
  // Le brouillon est gardé, mais la page ne change pas sous les doigts.
  useOccupied(!isBlank(answers));

  return (
    <>
      {courses.length === 0 && <Introduction />}
      {me.tutor.exhausted && (
        <Notice className="mb-8">
          Tu as utilisé tout ton tuteur de ce mois-ci&nbsp;: un nouveau parcours pourra commencer {calendarDay(me.renewsOn)}.
        </Notice>
      )}
      <CourseFields
        answers={answers}
        onChange={(next) => {
          setAnswers(next);
          remember(kept, isBlank(next) ? null : JSON.stringify(next));
        }}
        hasOthers={courses.length > 0}
        action="Commencer"
        busy={create.isPending}
        error={create.error}
        onSubmit={create.mutate}
      />
    </>
  );
}

/** Ce qu'est learnAnything, à la première visite. */
const Introduction = () => (
  <div className="-mt-1 mb-10 flex gap-4 rounded-2xl bg-green-tint px-5 py-4.5">
    <Mark className="mt-0.5 size-8 shrink-0 text-green" />
    <p className="font-book text-[1.0625rem] leading-relaxed">
      Ici, un tuteur t’apprend ce que tu veux en partant de presque zéro. Il t’explique une seule notion à la fois, avec celles que tu connais déjà, et tu lui réponds avec tes mots.
      Chaque notion comprise s’ajoute à ton chemin, jusqu’à ton objectif.
    </p>
  </div>
);
