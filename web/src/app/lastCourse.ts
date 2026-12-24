import { recall, remember } from "../lib/memory";

const KEY = "dernier-parcours";

/** Le dernier parcours ouvert sur cet appareil : c'est là qu'on revient. */
export const lastCourse = (): string | null => recall(KEY);
export const rememberCourse = (course: string): void => remember(KEY, course);
