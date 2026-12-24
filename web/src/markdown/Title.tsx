import ReactMarkdown from "react-markdown";
import { INLINE, REMARK } from "./plugins";

/** Le titre d'une notion : du texte, parfois avec une formule ou un mot en italique. */
export function Title({ children }: { children: string }) {
  // Presque tous n'ont rien à mettre en forme.
  if (!/[$*_`\\]/.test(children)) return children;
  // « 1. La pente $a$ » n'est pas une liste, ni « # » un titre : sur sa ligne, un titre est une phrase.
  const sentence = children.replace(/^\s*(\d+)([.)])/, "$1\\$2").replace(/^\s*([-+#>])/, "\\$1");
  return (
    <ReactMarkdown remarkPlugins={REMARK} rehypePlugins={INLINE} disallowedElements={["p", "a"]} unwrapDisallowed>
      {sentence}
    </ReactMarkdown>
  );
}
