import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useSyncExternalStore } from "react";
import { keys } from "../api/queries";
import { dictaphoneOf } from "./dictaphone";

/** La dictée d'un parcours, pendant que sa leçon est à l'écran. `onSend` : envoyer ce qui est écrit. */
export function useDictation(course: string, onSend: () => void) {
  const client = useQueryClient();
  const dictaphone = dictaphoneOf(course);
  const dictation = useSyncExternalStore(dictaphone.subscribe, dictaphone.read);

  const send = useEffectEvent(onSend);
  useEffect(
    () =>
      dictaphone.attach({
        onSend: () => send(),
        onSettled: () => void client.invalidateQueries({ queryKey: keys.me }),
      }),
    [dictaphone, client],
  );

  return { dictation, dictaphone };
}
