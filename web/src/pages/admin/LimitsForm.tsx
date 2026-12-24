import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import { brief } from "../../api/client";
import { keys } from "../../api/queries";
import type { OwnLimits } from "../../api/types";
import { useOccupied } from "../../app/upToDate";
import { Button } from "../../components/Button";
import { Field, Input } from "../../components/Field";
import { french } from "../../lib/text";
import { readAmount, writeAmount } from "./amounts";

type LimitsFormProps = {
  /** De qui, pour un lecteur d'écran. */
  label: string;
  limits: OwnLimits;
  /** Ce qui vaut quand le champ est vide ; sans lui, il doit être rempli. */
  common?: OwnLimits;
  onSave: (limits: OwnLimits) => Promise<void>;
};

/** Des dollars de tuteur et des minutes de dictée, par mois. Le bouton n'apparaît que quand il y a de quoi enregistrer. */
export function LimitsForm({ label, limits, common, onSave }: LimitsFormProps) {
  const client = useQueryClient();
  const written = { tutor: writeAmount(limits.tutor), dictation: writeAmount(limits.dictation) };
  const [typed, setTyped] = useState(written);
  const save = useMutation({ mutationFn: onSave, onSuccess: () => client.invalidateQueries({ queryKey: keys.admin(null) }) });

  const isChanged = typed.tutor !== written.tutor || typed.dictation !== written.dictation;
  useOccupied(isChanged);
  const [tutor, dictation] = [readAmount(typed.tutor), readAmount(typed.dictation)];
  const isValid = tutor !== undefined && dictation !== undefined && (common !== undefined || (tutor !== null && dictation !== null));

  function submit(event: FormEvent) {
    event.preventDefault();
    if (isValid && isChanged) save.mutate({ tutor, dictation });
  }
  return (
    <form aria-label={label} onSubmit={submit} className="flex flex-wrap items-end gap-3">
      <Field label="Limite de tuteur" className="min-w-28 flex-1 wide:max-w-36">
        <Input unit="$" value={typed.tutor} onChange={(tutor) => setTyped({ ...typed, tutor })} inputMode="decimal" placeholder={common && writeAmount(common.tutor)} />
      </Field>
      <Field label="Limite de dictée" className="min-w-28 flex-1 wide:max-w-36">
        <Input unit="min" value={typed.dictation} onChange={(dictation) => setTyped({ ...typed, dictation })} inputMode="decimal" placeholder={common && writeAmount(common.dictation)} />
      </Field>
      {isChanged && (
        <Button type="submit" look="primary" busy={save.isPending} disabled={!isValid}>
          Enregistrer
        </Button>
      )}
      {save.error && (
        <p role="alert" className="w-full text-small text-bad">
          {french(brief(save.error))}
        </p>
      )}
    </form>
  );
}
