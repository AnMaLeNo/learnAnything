//! La dictée : un enregistrement de la voix devient du texte, transcrit par Gemini.
//!
//! La clé reste ici : elle ne va ni à la page, ni au tuteur, qui ne reçoit que le texte relu par la personne, ni au journal.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant as Stopwatch};

use axum::body::Bytes;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use jiff::{Timestamp, tz::TimeZone};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::api::{DictationState, Instant, Language, Notion, Trouble};
use crate::config::Gemini;
use crate::store::{self, Expense, Store, Transcribed, Voice};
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
/// Octets par seconde de voix, au débit que la page demande au navigateur : quand rien d'autre ne dit la durée.
const BYTES_PER_SECOND: f64 = 4_000.0;
/// Les voix en même temps, toutes personnes ensemble. Chacune prend jusqu'à cent mégaoctets de mémoire.
const SEATS: u32 = 8;

pub struct Dictation {
    gemini: Option<Gemini>,
    client: reqwest::Client,
    /// Le dossier des voix.
    recordings: PathBuf,
    /// Gemini n'accepte plus rien jusque-là.
    paused: Mutex<Option<Instant>>,
    /// Les personnes qui ont la parole.
    speaking: Mutex<HashSet<i64>>,
    seats: Arc<Semaphore>,
}

/// La parole d'une personne, de la réception de sa voix à la réponse de Gemini. Une à la fois chacune : ce qu'une voix coûte ne
/// se sait qu'à la fin.
pub struct Floor {
    dictation: Arc<Dictation>,
    person: i64,
    _seat: OwnedSemaphorePermit,
}

impl Drop for Floor {
    fn drop(&mut self) {
        locked(&self.dictation.speaking).remove(&self.person);
    }
}

/// Une prise de voix.
pub struct Take {
    pub course: String,
    pub language: Language,
    /// Les notions du parcours : leurs mots sont ceux qu'on attend.
    pub notions: Vec<Notion>,
    pub audio: Bytes,
    pub mime: &'static str,
    /// La durée mesurée par la page, en secondes.
    pub measured: Option<f64>,
}

#[derive(Debug, PartialEq)]
pub enum Missed {
    /// La personne a déjà la parole.
    Busy,
    Paused(Instant),
    /// Le programme s'arrête.
    Closing,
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
        let seats = Arc::new(Semaphore::new(SEATS as usize));
        Ok(Self { gemini, client, recordings, paused: Mutex::default(), speaking: Mutex::default(), seats })
    }

    /// Où en est la dictée, pour tout le monde, et quand elle revient si elle est en pause.
    pub fn state(&self, now: Instant) -> (DictationState, Option<Instant>) {
        if self.gemini.is_none() {
            return (DictationState::Off, None);
        }
        match *locked(&self.paused) {
            Some(until) if until > now => (DictationState::Paused, Some(until)),
            _ => (DictationState::Ready, None),
        }
    }

    /// Donne la parole à une personne. À demander avant de recevoir sa voix, qui peut peser vingt-cinq mégaoctets.
    pub async fn floor(self: &Arc<Self>, person: i64) -> Result<Floor, Missed> {
        if let (_, Some(until)) = self.state(clock::now()) {
            return Err(Missed::Paused(until));
        }
        let seat = self.seats.clone().acquire_owned().await.map_err(|_| Missed::Closing)?;
        if !locked(&self.speaking).insert(person) {
            return Err(Missed::Busy);
        }
        Ok(Floor { dictation: self.clone(), person, _seat: seat })
    }

    /// N'accepte plus de voix, et attend celles qui se transcrivent.
    pub async fn wind_down(&self) {
        // Avoir toutes les places, c'est que plus personne ne parle.
        let _all = self.seats.acquire_many(SEATS).await;
        self.seats.close();
    }

    async fn run(&self, store: &Store, person: i64, take: &Take) -> Result<String, Missed> {
        let Some(gemini) = &self.gemini else { return Err(Missed::Failed) };
        let now = clock::now();
        let settings = settings(take.language, &take.notions);
        let voice = Voice {
            course: take.course.clone(),
            at: now,
            recording: name(take.mime, now),
            mime: take.mime.into(),
            bytes: take.audio.len(),
            measured: take.measured,
            request: json!({ "model": gemini.model, "transcription_config": settings }).to_string(),
        };
        // Notée avant d'être écrite : supprimer le parcours pendant ce temps saura l'effacer.
        let id = store.begin_dictation(&voice)?;
        self.keep(&voice.recording, &take.audio).await;

        let started = Stopwatch::now();
        let reply = self.ask(gemini, take, &settings).await;
        let mut done = Transcribed { waited: started.elapsed().as_secs_f64(), ..Transcribed::default() };
        let mut spent = 0.0;
        let outcome = match reply {
            Ok((raw, reply)) => {
                let text = reply.text();
                done.heard = reply.heard();
                // À défaut de ce qu'il dit avoir écouté, ce que la page a mesuré.
                let known = done.heard.or(take.measured.map(|seconds| seconds.min(LONGEST)));
                spent = known.unwrap_or_else(|| weighed(take.audio.len()));
                done.invented = known.is_some_and(|seconds| invented(&text, seconds));
                done.text = Some(text.clone());
                done.response = Some(raw.to_string());
                Ok(if done.invented { String::new() } else { text })
            }
            Err(Refused { detail, pause }) => {
                let detail = detail.replace(&gemini.key, "(la clé)");
                tracing::warn!("dictée : {detail}");
                store.note_incident(person, Trouble::Dictation, &detail, now)?;
                done.error = Some(detail);
                Err(self.pause(pause))
            }
        };
        // Refusée, elle ne coûte rien à la personne, mais elle compte dans sa journée.
        store.spend(person, Expense::Dictation(spent), &clock::month(now), now)?;
        if !store.end_dictation(id, &done)? {
            self.erase(&[voice.recording]);
        }
        outcome
    }

    fn pause(&self, seconds: Option<u64>) -> Missed {
        let Some(seconds) = seconds else { return Missed::Failed };
        let until = clock::now().saturating_add_unsigned(seconds.saturating_mul(1000));
        *locked(&self.paused) = Some(until);
        Missed::Paused(until)
    }

    async fn ask(&self, gemini: &Gemini, take: &Take, settings: &Value) -> Result<(Value, Reply), Refused> {
        let failed = |what: &str, error: reqwest::Error| {
            // Sans l'adresse : elle n'apprend rien.
            Refused { detail: format!("{what} : {}", error.without_url()), pause: None }
        };
        let request = json!({
            "model": gemini.model,
            "input": [{ "type": "audio", "data": STANDARD.encode(&take.audio), "mime_type": take.mime }],
            "generation_config": { "transcription_config": settings },
        });
        let asked = self.client.post(&gemini.url).header("x-goog-api-key", &gemini.key).json(&request).send();
        let response = asked.await.map_err(|e| failed("Gemini ne répond pas", e))?;
        let status = response.status();
        let after = response.headers().get(header::RETRY_AFTER).and_then(|after| after.to_str().ok()?.parse().ok());
        let body = response.text().await.map_err(|e| failed("Gemini s'interrompt", e))?;
        // Un refus vaut par son code, même quand ce qui l'accompagne ne se lit pas.
        let raw: Option<Value> = serde_json::from_str(&body).ok();
        if !status.is_success() {
            let why = raw.as_ref().and_then(|raw| raw["error"]["message"].as_str()).unwrap_or("sans dire pourquoi");
            let pause = (status == StatusCode::TOO_MANY_REQUESTS).then(|| after.unwrap_or(PAUSE));
            return Err(Refused { detail: format!("Gemini refuse ({}) : {why}", status.as_u16()), pause });
        }
        let raw = raw.ok_or_else(|| Refused { detail: "Gemini répond de travers".into(), pause: None })?;
        let reply = Reply::deserialize(&raw)
            .map_err(|e| Refused { detail: format!("la réponse de Gemini ne se lit pas : {e}"), pause: None })?;
        match reply.status.as_deref() {
            None | Some("completed") => Ok((raw, reply)),
            Some(status) => Err(Refused { detail: format!("la transcription n'a pas abouti ({status})"), pause: None }),
        }
    }

    /// Garde la voix. Si le disque refuse, la dictée continue : on perd la trace, pas ce qui a été dit.
    async fn keep(&self, recording: &str, audio: &[u8]) {
        let path = self.recordings.join(recording);
        let kept = async {
            if let Some(month) = path.parent() {
                tokio::fs::create_dir_all(month).await?;
            }
            tokio::fs::write(&path, audio).await
        };
        if let Err(e) = kept.await {
            tracing::error!("dictée : la voix n'a pas pu être gardée dans {} : {e}", path.display());
        }
    }

    /// Efface des voix gardées.
    pub fn erase(&self, recordings: &[String]) {
        for name in recordings {
            let path = self.recordings.join(name);
            if path.exists()
                && let Err(e) = std::fs::remove_file(path)
            {
                tracing::warn!("dictée : la voix {name} n'a pas pu être effacée : {e}");
            }
        }
    }
}

impl Floor {
    /// Fait transcrire une prise, la garde et la compte. Un texte vide : rien n'a été entendu.
    pub async fn transcribe(self, store: &Arc<Store>, take: Take) -> Result<String, Missed> {
        let store = store.clone();
        // Dans sa propre tâche : la page peut se fermer, la dictée se garde et se compte quand même.
        let transcribed = tokio::spawn(async move { self.dictation.run(&store, self.person, &take).await });
        transcribed.await.unwrap_or_else(|panic| {
            tracing::error!("dictée : {panic}");
            Err(Missed::Failed)
        })
    }
}

/// Le nom du fichier d'une voix, rangé par mois.
fn name(mime: &str, now: Instant) -> String {
    let at = Timestamp::from_millisecond(now).unwrap_or_default().to_zoned_datetime(TimeZone::system());
    let extension = match mime {
        "audio/mpeg" => "mp3",
        mime => mime.strip_prefix("audio/").unwrap_or("audio"),
    };
    format!("{}-{}.{extension}", at.strftime("%Y-%m/%Y%m%dT%H%M%S"), &id::secret()[..8])
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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

/// La durée d'une voix d'après son poids.
fn weighed(bytes: usize) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "vingt-cinq millions au plus")]
    let bytes = bytes as f64;
    (bytes / BYTES_PER_SECOND).min(LONGEST)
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
