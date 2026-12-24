import { ExternalLink } from "lucide-react";
import { useState } from "react";
import { Navigate } from "react-router";
import { api } from "../../api/client";
import { useAdmin, useMe } from "../../api/queries";
import type { AccountUsage, Admin, DictationHealth, Incident, Limits, PersonRow, UsageWindow } from "../../api/types";
import { Page, Section } from "../../app/Frame";
import { places } from "../../app/places";
import { Select } from "../../components/Field";
import { Gauge } from "../../components/Gauge";
import { Loaded } from "../../components/Loaded";
import { useNow } from "../../lib/now";
import { counted, percent } from "../../lib/text";
import { ago, around, calendarMonth, dayTitle, onDay, timeOfDay } from "../../lib/time";
import { dollars, minutes } from "./amounts";
import { LimitsForm } from "./LimitsForm";

/** La gestion, pour le propriétaire : pour les autres, elle n'existe pas. */
export default function AdminPage() {
  const { data: me } = useMe();
  const [month, setMonth] = useState<string | null>(null);
  const admin = useAdmin(month);
  if (me && !me.owner) return <Navigate to={places.home} replace />;
  return (
    <Page
      title="La gestion"
      action={
        admin.data && (
          <Select aria-label="Mois" value={admin.data.month} onChange={setMonth} className="w-48">
            {admin.data.months.map((month) => (
              <option key={month} value={month}>
                {calendarMonth(month)}
              </option>
            ))}
          </Select>
        )
      }
    >
      <Loaded query={admin}>{(admin) => <Overview admin={admin} />}</Loaded>
    </Page>
  );
}

function Overview({ admin: { limits, people, incidents, dictation, account, portal } }: { admin: Admin }) {
  return (
    <>
      <Section title="Les personnes" lead={`${counted(people.length, "personne")}, ${dollars(people.reduce((sum, { dollars }) => sum + dollars, 0))} de tuteur en tout.`} className="mt-0">
        <ul className="grid gap-3.5">
          {people.map((person) => (
            <Person key={person.id} person={person} common={limits} />
          ))}
        </ul>
        {portal && (
          <p className="mt-4 text-small text-soft">
            Pour inviter quelqu’un, ou lui retirer son accès&nbsp;:{" "}
            <a href={portal} target="_blank" rel="noopener noreferrer" className="inline-flex items-baseline gap-1 text-ink underline decoration-line underline-offset-4 hover:decoration-current">
              {new URL(portal).host}
              <ExternalLink size={13} className="translate-y-px" aria-hidden />
            </a>
          </p>
        )}
      </Section>
      <Section title="Les limites de tout le monde" lead="Par mois et par personne, sauf pour toi et pour qui a les siennes.">
        <LimitsForm label="Les limites de tout le monde" limits={limits} onSave={(changed) => api.setLimits(changed as Limits)} />
      </Section>
      <Section title="Le compte Claude du tuteur">
        <ClaudeAccount account={account} />
      </Section>
      <Section title="La dictée">
        <DictationNews health={dictation} />
      </Section>
      <Section title="Ce qui n’a pas marché">
        <Incidents incidents={incidents} />
      </Section>
    </>
  );
}

function Person({ person, common }: { person: PersonRow; common: Limits }) {
  const now = useNow();
  const { id, email, owner, arrivedAt, seenAt, courses, notions, limits } = person;
  return (
    <li className="rounded-2xl border border-line bg-paper px-5 py-4">
      <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1">
        <h3 className="font-strong wrap-anywhere">{email}</h3>
        <p className="text-small tabular-nums">
          <span className="font-strong">{dollars(person.dollars)}</span>
          <span className="text-soft"> · {minutes(person.minutes)} de dictée</span>
        </p>
      </div>
      <p className="mt-1 text-small text-soft">
        {counted(courses, "parcours", "parcours")}, {counted(notions, "notion")} · dernier passage {ago(seenAt, now)} · depuis {onDay(arrivedAt, now)}
      </p>
      {owner ? (
        <p className="mt-2.5 text-small text-soft">Propriétaire, sans limite.</p>
      ) : (
        <div className="mt-3.5">
          <LimitsForm key={`${limits.tutor} ${limits.dictation}`} label={`Les limites de ${email}`} limits={limits} common={common} onSave={(changed) => api.setOwnLimits(id, changed)} />
        </div>
      )}
    </li>
  );
}

function ClaudeAccount({ account }: { account: AccountUsage | null }) {
  const now = useNow();
  if (!account) return <p className="text-soft">On le saura à la prochaine réponse du tuteur.</p>;
  const { at, session, week } = account;
  return (
    <>
      <div className="grid gap-5 rounded-2xl border border-line bg-paper px-5 py-4.5">
        {session && <Usage label="Sur cinq heures" usage={session} />}
        {week && <Usage label="Sur sept jours" usage={week} />}
        {!session && !week && <p className="text-soft">Claude n’en dit rien.</p>}
      </div>
      <p className="mt-2.5 text-small text-soft">Tous usages confondus, d’après Claude, {ago(at, now)}.</p>
    </>
  );
}

function Usage({ label, usage: { used, resetsAt } }: { label: string; usage: UsageWindow }) {
  const now = useNow();
  return <Gauge label={label} part={used} text={`${percent(used)}, repart ${resetsAt > now ? around(resetsAt, now) : "maintenant"}`} />;
}

function DictationNews({ health: { state, backAt, today, failed } }: { health: DictationHealth }) {
  const now = useNow();
  const news = {
    ready: "Elle marche.",
    exhausted: "Elle marche.",
    paused: `Gemini n’accepte plus rien pour l’instant. Elle revient ${backAt ? around(backAt, now) : "bientôt"}.`,
    off: "Elle n’est pas réglée sur ce serveur.",
  };
  return (
    <p>
      {news[state]}
      {state !== "off" && (
        <span className="text-soft">
          {" "}
          {today === 0 ? "Personne n’a dicté depuis vingt-quatre heures." : `${counted(today, "dictée")} en vingt-quatre heures, ${failed === 0 ? "toutes transcrites" : `dont ${counted(failed, "échec")}`}.`}
        </span>
      )}
    </p>
  );
}

const TROUBLES = { tutor: "Le tuteur", dictation: "La dictée" };

function Incidents({ incidents }: { incidents: Incident[] }) {
  const now = useNow();
  if (incidents.length === 0) return <p className="text-soft">Rien ce mois-ci.</p>;
  return (
    <ul className="grid gap-3.5">
      {incidents.map(({ id, at, what, person, detail }) => (
        <li key={id} className="rounded-2xl border border-line bg-paper px-5 py-4">
          <p className="flex flex-wrap items-baseline gap-x-2 text-small">
            <span className="font-strong">{TROUBLES[what]}</span>
            <span className="text-soft wrap-anywhere">
              {dayTitle(at, now).toLowerCase()} à {timeOfDay(at)}, pour {person}
            </span>
          </p>
          <p className="mt-1.5 font-mono text-tiny wrap-anywhere whitespace-pre-wrap">{detail}</p>
        </li>
      ))}
    </ul>
  );
}
