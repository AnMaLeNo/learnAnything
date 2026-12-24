import { Search } from "lucide-react";
import { useDeferredValue, useMemo, useState } from "react";
import { Link } from "react-router";
import { useCourses, useNotions } from "../api/queries";
import type { Course, Notion } from "../api/types";
import { Page } from "../app/Frame";
import { places } from "../app/places";
import { ButtonLink } from "../components/Button";
import { Loaded } from "../components/Loaded";
import { useNow } from "../lib/now";
import { counted, matches } from "../lib/text";
import { dayTitle, isSameDay } from "../lib/time";
import { Title } from "../markdown/Title";

/** Tout ce que la personne a appris, tous parcours confondus, jour par jour. */
export function NotionsPage() {
  const notions = useNotions();
  const { data: courses } = useCourses();
  const count = notions.data?.length ?? 0;
  return (
    <Page title="Mes notions" lead={count > 0 && `${counted(count, "notion apprise", "notions apprises")} dans tous tes parcours.`}>
      <Loaded query={notions}>{(all) => (all.length === 0 ? <Nothing /> : <Journal notions={all} courses={courses ?? []} />)}</Loaded>
    </Page>
  );
}

const Nothing = () => (
  <div className="grid justify-items-start gap-4">
    <p className="text-soft">Chaque notion que tu comprends dans un parcours arrive ici. Tu pourras la relire quand tu voudras.</p>
    <ButtonLink to={places.home}>Aller à ma leçon</ButtonLink>
  </div>
);

type JournalProps = { notions: Notion[]; courses: Course[] };

function Journal({ notions, courses }: JournalProps) {
  const now = useNow();
  const [search, setSearch] = useState("");
  const wanted = useDeferredValue(search.trim());
  const nameOf = useMemo(() => new Map(courses.map(({ id, name }) => [id, name])), [courses]);
  const days = useMemo(() => {
    const found = notions.filter(({ title, terms, course }) => matches(wanted, title, ...terms, nameOf.get(course) ?? ""));
    return byDay(found.toSorted((a, b) => b.learnedAt - a.learnedAt || b.id - a.id));
  }, [notions, wanted, nameOf]);

  return (
    <>
      <label className="relative mb-8 flex items-center">
        <Search size={18} className="pointer-events-none absolute left-4 text-soft" aria-hidden />
        <input
          type="search"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder="Chercher"
          aria-label="Chercher une notion, un parcours"
          autoComplete="off"
          className="h-12 w-full rounded-full border border-edge/70 bg-paper pr-4 pl-11 text-body transition-colors hover:border-edge focus:border-green pointer-coarse:text-[1rem]"
        />
      </label>
      {days.length === 0 && <p className="text-soft">Aucune notion ne porte ce nom.</p>}
      {days.map(({ at, notions }) => (
        <section key={at} className="border-t border-line pt-3.5 pb-4 wide:grid wide:grid-cols-[11rem_minmax(0,1fr)] wide:py-2.5">
          <h2 className="text-small font-strong text-soft wide:py-2">{dayTitle(at, now)}</h2>
          <ul>
            {notions.map(({ id, title, course }) => (
              <li key={id} className="relative -mx-3 flex flex-wrap items-baseline gap-x-4 rounded-[0.7rem] px-3 py-2 transition-colors hover:bg-sunk/70 pointer-coarse:py-2.5">
                <Link to={places.notion(course, id)} className="min-w-0 flex-1 basis-56 font-medium wrap-anywhere after:absolute after:inset-0">
                  <Title>{title}</Title>
                </Link>
                {courses.length > 1 && <span className="max-w-full truncate text-tiny text-soft max-[40rem]:w-full wide:max-w-52">{nameOf.get(course)}</span>}
              </li>
            ))}
          </ul>
        </section>
      ))}
    </>
  );
}

/** Des notions rangées de la plus récente à la plus ancienne, par jour. */
function byDay(notions: Notion[]): { at: number; notions: Notion[] }[] {
  const days: { at: number; notions: Notion[] }[] = [];
  for (const notion of notions) {
    const day = days.at(-1);
    if (day && isSameDay(day.at, notion.learnedAt)) day.notions.push(notion);
    else days.push({ at: notion.learnedAt, notions: [notion] });
  }
  return days;
}
