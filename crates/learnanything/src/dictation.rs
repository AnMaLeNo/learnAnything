//! La dictée : un enregistrement de la voix devient du texte, transcrit par Gemini.
//!
//! La clé reste ici : elle ne va ni à la page ni au tuteur, qui ne reçoit que le texte relu par la personne.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant as Stopwatch};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use jiff::{Timestamp, tz::TimeZone};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::{DictationState, Instant, Language, Notion, Trouble};
use crate::config::Gemini;
use crate::store::{self, DictationRecord, Expense, Store};
use crate::{clock, id};

/// Octets d'un enregistrement : dix minutes, même si le navigateur n'a pas suivi le débit demandé.
pub const LARGEST: usize = 25_000_000;
/// La page coupe le micro au bout de dix minutes.
const LONGEST: f64 = 600.0;
/// Moins que les cent secondes au bout desquelles Cloudflare couperait la réponse.
const PATIENCE: Duration = Duration::from_secs(90);
/// Au-delà, d'après sa documentation, le vocabulaire aide moins.
const VOCABULARY: usize = 100;
/// Ce que Gemini compte pour une seconde de voix (son tarif le dit, et 3,9 s mesurées en ont fait 99).
const TOKENS_PER_SECOND: f64 = 25.0;
/// Ce qu'on dit au plus, en caractères par seconde : le double d'une parole très rapide.
const FASTEST: f64 = 30.0;
/// Les caractères laissés en plus à un enregistrement très court, dont la durée est mal connue.
const MARGIN: f64 = 20.0;
/// L'attente quand Gemini refuse sans dire jusqu'à quand.
const PAUSE: u64 = 60;

pub struct Dictation {
    gemini: Option<Gemini>,
    client: reqwest::Client,
    /// Le dossier des voix.
    recordings: PathBuf,
    /// Gemini n'accepte plus rien jusque-là.
    paused: Mutex<Option<Instant>>,
    /// Les personnes dont une voix se transcrit. Une à la fois chacune : ce qu'elle coûte ne se sait qu'à la fin.
    speaking: Mutex<HashSet<i64>>,
}

/// Une personne dont la voix se transcrit, jusqu'à ce que ce soit fini.
struct Speaking<'a>(&'a Mutex<HashSet<i64>>, i64);

impl Drop for Speaking<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.1);
    }
}

/// Une prise de voix.
pub struct Take<'a> {
    pub person: i64,
    pub course: &'a str,
    pub language: Language,
    /// Les notions du parcours : leurs mots sont ceux qu'on attend.
    pub notions: &'a [Notion],
    pub audio: &'a [u8],
    pub mime: &'static str,
    /// La durée mesurée par la page, en secondes.
    pub measured: Option<f64>,
}

#[derive(Debug, PartialEq)]
pub enum Missed {
    /// Une autre voix de la même personne se transcrit déjà.
    Busy,
    Paused(Instant),
    Failed,
    Store(store::Error),
}

impl From<store::Error> for Missed {
    fn from(error: store::Error) -> Self {
        Self::Store(error)
    }
}

/// Ce que Gemini a refusé, ou ce qui a cassé en route.
struct Refused {
    detail: String,
    /// Il n'accepte plus rien pendant ce nombre de secondes.
    pause: Option<u64>,
}

/// Ce qu'on lit de sa réponse.
#[derive(Deserialize)]
struct Reply {
    status: Option<String>,
    #[serde(default)]
    steps: Vec<Step>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Step {
    #[serde(default)]
    content: Vec<Part>,
}

#[derive(Deserialize)]
struct Part {
    text: Option<String>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens_by_modality: Vec<Read>,
}

#[derive(Deserialize)]
struct Read {
    modality: String,
    tokens: f64,
}

impl Reply {
    fn text(&self) -> String {
        let parts = self.steps.iter().flat_map(|step| &step.content).filter_map(|part| part.text.as_deref());
        parts.map(str::trim).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// Les secondes de voix qu'il dit avoir écoutées.
    fn heard(&self) -> Option<f64> {
        let read = &self.usage.as_ref()?.input_tokens_by_modality;
        read.iter().find(|read| read.modality == "audio").map(|audio| audio.tokens / TOKENS_PER_SECOND)
    }
}

/// Le type d'un enregistrement tel que Gemini le nomme ; `None` : aucun navigateur n'enregistre ainsi.
pub fn accepted(content_type: &str) -> Option<&'static str> {
    match content_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "audio/webm" => Some("audio/webm"),
        "audio/ogg" => Some("audio/ogg"),
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => Some("audio/m4a"),
        "audio/aac" => Some("audio/aac"),
        "audio/mpeg" => Some("audio/mpeg"),
        "audio/wav" => Some("audio/wav"),
        _ => None,
    }
}

impl Dictation {
    pub fn new(gemini: Option<Gemini>, recordings: PathBuf) -> reqwest::Result<Self> {
        let client = reqwest::Client::builder().timeout(PATIENCE).build()?;
        Ok(Self { gemini, client, recordings, paused: Mutex::default(), speaking: Mutex::default() })
    }

    /// Où en est la dictée, pour tout le monde, et quand elle revient si elle est en pause.
    pub fn state(&self, now: Instant) -> (DictationState, Option<Instant>) {
        if self.gemini.is_none() {
            return (DictationState::Off, None);
        }
        match *self.paused.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(until) if until > now => (DictationState::Paused, Some(until)),
            _ => (DictationState::Ready, None),
        }
    }

    /// Fait transcrire une prise, la garde et la compte. Un texte vide : rien n'a été entendu.
    pub async fn transcribe(&self, store: &Store, take: Take<'_>) -> Result<String, Missed> {
        let now = clock::now();
        let Some(gemini) = &self.gemini else { return Err(Missed::Failed) };
        if let (_, Some(until)) = self.state(now) {
            return Err(Missed::Paused(until));
        }
        if !self.speaking.lock().unwrap_or_else(PoisonError::into_inner).insert(take.person) {
            return Err(Missed::Busy);
        }
        let _speaking = Speaking(&self.speaking, take.person);
        let settings = settings(take.language, take.notions);
        // La voix d'abord : si la suite échoue, la trace reste.
        let recording = self.keep(take.audio, take.mime, now).await;
        let started = Stopwatch::now();
        let reply = self.ask(gemini, &take, &settings).await;
        let mut record = DictationRecord {
            course: take.course.into(),
            at: now,
            recording,
            mime: take.mime.into(),
            bytes: take.audio.len(),
            measured: take.measured,
            waited: started.elapsed().as_secs_f64(),
            request: json!({ "model": gemini.model, "transcription_config": settings }).to_string(),
            ..DictationRecord::default()
        };
        let (raw, reply) = match reply {
            Ok(reply) => reply,
            Err(refused) => {
                record.error = Some(refused.detail.clone());
                store.keep_dictation(&record)?;
                store.note_incident(take.person, Trouble::Dictation, &refused.detail, now)?;
                tracing::warn!("dictée : {}", refused.detail);
                return Err(self.pause(refused.pause));
            }
        };
        let text = reply.text();
        // À défaut de ce qu'il dit avoir écouté, ce que la page a mesuré.
        let heard = reply.heard();
        let seconds = heard.or(take.measured.map(|seconds| seconds.clamp(0.0, LONGEST)));
        record.heard = heard;
        record.invented = seconds.is_some_and(|seconds| invented(&text, seconds));
        record.text = Some(text.clone());
        record.response = Some(raw.to_string());
        store.keep_dictation(&record)?;
        if let Some(seconds) = seconds {
            store.spend(take.person, Expense::Dictation(seconds), &clock::month(now), now)?;
        }
        Ok(if record.invented { String::new() } else { text })
    }

    fn pause(&self, seconds: Option<u64>) -> Missed {
        let Some(seconds) = seconds else { return Missed::Failed };
        let until = clock::now().saturating_add_unsigned(seconds.saturating_mul(1000));
        *self.paused.lock().unwrap_or_else(PoisonError::into_inner) = Some(until);
        Missed::Paused(until)
    }

    async fn ask(&self, gemini: &Gemini, take: &Take<'_>, settings: &Value) -> Result<(Value, Reply), Refused> {
        let failed = |what: &str, error: reqwest::Error| {
            // Sans l'adresse : elle n'apprend rien.
            Refused { detail: format!("{what} : {}", error.without_url()), pause: None }
        };
        let request = json!({
            "model": gemini.model,
            "input": [{ "type": "audio", "data": STANDARD.encode(take.audio), "mime_type": take.mime }],
            "generation_config": { "transcription_config": settings },
        });
        let asked = self.client.post(&gemini.url).header("x-goog-api-key", &gemini.key).json(&request).send();
        let response = asked.await.map_err(|e| failed("Gemini ne répond pas", e))?;
        let status = response.status();
        let after = response.headers().get(header::RETRY_AFTER).and_then(|after| after.to_str().ok()?.parse().ok());
        let raw: Value = response.json().await.map_err(|e| failed("Gemini répond de travers", e))?;
        if !status.is_success() {
            let why = raw["error"]["message"].as_str().unwrap_or("sans dire pourquoi");
            let pause = (status == StatusCode::TOO_MANY_REQUESTS).then(|| after.unwrap_or(PAUSE));
            return Err(Refused { detail: format!("Gemini refuse ({}) : {why}", status.as_u16()), pause });
        }
        let reply = Reply::deserialize(&raw)
            .map_err(|e| Refused { detail: format!("la réponse de Gemini ne se lit pas : {e}"), pause: None })?;
        match reply.status.as_deref() {
            None | Some("completed") => Ok((raw, reply)),
            Some(status) => Err(Refused { detail: format!("la transcription n'a pas abouti ({status})"), pause: None }),
        }
    }

    /// Garde la voix et rend son chemin sous le dossier des voix ; `None` si le disque refuse.
    async fn keep(&self, audio: &[u8], mime: &str, now: Instant) -> Option<String> {
        let at = Timestamp::from_millisecond(now).ok()?.to_zoned_datetime(TimeZone::system());
        let extension = match mime {
            "audio/mpeg" => "mp3",
            mime => mime.strip_prefix("audio/")?,
        };
        let name = format!("{}-{}.{extension}", at.strftime("%Y-%m/%Y%m%dT%H%M%S"), &id::secret()[..8]);
        let path = self.recordings.join(&name);
        let kept = async {
            tokio::fs::create_dir_all(path.parent()?).await.ok()?;
            tokio::fs::write(&path, audio).await.ok()
        };
        if kept.await.is_none() {
            tracing::error!("dictée : la voix n'a pas pu être gardée dans {}", path.display());
            return None;
        }
        Some(name)
    }

    /// Efface des voix gardées.
    pub fn erase(&self, recordings: &[String]) {
        for name in recordings {
            if let Err(e) = std::fs::remove_file(self.recordings.join(name)) {
                tracing::warn!("dictée : la voix {name} n'a pas pu être effacée : {e}");
            }
        }
    }
}

/// Ce qu'on demande avec la voix : un texte propre, dans la langue du parcours, et les mots qu'on attend.
fn settings(language: Language, notions: &[Notion]) -> Value {
    let mut words: Vec<&str> = Vec::new();
    // Les plus récentes d'abord : c'est d'elles qu'on parle.
    for word in notions.iter().rev().flat_map(|notion| &notion.terms) {
        if words.len() < VOCABULARY && !words.contains(&word.as_str()) {
            words.push(word);
        }
    }
    let mut settings = json!({ "mode": "smart", "language_codes": [language.spoken()] });
    if !words.is_empty() {
        settings["custom_vocabulary"] = json!(words);
    }
    settings
}

/// Un texte trop long pour avoir été dit en ce temps : sur un enregistrement presque vide, il arrive à Gemini de recopier
/// le vocabulaire qu'on lui a donné.
fn invented(text: &str, seconds: f64) -> bool {
    #[expect(clippy::cast_precision_loss, reason = "un texte n'a pas mille milliards de caractères")]
    let length = text.chars().count() as f64;
    length > MARGIN + FASTEST * seconds
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notion(title: &str) -> Notion {
        let terms = crate::titles::terms(title);
        Notion { id: 1, course: "c".into(), rank: 1, title: title.into(), terms, learned_at: 0 }
    }

    #[test]
    fn on_demande_la_langue_du_parcours_et_ses_mots() {
        let notions = ["Moyenne", "Erreur absolue moyenne (MAE)", "La moyenne"].map(notion);
        assert_eq!(
            settings(Language::Ru, &notions),
            json!({ "mode": "smart", "language_codes": ["ru-RU"],
                "custom_vocabulary": ["moyenne", "Erreur absolue moyenne", "MAE", "Moyenne"] })
        );
        assert!(settings(Language::Fr, &[]).get("custom_vocabulary").is_none());
        let many: Vec<Notion> = (0..300).map(|i| notion(&format!("Notion {i}"))).collect();
        assert_eq!(settings(Language::Fr, &many)["custom_vocabulary"].as_array().map(Vec::len), Some(VOCABULARY));
    }

    #[test]
    fn un_texte_trop_long_pour_sa_duree_n_a_pas_ete_dit() {
        // Ce que Gemini a rendu un soir pour 0,4 s de silence : le vocabulaire, recopié.
        assert!(invented(&"'Addition', 'Multiplication', ".repeat(18), 0.4));
        assert!(!invented("Oui, je crois.", 0.4));
        // La parole la plus rapide relevée : 394 caractères en 27,6 s.
        assert!(!invented(&"a".repeat(394), 27.6));
    }

    #[test]
    fn la_reponse_se_lit_avec_ou_sans_parole() {
        let read = |raw: Value| Reply::deserialize(&raw).unwrap();
        let spoken = read(json!({ "status": "completed",
            "steps": [{ "type": "model_output", "content": [{ "type": "text", "text": " Bonjour. " }] }],
            "usage": { "input_tokens_by_modality": [{ "modality": "text", "tokens": 1 }, { "modality": "audio", "tokens": 1500 }] } }));
        assert_eq!((spoken.text().as_str(), spoken.heard()), ("Bonjour.", Some(60.0)));
        let silent = read(json!({ "status": "completed" }));
        assert_eq!((silent.text().as_str(), silent.heard()), ("", None));
    }

    #[test]
    fn les_formats_des_navigateurs() {
        assert_eq!(accepted("audio/webm;codecs=opus"), Some("audio/webm"));
        assert_eq!(accepted("audio/mp4"), Some("audio/m4a"));
        assert_eq!(accepted("text/plain"), None);
    }
}
