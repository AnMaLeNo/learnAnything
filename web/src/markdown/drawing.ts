/** Un dessin du tuteur, prêt à s'afficher comme une image. */
type DrawingImage = { url: string; title: string; size: Size };
type Size = { width: number; height: number };

/** Ce que font les dessins du tuteur, d'après ses règles et l'usage. */
const USUAL: Size = { width: 340, height: 190 };

/** La taille que donne un cadre, « 0 0 340 190 ». */
export function sizeOf(viewBox: string | null): Size {
  const [, , width, height] = (viewBox ?? "").trim().split(/[\s,]+/).map(Number);
  return width && height ? { width, height } : USUAL;
}

/**
 * Un dessin s'affiche comme une image : là, aucun script ne s'exécute, et rien ne se charge d'ailleurs. Il est lu comme du
 * HTML, plus indulgent que le XML : un « < » ou un « & » oublié dans un texte ne le perd pas. `null` s'il n'y a rien à voir.
 */
export function readDrawing(source: string): DrawingImage | null {
  const svg = new DOMParser().parseFromString(source, "text/html").querySelector("svg");
  if (!svg || svg.children.length === 0) return null;
  return {
    url: `data:image/svg+xml,${encodeURIComponent(new XMLSerializer().serializeToString(svg))}`,
    title: svg.querySelector("title")?.textContent?.trim() || "Dessin",
    size: sizeOf(svg.getAttribute("viewBox")),
  };
}
