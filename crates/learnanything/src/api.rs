//! Le contrat avec la page : tout ce qui voyage entre elle et le serveur.
//!
//! ```text
//! GET    /api/me                               Me : qui est là, et ce qui lui reste ce mois-ci
//! GET    /api/courses                          Vec<Course> : ses parcours, le dernier ouvert en tête
//! POST   /api/courses                          CourseForm -> Course (201) : le crée, et le tuteur commence
//! PUT    /api/courses/{id}                     CourseForm -> Course
//! DELETE /api/courses/{id}                     204
//! GET    /api/courses/{id}/live?after=<entry>  text/event-stream de Live : la discussion, depuis cet élément s'il est donné
//! GET    /api/courses/{id}/entries?before=<entry>   Page : ce qui précède
//! POST   /api/courses/{id}/messages            Message -> 202 : la suite vient par le flux
//! POST   /api/courses/{id}/retry               202 : relance une réponse qui a échoué
//! POST   /api/courses/{id}/dictations          un corps audio/… -> Transcript
//!                                              (en-tête X-Duration : la durée mesurée par la page, en secondes)
//! GET    /api/notions                          Vec<Notion> : toutes les siennes, dans l'ordre où elle les a apprises
//! GET    /api/notions/{id}                     Explanation
//! ```
//!
//! Pour le propriétaire (les autres reçoivent un 404) :
//!
//! ```text
//! GET    /api/admin?month=2026-12              Admin
//! PUT    /api/admin/limits                     Limits -> 204 : celles de tout le monde
//! PUT    /api/admin/people/{id}/limits         OwnLimits -> 204
//! ```
//!
//! Un refus porte un [`Refusal`]. Les instants sont en millisecondes depuis 1970. Toute réponse porte `X-Version` : quand elle
//! change, la page n'est plus celle du serveur et se recharge.
//!
//! `cargo test` écrit `web/src/api/types.ts` d'après ce fichier.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Des millisecondes depuis 1970.
pub type Instant = i64;

/// La personne connectée.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Me {
    pub email: String,
    pub owner: bool,
    /// Où se déconnecter ; `null` quand le serveur est à une seule personne.
    pub sign_out: Option<String>,
    pub tutor: TutorAllowance,
    pub dictation: DictationAllowance,
    /// Le jour où les deux limites repartent de zéro : `2027-01-01`.
    pub renews_on: String,
}

/// Ce qu'une personne peut encore demander au tuteur ce mois-ci.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct TutorAllowance {
    /// La part du mois déjà prise, de 0 à 1 ; `null` : sans limite.
    pub used: Option<f64>,
    /// Limite atteinte : elle relit tout, mais n'écrit plus au tuteur.
    pub exhausted: bool,
}

/// Où en est la dictée pour une personne.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct DictationAllowance {
    pub state: DictationState,
    /// Quand elle pourra dicter de nouveau, pour `paused`.
    pub back_at: Option<Instant>,
    /// Les minutes dictées ce mois-ci.
    pub minutes: f64,
    /// `null` : sans limite.
    pub limit: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export_to = "types.ts")]
pub enum DictationState {
    Ready,
    /// Elle a dicté toutes ses minutes du mois.
    Exhausted,
    /// Jusqu'à `backAt` : Gemini n'accepte plus rien de personne, ou elle a dicté bien trop de fois en un jour.
    Paused,
    /// Pas de dictée sur ce serveur : la page n'en parle pas.
    Off,
}

/// Un parcours, tel qu'il se montre dans la liste et en tête de la leçon.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Course {
    pub id: String,
    pub name: String,
    pub goal: String,
    /// Le point de départ choisi ; `null` : le tuteur part de la première brique qui manque.
    pub start: Option<String>,
    pub language: Language,
    pub created_at: Instant,
    /// Le dernier message, d'elle ou du tuteur.
    pub active_at: Instant,
    /// Combien de notions apprises ici.
    pub notions: u32,
    /// Le titre de la dernière.
    pub latest: Option<String>,
    pub awaiting: Awaiting,
}

/// À qui c'est, dans un parcours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export_to = "types.ts")]
pub enum Awaiting {
    /// À elle de répondre.
    Learner,
    /// Le tuteur est en train de répondre.
    Tutor,
    /// Le tuteur n'a pas répondu : il faut réessayer.
    Retry,
}

/// Ce qu'une personne écrit pour créer un parcours, ou pour le modifier.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export_to = "types.ts")]
pub struct CourseForm {
    pub goal: String,
    /// Vide ou `null` : le tuteur choisit.
    pub start: Option<String>,
    /// Vide ou `null` : tiré du début de l'objectif.
    pub name: Option<String>,
    pub language: Language,
}

/// La langue d'un parcours : celle que le tuteur écrit et que la dictée entend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export_to = "types.ts")]
pub enum Language {
    Fr,
    En,
    Es,
    De,
    It,
    Pt,
    Nl,
    Pl,
    Ru,
    Uk,
    Ar,
    Tr,
    Zh,
    Ja,
}

/// Un élément de la discussion.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Entry {
    /// Croissant : un élément plus récent a un numéro plus grand.
    pub id: i64,
    pub at: Instant,
    #[serde(flatten)]
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[ts(export_to = "types.ts")]
pub enum Content {
    /// Ce qu'elle a écrit. `key` : la clé que la page a donnée à ce message.
    Learner { text: String, key: Option<String> },
    /// Ce que le tuteur a écrit, en Markdown.
    Tutor { text: String },
    /// Une notion vient d'être apprise.
    Learned { notion: i64, title: String },
    /// Le tuteur a remplacé l'explication d'une notion.
    Corrected { notion: i64, title: String },
    /// Le tuteur n'a pas pu répondre. `text` dit pourquoi à la personne ; `retryAt`, quand réessayer, si on le sait.
    Failure { text: String, retry_at: Option<Instant> },
}

/// Des éléments de la discussion, du plus ancien au plus récent.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Page {
    pub entries: Vec<Entry>,
    /// Il y en a de plus anciens.
    pub earlier: bool,
}

/// Une réponse du tuteur en cours.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Turn {
    pub since: Instant,
    /// Le message qu'il est en train d'écrire. Vide : il réfléchit.
    pub text: String,
}

/// Ce que reçoit une page qui a un parcours ouvert.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
#[ts(export_to = "types.ts")]
pub enum Live {
    /// Toujours le premier : la discussion, et la réponse en cours. `follows` : ces éléments suivent celui que la page a donné
    /// dans `after` ; sinon, ils remplacent tout ce qu'elle montrait.
    Opened { page: Page, follows: bool, turn: Option<Turn> },
    /// Un élément de plus. S'il vient du tuteur, c'est le message qu'il écrivait, fini.
    Entry { entry: Entry },
    /// Le tuteur se met à répondre, ou a fini (`null`).
    Turn { turn: Option<Turn> },
    /// La suite du message en cours.
    Text { text: String },
    /// Une notion apprise ou corrigée.
    Notion { notion: Notion },
    /// Cet élément n'est plus là : une réponse échouée, que la suite remplace.
    Dropped { entry: i64 },
}

/// Un message au tuteur.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export_to = "types.ts")]
pub struct Message {
    pub text: String,
    /// Choisie par la page, une par message : envoyé deux fois, il n'est gardé qu'une.
    pub key: String,
}

/// Ce qui a été dit.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export_to = "types.ts")]
pub struct Transcript {
    /// Vide : rien n'a été entendu.
    pub text: String,
}

/// Une notion apprise.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Notion {
    pub id: i64,
    pub course: String,
    /// Son rang dans le parcours, à partir de 1.
    pub rank: u32,
    pub title: String,
    /// Les mots qui la désignent dans un texte : la page en fait des liens vers sa fiche.
    pub terms: Vec<String>,
    pub learned_at: Instant,
}

/// Ce qu'on relit d'une notion.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Explanation {
    /// En Markdown.
    pub text: String,
    pub corrected_at: Option<Instant>,
}

/// Ce que voit le propriétaire, pour un mois.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Admin {
    /// Le mois montré : `2026-12`.
    pub month: String,
    /// Ceux qu'on peut montrer, du plus récent au plus ancien ; le mois en cours en est toujours.
    pub months: Vec<String>,
    /// Les limites de tout le monde.
    pub limits: Limits,
    pub people: Vec<PersonRow>,
    /// Ce qui n'a pas marché ce mois-là, le plus récent d'abord.
    pub incidents: Vec<Incident>,
    pub dictation: DictationHealth,
    /// Ce que Claude a dit du compte du tuteur à son dernier tour ; `null` tant qu'il n'y en a pas eu.
    pub account: Option<AccountUsage>,
    /// Où inviter quelqu'un.
    pub portal: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export_to = "types.ts")]
pub struct Limits {
    /// Des dollars par mois.
    pub tutor: f64,
    /// Des minutes par mois.
    pub dictation: f64,
}

/// Les limites d'une personne ; `null` : celle de tout le monde.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export_to = "types.ts")]
pub struct OwnLimits {
    pub tutor: Option<f64>,
    pub dictation: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct PersonRow {
    pub id: i64,
    pub email: String,
    pub owner: bool,
    pub arrived_at: Instant,
    pub seen_at: Instant,
    pub courses: u32,
    pub notions: u32,
    /// Ce que son tuteur a coûté dans le mois.
    pub dollars: f64,
    /// Ce qu'elle a dicté dans le mois.
    pub minutes: f64,
    pub limits: OwnLimits,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Incident {
    pub id: i64,
    pub at: Instant,
    pub what: Trouble,
    /// L'adresse de la personne.
    pub person: String,
    /// La cause, telle quelle.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export_to = "types.ts")]
pub enum Trouble {
    Tutor,
    Dictation,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct DictationHealth {
    /// `ready`, `paused` ou `off`.
    pub state: DictationState,
    pub back_at: Option<Instant>,
    /// Les dictées des dernières vingt-quatre heures, et celles qui ont échoué.
    pub today: u32,
    pub failed: u32,
}

/// La part de l'abonnement Claude déjà prise, tous usages confondus.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct AccountUsage {
    /// Quand Claude l'a dit.
    pub at: Instant,
    /// Sur cinq heures.
    pub session: Option<UsageWindow>,
    /// Sur sept jours.
    pub week: Option<UsageWindow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct UsageWindow {
    /// De 0 à 1.
    pub used: f64,
    pub resets_at: Instant,
}

/// Un refus, ou un échec.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "types.ts")]
pub struct Refusal {
    /// Fait pour être montré.
    pub message: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export_to = "types.ts")]
pub enum Reason {
    /// 401 : personne n'est connecté.
    SignedOut,
    /// 403 : la requête ne vient pas de notre page.
    Foreign,
    /// 404
    NotFound,
    /// 400, 413 ou 415 : ce qui est envoyé ne va pas.
    Invalid,
    /// 409 : le tuteur répond déjà, ou il n'y a rien à relancer.
    Busy,
    /// 429 : sa limite de tuteur du mois.
    TutorLimit,
    /// 429 : ses minutes de dictée du mois.
    DictationLimit,
    /// 503 : Gemini n'accepte plus rien pour l'instant.
    DictationPaused,
    /// 503 : la transcription n'a pas abouti ; la refaire peut marcher.
    DictationFailed,
    /// 503 : le serveur s'arrête, ou ne sait pas qui est là. Réessayer dans un instant.
    Unavailable,
    /// 500
    Internal,
}

#[cfg(test)]
mod tests {
    use ts_rs::Config;

    use super::*;

    /// La page compile avec ces types : les écrire ici, c'est ne jamais les écrire deux fois.
    #[test]
    fn the_page_gets_the_types_of_the_api() {
        let config = Config::new().with_out_dir("../../web/src/api").with_large_int("number");
        for export in [
            Me::export_all,
            Course::export_all,
            CourseForm::export_all,
            Live::export_all,
            Message::export_all,
            Transcript::export_all,
            Explanation::export_all,
            Admin::export_all,
            Refusal::export_all,
        ] {
            export(&config).expect("les types de la page");
        }
    }
}
