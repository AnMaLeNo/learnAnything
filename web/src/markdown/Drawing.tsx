import { useMemo, useState } from "react";
import { readDrawing, sizeOf } from "./drawing";

/** Un dessin du tuteur, sur sa carte claire dans les deux thèmes : ses couleurs sont faites pour elle. */
export function Drawing({ source }: { source: string }) {
  const drawing = useMemo(() => readDrawing(source), [source]);
  const [isBroken, setBroken] = useState(false);
  if (!drawing || isBroken) {
    return (
      <p lang="fr" dir="ltr" className="drawing-lost">
        Il y avait un dessin ici, mais il est illisible.
      </p>
    );
  }
  const { url, title, size } = drawing;
  return (
    <figure className="drawing">
      {/* Ses dimensions gardent sa place avant qu'il ne s'affiche : le texte ne saute pas. */}
      <img src={url} alt={title} {...size} onError={() => setBroken(true)} />
    </figure>
  );
}

/** Sa place, pendant qu'il s'écrit. */
export function DrawingComing({ viewBox }: { viewBox: string }) {
  const { width, height } = sizeOf(viewBox);
  return (
    <figure className="drawing">
      <p lang="fr" dir="ltr" className="drawing-coming" style={{ aspectRatio: `${width} / ${height}` }}>
        Un dessin arrive…
      </p>
    </figure>
  );
}
