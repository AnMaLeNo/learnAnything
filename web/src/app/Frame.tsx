import { type ReactNode, Suspense, useEffect, useRef } from "react";
import { Link, NavLink, Outlet, useLocation, useNavigationType } from "react-router";
import { BarColor } from "../components/BarColor";
import { Skeleton } from "../components/Loaded";
import { Mark } from "../components/Mark";
import { ShutOut } from "../components/ShutOut";
import { cx } from "../lib/classes";
import { useTitle } from "../lib/title";
import { places } from "./places";

const LINKS = [
  [places.courses, "Parcours"],
  [places.notions, "Notions"],
  [places.account, "Compte"],
] as const;

/** Ce qui entoure tous les lieux, sauf la leçon : de quoi passer de l'un à l'autre. */
export function Frame() {
  const { pathname } = useLocation();
  const main = useArrival(pathname);
  return (
    <>
      <BarColor of="ground" />
      <header className="page-inset mx-auto flex max-w-[47rem] items-center gap-0.5 pt-[max(0.75rem,env(safe-area-inset-top))]">
        <Link to={places.home} className="mr-auto flex h-11 min-w-0 items-center gap-2 rounded-lg font-book text-[1.0625rem] font-strong tracking-tight">
          <Mark className="size-7 shrink-0 text-green" />
          <span className="max-[25rem]:sr-only">learnAnything</span>
        </Link>
        <nav aria-label="Pages" className="-mr-2.5 flex">
          {LINKS.map(([path, name]) => (
            <NavLink
              key={path}
              to={path}
              end
              className="flex h-11 items-center rounded-lg px-2.5 text-small text-soft underline-offset-8 transition-colors hover:text-ink aria-[current=page]:font-strong aria-[current=page]:text-ink"
            >
              {name}
            </NavLink>
          ))}
        </nav>
      </header>
      <main ref={main} tabIndex={-1} className="page-inset mx-auto max-w-[47rem] pt-8 pb-[max(4rem,env(safe-area-inset-bottom))] wide:pt-12">
        <Suspense fallback={<Skeleton />}>
          <Outlet />
        </Suspense>
      </main>
    </>
  );
}

/** Une page où l'on vient d'aller se lit du début, et le clavier y entre. Revenir en arrière retrouve sa place. */
function useArrival(pathname: string) {
  const main = useRef<HTMLElement>(null);
  const type = useNavigationType();
  useEffect(() => {
    if (type === "POP") return;
    window.scrollTo(0, 0);
    main.current?.focus({ preventScroll: true });
  }, [pathname, type]);
  return main;
}

type PageProps = {
  title: string;
  /** Ce qu'on y trouve, quand le titre ne suffit pas. */
  lead?: ReactNode;
  action?: ReactNode;
  children: ReactNode;
};

/** Un lieu : son titre, son geste principal, ce qu'il montre. */
export function Page({ title, lead, action, children }: PageProps) {
  useTitle(title);
  return (
    <>
      <header className="mb-7 flex flex-wrap items-center justify-between gap-x-6 gap-y-4">
        <div>
          <h1 className="font-book text-title text-balance wrap-anywhere">{title}</h1>
          {lead && <p className="mt-1.5 text-soft">{lead}</p>}
        </div>
        {action}
      </header>
      {/* Il suit quand on défile : un formulaire peut l'apprendre tout en bas. */}
      <ShutOut className="sticky top-[max(0.75rem,env(safe-area-inset-top))] z-10 mb-7" />
      {children}
    </>
  );
}

/** Une partie d'un lieu. */
export const Section = ({ title, lead, className, children }: { title: string; lead?: ReactNode; className?: string; children: ReactNode }) => (
  <section aria-label={title} className={cx("mt-10", className)}>
    <h2 className="font-book text-heading">{title}</h2>
    {lead && <p className="mt-1 text-soft">{lead}</p>}
    <div className="mt-3.5">{children}</div>
  </section>
);
