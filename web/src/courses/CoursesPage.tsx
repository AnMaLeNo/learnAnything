import { PenLine, Plus, Settings2 } from "lucide-react";
import { Link, Navigate } from "react-router";
import { useCourses } from "../api/queries";
import type { Awaiting, Course } from "../api/types";
import { Page } from "../app/Frame";
import { places } from "../app/places";
import { ButtonLink, IconLink } from "../components/Button";
import { Loaded } from "../components/Loaded";
import { cx } from "../lib/classes";
import { useNow } from "../lib/now";
import { counted, french } from "../lib/text";
import { ago, onDay } from "../lib/time";
import { Title } from "../markdown/Title";

export function CoursesPage() {
  const courses = useCourses();
  return (
    <Page
      title="Mes parcours"
      action={
        <ButtonLink to={places.newCourse} look="primary" icon={Plus}>
          Nouveau parcours
        </ButtonLink>
      }
    >
      <Loaded query={courses}>
        {(all) =>
          all.length === 0 ? (
            <Navigate to={places.newCourse} replace />
          ) : (
            <ul className="grid gap-3.5">
              {all.map((course) => (
                <CourseCard key={course.id} course={course} />
              ))}
            </ul>
          )
        }
      </Loaded>
    </Page>
  );
}

function CourseCard({ course }: { course: Course }) {
  const { id, name, goal, notions, latest, awaiting, language, createdAt, activeAt } = course;
  const now = useNow();
  return (
    <li className="relative rounded-2xl border border-line bg-paper px-5 pt-4 pb-4.5 transition-colors hover:border-edge">
      <div className="flex items-start gap-3">
        <h2 dir="auto" className="min-w-0 flex-1 font-book text-heading wrap-anywhere">
          {/* Toute la carte mène à la leçon ; ses réglages sont posés par-dessus. */}
          <Link to={places.lesson(id)} className="after:absolute after:inset-0 after:rounded-2xl">
            {name}
          </Link>
        </h2>
        <IconLink label={`Modifier ${name}`} icon={Settings2} size={19} to={places.settings(id)} className="relative -mt-1 -mr-2" />
      </div>
      <p dir="auto" lang={language} className="mt-1 line-clamp-2 text-soft wrap-anywhere">
        {french(goal)}
      </p>
      <p className="mt-3 text-small">
        {notions === 0 ? (
          <span className="text-soft">Aucune notion pour l’instant</span>
        ) : (
          <>
            <span className="font-strong text-green">{counted(notions, "notion")}</span>
            {latest && (
              <span className="wrap-anywhere text-soft">
                {french(notions > 1 ? ", la dernière : " : " : ")}
                <Title>{latest}</Title>
              </span>
            )}
          </>
        )}
      </p>
      <p className="mt-2.5 flex flex-wrap items-center gap-x-4 gap-y-1.5 text-tiny text-soft">
        <State awaiting={awaiting} />
        <span className="whitespace-nowrap">Commencé {onDay(createdAt, now)}</span>
        <span className="whitespace-nowrap">Dernier échange {ago(activeAt, now)}</span>
      </p>
    </li>
  );
}

const STATES: Record<Awaiting, { text: string; look: string }> = {
  learner: { text: "À toi de répondre", look: "bg-amber-tint text-amber" },
  tutor: { text: "Le tuteur répond…", look: "bg-green-tint text-green" },
  retry: { text: "Le tuteur n’a pas répondu", look: "bg-bad-tint text-bad" },
};

function State({ awaiting }: { awaiting: Awaiting }) {
  const { text, look } = STATES[awaiting];
  return (
    <span className={cx("inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 font-strong", look)}>
      {awaiting === "learner" && <PenLine size={13} aria-hidden />}
      {text}
    </span>
  );
}
