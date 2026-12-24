import { type QueryClient, useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { api, isFinal } from "./client";
import type { Course, Me, Notion } from "./types";

export const keys = {
  me: ["me"],
  courses: ["courses"],
  notions: ["notions"],
  explanation: (notion: number) => ["explanation", notion],
  /** Ce qu'on avait d'une discussion en la quittant. Elle ne se demande pas : le flux l'apporte. */
  discussion: (course: string) => ["discussion", course],
  admin: (month: string | null) => (month ? ["admin", month] : ["admin"]),
} as const;

type Signal = { signal: AbortSignal };

/** Qui est là, et ce qui lui reste. Redemandé quand la dictée doit revenir : le micro redevient alors un micro. */
export const useMe = () =>
  useQuery({
    queryKey: keys.me,
    queryFn: ({ signal }: Signal) => api.me(signal),
    refetchInterval: ({ state }) => {
      const back = (state.data as Me | undefined)?.dictation.backAt;
      const isRefused = state.error !== null && isFinal(state.error);
      return back && !isRefused ? Math.max(5000, back - Date.now()) : false;
    },
  });

export const useCourses = () => useQuery({ queryKey: keys.courses, queryFn: ({ signal }: Signal) => api.courses(signal) });

/** Toutes les siennes, dans l'ordre où elle les a apprises. Le flux de la leçon y ajoute celles qui s'apprennent. */
export const useNotions = () => useQuery({ queryKey: keys.notions, queryFn: ({ signal }: Signal) => api.notions(signal) });

/** Celles d'un parcours, dans l'ordre où elles ont été apprises. */
export function useCourseNotions(course: string): Notion[] | undefined {
  const { data } = useNotions();
  return useMemo(() => data?.filter((notion) => notion.course === course).toSorted((a, b) => a.rank - b.rank), [data, course]);
}

export const useExplanation = (notion: number) =>
  useQuery({ queryKey: keys.explanation(notion), queryFn: ({ signal }: Signal) => api.explanation(notion, signal) });

export const useAdmin = (month: string | null) => useQuery({ queryKey: keys.admin(month), queryFn: ({ signal }: Signal) => api.admin(month, signal) });

/** Une notion vient d'être apprise ou corrigée : ce qu'on en savait est remplacé, son explication sera relue. */
export function learn(client: QueryClient, notion: Notion): void {
  client.setQueryData<Notion[]>(keys.notions, (notions) => notions && [...notions.filter(({ id }) => id !== notion.id), notion]);
  void client.invalidateQueries({ queryKey: keys.explanation(notion.id) });
}

/** Un parcours créé ou modifié prend sa place dans la liste, sans attendre qu'elle soit relue. */
export function putCourse(client: QueryClient, course: Course): void {
  client.setQueryData<Course[]>(keys.courses, (courses) =>
    courses?.some(({ id }) => id === course.id) ? courses.map((known) => (known.id === course.id ? course : known)) : [course, ...(courses ?? [])],
  );
}

/** Un parcours supprimé emporte ses notions. */
export function forgetCourse(client: QueryClient, course: string): void {
  client.setQueryData<Course[]>(keys.courses, (courses) => courses?.filter(({ id }) => id !== course));
  client.setQueryData<Notion[]>(keys.notions, (notions) => notions?.filter((notion) => notion.course !== course));
  client.removeQueries({ queryKey: keys.discussion(course) });
}
