import { ChevronRight, LogOut } from "lucide-react";
import { Link } from "react-router";
import { useMe } from "../api/queries";
import type { Me } from "../api/types";
import { Page, Section } from "../app/Frame";
import { places } from "../app/places";
import { Gauge } from "../components/Gauge";
import { Loaded } from "../components/Loaded";
import { useNow } from "../lib/now";
import { NBSP, number, percent } from "../lib/text";
import { around, calendarDay } from "../lib/time";

export function AccountPage() {
  return (
    <Page title="Mon compte">
      <Loaded query={useMe()}>{(me) => <Account me={me} />}</Loaded>
    </Page>
  );
}

function Account({ me }: { me: Me }) {
  return (
    <>
      {/* Sur un serveur à une seule personne, il n'y a personne à nommer. */}
      {me.signOut && (
        <div className="mb-3.5 flex flex-wrap items-center justify-between gap-x-6 gap-y-3 rounded-2xl border border-line bg-paper px-5 py-4">
          <p className="min-w-0">
            <span className="block text-small text-soft">Ton adresse</span>
            <span className="font-strong wrap-anywhere">{me.email}</span>
          </p>
          <a href={me.signOut} className="tap inline-flex h-9 items-center gap-2 rounded-[0.7rem] border border-line px-3.5 text-small font-medium transition-colors hover:border-edge hover:bg-sunk/60">
            <LogOut size={16} aria-hidden />
            Me déconnecter
          </a>
        </div>
      )}
      {me.owner && (
        <Link to={places.admin} className="flex items-center gap-3 rounded-2xl border border-line bg-paper px-5 py-4 transition-colors hover:border-edge">
          <span className="flex-1">
            <span className="block font-strong">La gestion</span>
            <span className="text-small text-soft">Les personnes, leurs limites, ce qui n’a pas marché.</span>
          </span>
          <ChevronRight size={20} className="text-soft" aria-hidden />
        </Link>
      )}
      <Limits me={me} />
      <Kept me={me} />
    </>
  );
}

function Limits({ me: { tutor, dictation, renewsOn } }: { me: Me }) {
  const now = useNow();
  const { state, minutes, limit, backAt } = dictation;
  const dictated = `${number(minutes)}${NBSP}min`;
  return (
    <Section title="Ce mois-ci" lead={tutor.used !== null || limit !== null ? `Tes limites repartent de zéro ${calendarDay(renewsOn)}.` : "Tu n’as pas de limite."}>
      <div className="grid gap-5 rounded-2xl border border-line bg-paper px-5 py-4.5">
        {tutor.used === null ? (
          <Free label="Le tuteur" />
        ) : (
          <div>
            <Gauge label="Le tuteur" part={tutor.used} text={tutor.exhausted ? "tout est pris" : `${percent(tutor.used)} de ton mois`} />
            {tutor.exhausted && <p className="mt-2 text-small text-soft">Tu peux tout relire, mais plus lui écrire d’ici là.</p>}
          </div>
        )}
        {state !== "off" && (
          <div>
            {limit === null ? <Free label="La dictée" text={`${dictated}, sans limite`} /> : <Gauge label="La dictée" part={limit > 0 ? minutes / limit : 1} text={`${dictated} sur ${number(limit)}`} />}
            {state === "paused" && <p className="mt-2 text-small text-soft">En pause&nbsp;: elle revient {backAt ? around(backAt, now) : "bientôt"}.</p>}
            {state === "exhausted" && <p className="mt-2 text-small text-soft">D’ici là, écris au clavier.</p>}
          </div>
        )}
      </div>
    </Section>
  );
}

const Free = ({ label, text = "sans limite" }: { label: string; text?: string }) => (
  <p className="flex items-baseline justify-between gap-4">
    <span className="font-medium">{label}</span>
    <span className="text-small text-soft">{text}</span>
  </p>
);

/** Ce que l'appli garde, chez qui ça passe et qui peut le voir : chacun doit le savoir avant d'écrire, et de parler au micro. */
function Kept({ me: { owner, dictation } }: { me: Me }) {
  const isDictating = dictation.state !== "off";
  return (
    <Section title="Ce que l’appli garde">
      <ul className="grid gap-2.5 text-soft">
        <li>
          <Lead>Ce que tu écris</Lead> part chez Anthropic, dont le modèle, Claude, fait parler le tuteur. L’appli garde tes parcours, tes discussions et tes notions.
        </li>
        {isDictating && (
          <li>
            <Lead>Ce que tu dictes</Lead> part chez Google, qui le transcrit en s’aidant du nom de tes notions. L’appli garde aussi ta voix, pour comprendre une transcription bizarre et
            comparer d’autres façons de transcrire.
          </li>
        )}
        {owner ? (
          <li>
            <Lead>Personne d’autre que toi</Lead> ne voit tes parcours dans l’appli.
          </li>
        ) : (
          <li>
            <Lead>La personne qui tient le site</Lead> fait tourner l’appli sur sa machine{NBSP}: elle peut tout lire{isDictating && ", et écouter les voix gardées"}. Les autres ne voient
            rien de ce qui est à toi.
          </li>
        )}
        <li>
          <Lead>Supprimer un parcours</Lead> efface sa discussion{isDictating ? ", ses notions et ses dictées" : " et ses notions"}. Il reste ton adresse, ce que tu as consommé et les pannes
          rencontrées.
        </li>
      </ul>
    </Section>
  );
}

const Lead = ({ children }: { children: string }) => <strong className="font-strong text-ink">{children}</strong>;
