import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Trash2 } from "lucide-react";
import { useState } from "react";
import { useLocation, useNavigate, useParams } from "react-router";
import { api, brief } from "../api/client";
import { forgetCourse, putCourse, useCourses } from "../api/queries";
import type { Course } from "../api/types";
import { Page, Section } from "../app/Frame";
import { places } from "../app/places";
import { useOccupied } from "../app/upToDate";
import { Button, ButtonLink } from "../components/Button";
import { Confirm } from "../components/Dialog";
import { Loaded } from "../components/Loaded";
import { Notice } from "../components/Notice";
import { forgetDrafts } from "../lesson/drafts";
import { counted, quoted } from "../lib/text";
import { type Answers, CourseFields } from "./CourseFields";

export function SettingsPage() {
  const { course: id } = useParams();
  const courses = useCourses();
  return (
    <Page title="Modifier ce parcours">
      <Loaded query={courses}>
        {(all) => {
          const course = all.find((one) => one.id === id);
          return course ? <Settings key={course.id} course={course} hasOthers={all.length > 1} /> : <Gone />;
        }}
      </Loaded>
    </Page>
  );
}

const Gone = () => (
  <div className="grid justify-items-start gap-4">
    <p>Ce parcours n’existe pas, ou plus.</p>
    <ButtonLink to={places.courses}>Mes parcours</ButtonLink>
  </div>
);

function Settings({ course, hasOthers }: { course: Course; hasOthers: boolean }) {
  const client = useQueryClient();
  const leave = useLeave(places.lesson(course.id));
  const [before] = useState((): Answers => ({ goal: course.goal, start: course.start ?? "", name: course.name, language: course.language }));
  const [answers, setAnswers] = useState(before);
  const save = useMutation({
    mutationFn: (form: Parameters<typeof api.saveCourse>[1]) => api.saveCourse(course.id, form),
    onSuccess: (saved) => {
      putCourse(client, saved);
      leave();
    },
  });
  useOccupied(answers !== before);

  return (
    <>
      <CourseFields answers={answers} onChange={setAnswers} hasOthers={hasOthers} action="Enregistrer" busy={save.isPending} error={save.error} onSubmit={save.mutate}>
        <Button look="quiet" onClick={leave}>
          Annuler
        </Button>
      </CourseFields>
      <p className="mt-4 text-small text-soft">Le tuteur en tient compte dès sa prochaine réponse. Ce que tu as appris reste.</p>
      <Removal course={course} />
    </>
  );
}

/** Revient d'où l'on vient ; à défaut, à la leçon. */
function useLeave(fallback: string) {
  const navigate = useNavigate();
  const { key } = useLocation();
  return () => void (key === "default" ? navigate(fallback, { replace: true }) : navigate(-1));
}

function Removal({ course }: { course: Course }) {
  const client = useQueryClient();
  const navigate = useNavigate();
  const [isAsking, setAsking] = useState(false);
  const remove = useMutation({
    mutationFn: () => api.removeCourse(course.id),
    onSuccess: () => {
      forgetDrafts(course.id);
      void navigate(places.courses, { replace: true });
      forgetCourse(client, course.id);
    },
    onSettled: () => setAsking(false),
  });
  return (
    <Section title="Supprimer ce parcours" className="mt-14 border-t border-line pt-8">
      <p className="text-soft">
        Toute la discussion sera effacée, avec{" "}
        {course.notions > 0 && (
          <>
            <strong className="font-strong text-ink">{course.notions > 1 ? `ses ${counted(course.notions, "notion")}` : "sa notion"}</strong> et{" "}
          </>
        )}
        ce que tu y as dicté.
      </p>
      {remove.error && (
        <Notice tone="bad" className="mt-4">
          {brief(remove.error)}
        </Notice>
      )}
      <Button look="danger" icon={Trash2} onClick={() => setAsking(true)} className="mt-4">
        Supprimer…
      </Button>
      {isAsking && (
        <Confirm title={`Supprimer ${quoted(course.name)} ?`} action="Supprimer pour de bon" busy={remove.isPending} onConfirm={remove.mutate} onClose={() => setAsking(false)}>
          <p>
            {course.notions > 0 ? (
              <>
                Tu vas perdre <strong className="font-strong">{counted(course.notions, "notion apprise", "notions apprises")}</strong> et toute la discussion.
              </>
            ) : (
              "Tu vas perdre toute la discussion."
            )}{" "}
            On ne pourra pas revenir en arrière.
          </p>
        </Confirm>
      )}
    </Section>
  );
}
