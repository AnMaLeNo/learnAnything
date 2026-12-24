import { memo, useEffect, useRef, useState } from "react";
import { useMatch } from "react-router";
import { useCourseNotions } from "../api/queries";
import type { Course } from "../api/types";
import { useWide } from "../lib/screen";
import type { Lexicon } from "../markdown/lexicon";
import { NotionCard } from "./NotionCard";
import { Path } from "./Path";
import { Sheet } from "./Sheet";
import { usePanel } from "./usePanel";

type SideProps = {
  course: Course;
  /** Le titre de ce que le tuteur explique en ce moment. */
  current: string | null;
  /** Il n'en a pas encore dit le titre, mais il y vient. */
  isNextComing: boolean;
  lexicon: Lexicon;
};

/** Le chemin, ou la fiche qu'on y a ouverte : à droite de la leçon sur un ordinateur, par-dessus sur un téléphone. */
export const Side = memo(function Side({ course, current, isNextComing, lexicon }: SideProps) {
  const isWide = useWide();
  const notions = useCourseNotions(course.id);
  const isPathOpen = useMatch("/parcours/:course/notions");
  const opened = useMatch("/parcours/:course/notions/:notion")?.params.notion;
  const { close } = usePanel();
  const placeRef = useRef(0);
  const [lastOpened, setLastOpened] = useState(opened);
  if (opened && opened !== lastOpened) setLastOpened(opened);
  const isOpen = Boolean(opened ?? isPathOpen);
  useEffect(() => {
    // Un volet refermé se rouvre en haut, où arrivent les notions.
    if (!isOpen) placeRef.current = 0;
  }, [isOpen]);

  const onClose = isWide ? undefined : close;
  const content = opened ? (
    <NotionCard id={Number(opened)} course={course} lexicon={lexicon} onClose={onClose} />
  ) : (
    <Path course={course} notions={notions} current={current} isNextComing={isNextComing} placeRef={placeRef} isBack={lastOpened !== undefined} onClose={onClose} />
  );
  if (isWide) {
    return (
      <aside aria-label="Le chemin" className="flex min-h-0 flex-col border-l border-line bg-ground">
        {content}
      </aside>
    );
  }
  if (!isOpen) return null;
  return (
    <Sheet label={opened ? "Fiche" : "Le chemin"} onClose={close}>
      {content}
    </Sheet>
  );
});
