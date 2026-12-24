import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { api, brief, reasonOf } from "../api/client";
import { followCourse, type Line } from "../api/live";
import { keys, learn } from "../api/queries";
import type { Live } from "../api/types";
import { type Discussion, receive, UNKNOWN, withEarlier } from "./discussion";
import { keepOutgoing, newKey, type Outgoing, recallOutgoing } from "./outgoing";

export type Lesson = {
  discussion: Discussion;
  /** Où en est la liaison ; `null` tant qu'elle ne s'est ni ouverte ni perdue. */
  line: Line | null;
  /** Le message en route, que le flux n'a pas encore rapporté. */
  outgoing: Outgoing | null;
  send: (text: string) => void;
  resend: () => void;
  /** Reprend un message qui n'est pas parti, et rend son texte. */
  takeBack: () => string;
  /** Va chercher ce qui précède ; rend de quoi l'ajouter à la discussion, ou rien si c'est déjà en route. */
  fetchEarlier: () => Promise<(() => void) | null>;
};

/** La discussion d'un parcours, tenue à jour par son flux. Pour un autre parcours, un autre composant (`key`). */
export function useLesson(course: string): Lesson {
  const client = useQueryClient();
  // Celle qu'on a quittée tout à l'heure se montre aussitôt ; le flux la complète.
  const [discussion, setDiscussion] = useState(() => client.getQueryData<Discussion>(keys.discussion(course)) ?? UNKNOWN);
  const [outgoing, setOutgoing] = useState(() => recallOutgoing(course));
  const [line, setLine] = useState<Line | null>(null);
  // Plusieurs évènements arrivent entre deux affichages : chacun part de ce que le précédent a laissé.
  const now = useRef({ discussion, outgoing });
  /** Combien de fois la liaison s'est ouverte. */
  const openings = useRef(0);

  function change(next: Discussion) {
    now.current.discussion = next;
    setDiscussion(next);
  }
  function put(next: Outgoing | null) {
    now.current.outgoing = next;
    keepOutgoing(course, next);
    setOutgoing(next);
  }

  async function post({ key, text, at }: Pick<Outgoing, "key" | "text" | "at">): Promise<void> {
    const message = { key, text, at };
    const opening = openings.current;
    put({ ...message, state: "sending" });
    const outcome = await api.send(course, { key, text }).then(
      (): Outgoing => ({ ...message, state: "accepted" }),
      (error: Error): Outgoing => ({ ...message, state: "failed", why: brief(error), isOffline: reasonOf(error) === null }),
    );
    // Le flux a pu le rapporter avant que cette réponse n'arrive, ou à sa place.
    if (now.current.outgoing?.key !== key) return;
    // La liaison s'est rétablie pendant qu'on l'attendait : il s'est perdu en chemin, et peut repartir.
    if (outcome.state === "failed" && outcome.isOffline && openings.current > opening) return post(message);
    put(outcome);
    if (outcome.state === "failed") void client.invalidateQueries({ queryKey: keys.me });
  }

  const onEvent = useEffectEvent((event: Live) => {
    if (event.type === "opened") openings.current += 1;
    if (event.type === "notion") learn(client, event.notion);
    change(receive(now.current.discussion, event));

    const waiting = now.current.outgoing;
    if (waiting) {
      const isBack = now.current.discussion.entries.some((entry) => entry.kind === "learner" && entry.key === waiting.key);
      // Accepté, et absent de ce que le serveur vient de donner : il date d'avant.
      if (isBack || (event.type === "opened" && waiting.state === "accepted")) put(null);
      else if (event.type === "opened" && waiting.state === "failed" && waiting.isOffline) void post(waiting);
    }
    if (event.type === "turn" && !event.turn) {
      void client.invalidateQueries({ queryKey: keys.me });
      void client.invalidateQueries({ queryKey: keys.courses });
    }
  });

  useEffect(() => {
    const latest = now.current;
    const stop = followCourse(course, {
      after: () => latest.discussion.entries.at(-1)?.id ?? null,
      onEvent: (event) => onEvent(event),
      onLine: setLine,
    });
    return () => {
      stop();
      client.setQueryData(keys.discussion(course), latest.discussion);
    };
  }, [client, course]);

  const isFetching = useRef(false);
  async function fetchEarlier() {
    const { entries, earlier } = now.current.discussion;
    const [first] = entries;
    if (isFetching.current || !first || !earlier) return null;
    isFetching.current = true;
    try {
      const page = await api.entries(course, first.id);
      return () => change(withEarlier(now.current.discussion, page));
    } finally {
      isFetching.current = false;
    }
  }

  return {
    discussion,
    line,
    outgoing,
    send: (text) => void post({ key: newKey(), text, at: Date.now() }),
    resend: () => now.current.outgoing && void post(now.current.outgoing),
    takeBack: () => {
      const text = now.current.outgoing?.text ?? "";
      put(null);
      return text;
    },
    fetchEarlier,
  };
}
