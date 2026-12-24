import { ChevronLeft, CircleUserRound } from "lucide-react";
import { memo, useEffect, useMemo, useState } from "react";
import { Link, useParams } from "react-router";
import { useCourseNotions, useCourses, useMe, useNotions } from "../api/queries";
import type { Course } from "../api/types";
import { rememberCourse } from "../app/lastCourse";
import { places } from "../app/places";
import { useOccupied } from "../app/upToDate";
import { Alone } from "../components/Alone";
import { BarColor } from "../components/BarColor";
import { ButtonLink, IconLink } from "../components/Button";
import { Loaded } from "../components/Loaded";
import { Mark } from "../components/Mark";
import { ShutOut } from "../components/ShutOut";
import { cx } from "../lib/classes";
import { useVisibleHeight, useWide } from "../lib/screen";
import { useStable } from "../lib/stable";
import { counted } from "../lib/text";
import { useTitle } from "../lib/title";
import { lexicon as lexiconOf } from "../markdown/lexicon";
import { Side } from "../path/Side";
import { usePanel } from "../path/usePanel";
import { Composer, focusComposer } from "./Composer";
import { currentTitle, type Discussion, isBetweenNotions } from "./discussion";
import { addToDraft } from "./drafts";
import { Starters } from "./Starters";
import { Thread } from "./Thread";
import { useLesson } from "./useLesson";

/** La leçon d'un parcours, et son chemin. */
export function LessonPage() {
  const { course: id } = useParams();
  const courses = useCourses();
  return (
    <Loaded query={courses} isAlone waiting={<div className="h-dvh bg-paper" />}>
      {(all) => {
        const course = all.find((one) => one.id === id);
        if (!course) return <Missing />;
        const isFirst = all.every(({ createdAt }) => createdAt >= course.createdAt);
        return <LessonView key={course.id} course={course} isFirst={isFirst} />;
      }}
    </Loaded>
  );
}

function LessonView({ course, isFirst }: { course: Course; isFirst: boolean }) {
  useTitle(course.name);
  useVisibleHeight();
  useEffect(() => rememberCourse(course.id), [course.id]);

  const lesson = useLesson(course.id);
  const { discussion, line, outgoing } = lesson;
  const { entries, turn } = discussion;
  const canAsk = !useMe().data?.tutor.exhausted;
  useOccupied(turn !== null || (outgoing !== null && outgoing.state !== "failed"));

  const { data: notions } = useNotions();
  const lexicon = useMemo(() => lexiconOf(notions ?? [], course.id), [notions, course.id]);
  const learned = useCourseNotions(course.id);
  const current = useMemo(() => currentTitle(discussion, learned ?? []), [discussion, learned]);

  const canSend = discussion.isKnown && !turn && !outgoing;
  const latest = entries.at(-1);
  const since = canSend && latest && latest.kind !== "learner" && latest.kind !== "failure" ? latest.at : null;
  const starters = useMemo(() => <Starters course={course.id} language={course.language} since={since} />, [course, since]);
  const send = useStable(lesson.send);

  if (line === "missing") return <Missing />;
  return (
    <div className="h-(--height) overflow-hidden wide:grid wide:grid-cols-[minmax(0,1fr)_23rem] wide:grid-rows-[minmax(0,1fr)]">
      <BarColor of="paper" />
      <main className="flex h-full min-h-0 flex-col bg-paper">
        <Header course={course} isLost={line === "lost"} />
        <ShutOut className="page-inset mx-auto w-full max-w-[44rem] flex-none pt-3" />
        <Thread
          course={course}
          lesson={lesson}
          lexicon={lexicon}
          canAsk={canAsk}
          isFirst={isFirst}
          onTakeBack={() => {
            addToDraft(course.id, lesson.takeBack(), "\n");
            focusComposer();
          }}
        />
        <div className="page-inset mx-auto w-full max-w-[44rem] flex-none pt-1.5 pb-[max(0.75rem,env(safe-area-inset-bottom))] keyboard:pb-2 wide:pb-5">
          <Composer course={course} canSend={canSend} onSend={send} starters={starters} />
        </div>
        <p role="status" className="sr-only">
          {spoken(discussion)}
        </p>
      </main>
      <Side course={course} current={current} isNextComing={!current && isBetweenNotions(discussion)} lexicon={lexicon} />
    </div>
  );
}

/** Ce qu'un lecteur d'écran dit de la leçon, sans lire chaque mot à mesure qu'il s'écrit. */
function spoken({ turn, entries }: Discussion): string {
  if (turn) return turn.text ? "Le tuteur écrit." : "Le tuteur réfléchit.";
  return entries.at(-1)?.kind === "tutor" ? "Le tuteur a répondu. C’est à toi." : "";
}

const Header = memo(function Header({ course, isLost }: { course: Course; isLost: boolean }) {
  const isWide = useWide();
  return (
    <header className="flex-none border-b border-line pt-[env(safe-area-inset-top)]">
      <div className="flex h-14 items-center gap-1 pr-3 pl-2">
        <IconLink label="Mes parcours" icon={ChevronLeft} size={23} to={places.courses} />
        <div className="min-w-0 flex-1">
          <h1 className="truncate leading-tight font-strong">{course.name}</h1>
          <div role="status">{isLost && <Lost />}</div>
        </div>
        {isWide ? <IconLink label="Mon compte" icon={CircleUserRound} to={places.account} /> : <PathButton course={course.id} />}
      </div>
    </header>
  );
});

/** Sur un téléphone, le chemin est derrière ce bouton. Une notion apprise y arrive aussi. */
function PathButton({ course }: { course: string }) {
  const { further } = usePanel();
  const count = useCourseNotions(course)?.length;
  const [first, setFirst] = useState(count);
  if (first === undefined && count !== undefined) setFirst(count);
  return (
    <Link
      key={count}
      to={places.path(course)}
      state={further}
      className={cx(
        "ml-1 inline-flex h-9 shrink-0 items-center gap-1.5 rounded-full bg-green-tint pr-3.5 pl-2.5 text-small font-strong whitespace-nowrap text-green pointer-coarse:h-11",
        count !== first && "animate-arrive",
      )}
    >
      <Mark className="size-5" />
      {count ? counted(count, "notion") : "Le chemin"}
    </Link>
  );
}

/** Une coupure plus courte ne se dit pas : la page s'est déjà rebranchée. */
const PATIENCE = 3000;

function Lost() {
  const [isLong, setLong] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setLong(true), PATIENCE);
    return () => clearTimeout(timer);
  }, []);
  return isLong && <p className="animate-appear truncate text-tiny text-soft">Connexion perdue, on réessaie…</p>;
}

const Missing = () => (
  <Alone title="Ce parcours n’existe pas, ou plus.">
    <ButtonLink to={places.courses} replace>
      Mes parcours
    </ButtonLink>
  </Alone>
);
