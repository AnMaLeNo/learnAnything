import { Flag, Search, X } from "lucide-react";
import { memo, type ReactNode, type RefObject, useDeferredValue, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { Link } from "react-router";
import type { Course, Notion } from "../api/types";
import { places } from "../app/places";
import { IconButton } from "../components/Button";
import { cx } from "../lib/classes";
import { counted, french, matches } from "../lib/text";
import { Title } from "../markdown/Title";
import { usePanel } from "./usePanel";

/** En deçà, toutes les notions se voient d'un coup d'œil. */
const MANY = 12;

type PathProps = {
  course: Course;
  /** Celles du parcours, dans l'ordre où elles ont été apprises ; rien tant qu'on ne les a pas reçues. */
  notions: Notion[] | undefined;
  /** Le titre de ce que le tuteur explique en ce moment. */
  current: string | null;
  /** Il n'en a pas encore dit le titre, mais il y vient. */
  isNextComing: boolean;
  /** Où en était la liste quand on l'a quittée pour une fiche. */
  placeRef: RefObject<number>;
  /** On revient d'une fiche. */
  isBack: boolean;
  /** Sur un téléphone, de quoi revenir à la leçon. */
  onClose?: () => void;
};

/** Le chemin : l'objectif en haut, le point de départ en bas, et entre les deux ce qui est appris, qui monte. */
export function Path({ course, notions, current, isNextComing, placeRef, isBack, onClose }: PathProps) {
  const [search, setSearch] = useState("");
  const wanted = useDeferredValue(search.trim());
  const count = notions?.length ?? 0;
  const list = useRef<HTMLDivElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const comeBack = useEffectEvent(() => {
    list.current!.scrollTop = placeRef.current;
    // Le foyer était sur la fiche, qui n'est plus là.
    if (isBack) title.current!.focus({ preventScroll: true });
  });
  useLayoutEffect(() => comeBack(), []);

  return (
    <>
      <header className="flex h-14 shrink-0 items-center gap-3 px-5">
        <h2 ref={title} tabIndex={-1} className="shrink-0 font-strong">
          {count > 0 ? counted(count, "notion") : "Le chemin"}
        </h2>
        {count > MANY && <SearchField value={search} onChange={setSearch} />}
        {onClose && <IconButton label="Fermer" icon={X} onClick={onClose} className="-mr-2 ml-auto" />}
      </header>
      <div
        ref={list}
        onScroll={({ currentTarget }) => {
          placeRef.current = currentTarget.scrollTop;
        }}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pb-[max(2rem,env(safe-area-inset-bottom))] quiet-scroll"
      >
        {wanted && notions ? (
          <Found notions={notions} wanted={wanted} />
        ) : (
          <>
            <Goal course={course} />
            {(current || isNextComing) && (
              <Step mark={<span className="mt-1 size-3.5 rounded-full border-[3px] border-amber bg-ground" />} line={cx("top-4", LINE)} className="pb-2">
                <p className="text-tiny font-strong text-amber">En ce moment</p>
                {current ? (
                  <p className="font-strong text-balance wrap-anywhere">
                    <Title>{current}</Title>
                  </p>
                ) : (
                  <p className="text-soft">La suite arrive…</p>
                )}
              </Step>
            )}
            {notions && <Learned notions={notions} />}
            <Step mark={<span className="mt-2.5 size-2.5 rounded-full border-2 border-soft bg-ground" />} className="pt-0.5">
              <p className="pt-1.5 text-tiny font-strong text-soft">Le point de départ</p>
              <p className="line-clamp-4 text-small wrap-anywhere text-soft">{course.start ? french(course.start) : "La première brique qui te manquait, choisie par le tuteur."}</p>
            </Step>
          </>
        )}
      </div>
    </>
  );
}

/** Les notions apprises, la dernière en haut. */
function Learned({ notions }: { notions: Notion[] }) {
  // Ce qui l'était déjà quand le chemin s'est affiché ; le reste vient de l'être, et s'y pose.
  const [known] = useState(() => new Set(notions.map(({ id }) => id)));
  return (
    <ol reversed aria-label="Notions apprises">
      {notions.toReversed().map((notion) => (
        <li key={notion.id} className={cx("rounded-[0.6rem]", !known.has(notion.id) && "animate-land")}>
          <Step mark={<span className={DOT} />} line={LINE}>
            <NotionLink notion={notion} />
          </Step>
        </li>
      ))}
    </ol>
  );
}

/** Celles qu'on cherche, sans le chemin : elles ne s'y suivent pas. */
function Found({ notions, wanted }: { notions: Notion[]; wanted: string }) {
  const found = notions.filter(({ title, terms }) => matches(wanted, title, ...terms)).toReversed();
  if (found.length === 0) return <p className="py-2 text-soft">Aucune notion ne porte ce nom.</p>;
  return (
    <ul aria-label="Notions trouvées" className="-mx-2.5">
      {found.map((notion) => (
        <li key={notion.id}>
          <NotionLink notion={notion} />
        </li>
      ))}
    </ul>
  );
}

const DOT = "mt-3.25 size-2.5 rounded-full bg-green pointer-coarse:mt-4.25";
const LINE = "bg-green/35";

type StepProps = {
  mark: ReactNode;
  /** Le trait qui descend vers l'étape d'avant ; il court derrière toute la ligne, pour rejoindre le suivant. */
  line?: string;
  className?: string;
  children: ReactNode;
};

const Step = ({ mark, line, className, children }: StepProps) => (
  <div className={cx("relative grid grid-cols-[1.25rem_minmax(0,1fr)] gap-x-2.5", className)}>
    {line && <span className={cx("absolute inset-y-0 left-[0.5625rem] w-0.5", line)} />}
    <span className="relative flex justify-center">{mark}</span>
    <div className="min-w-0">{children}</div>
  </div>
);

/** Une notion de plus ne redessine pas toutes les autres : il peut y en avoir des centaines. */
const NotionLink = memo(function NotionLink({ notion: { id, rank, title } }: { notion: Notion }) {
  const { course, further } = usePanel();
  return (
    <Link
      to={places.notion(course, id)}
      state={{ ...further, fromPath: true }}
      className="flex items-baseline gap-2.5 rounded-[0.6rem] px-2.5 py-1.5 transition-colors hover:bg-sunk active:bg-line/70 pointer-coarse:py-2.5"
    >
      <span aria-hidden className="min-w-5 text-tiny text-soft tabular-nums">
        {rank}
      </span>
      <span className="min-w-0 wrap-anywhere">
        <Title>{title}</Title>
      </span>
    </Link>
  );
});

/** L'objectif, sur deux lignes qui se déplient : on en colle parfois une page entière. */
function Goal({ course }: { course: Course }) {
  const [isOpen, setOpen] = useState(false);
  const [isCut, setCut] = useState(false);
  const text = useRef<HTMLParagraphElement>(null);
  // Mesuré quand il s'affiche, et quand sa place change : dans un volet, il n'est pas encore à l'écran.
  useEffect(() => {
    const goal = text.current!;
    const observer = new ResizeObserver(() => setCut((wasCut) => goal.scrollHeight > goal.clientHeight + 1 || (wasCut && isOpen)));
    observer.observe(goal);
    return () => observer.disconnect();
  }, [course.goal, isOpen]);

  return (
    <Step
      mark={<Flag size={19} className="mt-0.5 bg-ground text-green" aria-hidden />}
      line="top-5 w-0! border-l-2 border-dashed border-soft/45"
      className="pb-4"
    >
      <div className="flex items-baseline gap-3">
        <h3 className="flex-1 font-strong">L’objectif</h3>
        <Link to={places.settings(course.id)} className="-my-2 rounded-lg py-2 text-tiny text-soft underline decoration-line underline-offset-4 hover:text-ink hover:decoration-current">
          Modifier
        </Link>
      </div>
      <p ref={text} className={cx("mt-0.5 text-small whitespace-pre-line wrap-anywhere text-soft", !isOpen && "line-clamp-2")}>
        {french(course.goal)}
      </p>
      {isCut && (
        <button
          type="button"
          aria-expanded={isOpen}
          onClick={() => setOpen(!isOpen)}
          className="-mb-1 rounded-lg py-1 text-tiny font-medium text-soft underline decoration-line underline-offset-4 hover:text-ink hover:decoration-current"
        >
          {isOpen ? "Replier" : "Tout lire"}
        </button>
      )}
    </Step>
  );
}

const SearchField = ({ value, onChange }: { value: string; onChange: (value: string) => void }) => (
  <label className="relative ml-auto flex min-w-0 max-w-44 flex-1 items-center">
    <Search size={16} className="pointer-events-none absolute left-2.5 text-soft" aria-hidden />
    <input
      type="search"
      value={value}
      onChange={(event) => onChange(event.target.value)}
      placeholder="Chercher"
      aria-label="Chercher une notion"
      autoComplete="off"
      className="h-9 w-full rounded-full border border-line bg-paper pr-3 pl-8 text-small transition-colors hover:border-edge pointer-coarse:h-10 pointer-coarse:text-[1rem]"
    />
  </label>
);
