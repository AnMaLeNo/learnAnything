// Les éléments de la page, par leur identifiant.

export function $<T extends HTMLElement = HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) throw new Error(`élément absent de la page : #${id}`);
  return element as T;
}

/** Vrai sur un écran qu'on touche : un téléphone, une tablette. */
export const tactile = (): boolean => matchMedia("(pointer: coarse)").matches;
