import type { Element } from "hast";
import { toString } from "hast-util-to-string";
import { PenLine } from "lucide-react";
import { type ComponentProps, memo, useMemo } from "react";
import ReactMarkdown, { type Components, type ExtraProps } from "react-markdown";
import { Link } from "react-router";
import type { Language } from "../api/types";
import { places } from "../app/places";
import { Safeguard } from "../components/Safeguard";
import { usePanel } from "../path/usePanel";
import { Drawing, DrawingComing } from "./Drawing";
import type { Lexicon } from "./lexicon";
import { REMARK, rehypeFor } from "./plugins";
import { COMING } from "./settle";

const COMPONENTS: Components = {
  a: Anchor,
  aside: Question,
  // Le premier niveau est le nom du parcours, en haut de la page.
  h1: "h2",
  // Une image d'ailleurs ne se charge pas : la politique de sécurité de la page la refuse.
  img: ({ src, alt }) => <a href={src}>{alt || src}</a>,
  pre: Block,
  table: ({ children }) => (
    <div className="wide-table">
      <table>{children}</table>
    </div>
  ),
};

type MarkdownProps = {
  text: string;
  language: Language;
  lexicon: Lexicon;
  /** La notion dont c'est la fiche. */
  except?: number;
};

/** Une notion de plus dans le lexique ne refait que les textes qui en parlent. */
const isSame = (before: MarkdownProps, after: MarkdownProps): boolean =>
  before.text === after.text &&
  before.language === after.language &&
  before.except === after.except &&
  (before.lexicon === after.lexicon || before.lexicon.outline(after.text) === after.lexicon.outline(after.text));

/** Ce que le tuteur écrit. Un texte qui ne change pas n'est pas recalculé. */
export const Markdown = memo(function Markdown({ text, language, lexicon, except }: MarkdownProps) {
  const rehype = useMemo(() => rehypeFor(lexicon, except), [lexicon, except]);
  return (
    <div lang={language} className="prose">
      <Safeguard fallback={<p className="whitespace-pre-wrap">{text}</p>}>
        <ReactMarkdown remarkPlugins={REMARK} rehypePlugins={rehype} components={COMPONENTS}>
          {text}
        </ReactMarkdown>
      </Safeguard>
    </div>
  );
}, isSame);

/** Un lien du tuteur, ou le nom d'une notion apprise, qui ouvre sa fiche. */
function Anchor({ node, href, children }: ComponentProps<"a"> & ExtraProps) {
  const { course, further } = usePanel();
  const notion = node?.properties.dataNotion;
  if (typeof notion === "number") {
    return (
      <Link to={places.notion(course, notion)} state={further} className="notion">
        {children}
      </Link>
    );
  }
  return (
    <a href={href} target="_blank" rel="noopener noreferrer">
      {children}
    </a>
  );
}

/** Ce que le tuteur demande : la seule chose de la page, avec la notion en cours, à porter cette couleur. */
function Question({ dir, children }: ComponentProps<"aside"> & ExtraProps) {
  return (
    <div role="note" aria-label="À toi" dir={dir} className="question">
      <p lang="fr" className="question-title">
        <PenLine size={16} aria-hidden />
        À toi
      </p>
      {children}
    </div>
  );
}

/** Un bloc de code ; en `svg`, un dessin. */
function Block({ node, children }: ComponentProps<"pre"> & ExtraProps) {
  const code = node?.children[0] as Element | undefined;
  const languages = Array.isArray(code?.properties.className) ? code.properties.className : [];
  if (code && languages.includes("language-svg")) return <Drawing source={toString(code)} />;
  if (code && languages.includes(`language-${COMING}`)) return <DrawingComing viewBox={toString(code)} />;
  return <pre>{children}</pre>;
}
