const lesson = (course: string) => `/parcours/${encodeURIComponent(course)}`;

/** Les adresses de l'appli. */
export const places = {
  home: "/",
  courses: "/parcours",
  newCourse: "/parcours/nouveau",
  lesson,
  path: (course: string) => `${lesson(course)}/notions`,
  /** La fiche d'une notion, à côté de la leçon de ce parcours : elle peut avoir été apprise dans un autre. */
  notion: (course: string, notion: number) => `${lesson(course)}/notions/${notion}`,
  settings: (course: string) => `${lesson(course)}/reglages`,
  notions: "/notions",
  account: "/compte",
  admin: "/gestion",
};
