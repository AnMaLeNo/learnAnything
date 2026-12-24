//! La doublure de Gemini : l'API « interactions » de Google, réduite à la transcription d'une voix.
//!
//! Elle refuse une demande qui n'a pas la forme attendue, comme le vrai : un essai casse si l'appel change.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;

pub const KEY: &str = "cle-d-essai";
const TOKENS_PER_SECOND: f64 = 25.0;

pub struct Gemini {
    pub url: String,
    state: Arc<Ear>,
}

struct Ear {
    reply: Mutex<Reply>,
    delay: Mutex<Duration>,
    asked: Mutex<Vec<Asked>>,
    /// Vrai : il garde ses réponses pour lui.
    held: watch::Sender<bool>,
}

/// Ce qu'il répond à une voix.
#[derive(Debug, Clone)]
pub enum Reply {
    /// Ce qu'il a entendu. `seconds` : la durée qu'il dit avoir écoutée, s'il la dit.
    Heard {
        text: String,
        seconds: Option<f64>,
    },
    /// Tour à tour, une phrase par langue demandée : `fr-FR`, `ru-RU`… Pour la démonstration.
    Spoken(Vec<(&'static str, Vec<&'static str>)>),
    /// Il n'a presque rien entendu, et recopie le vocabulaire qu'on lui a donné.
    Parrot {
        seconds: f64,
    },
    /// Il n'y avait rien à entendre : il dit ce qu'il a écouté, et ne rend aucun texte.
    Silence {
        seconds: f64,
    },
    /// La transcription n'est pas allée au bout : `incomplete`, `failed`…
    Unfinished(&'static str),
    Broken,
    /// La clé n'est plus bonne, et il la répète dans son refus, comme Google le fait.
    Suspended,
    /// Il n'accepte plus rien, pendant tant de secondes s'il le dit.
    Refused {
        retry_after: Option<u64>,
    },
    /// Un intermédiaire refuse à sa place, avec une page au lieu de JSON.
    Turned {
        retry_after: u64,
    },
}

/// Une demande reçue.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub key: String,
    pub model: String,
    pub mime: String,
    pub audio: Vec<u8>,
    pub mode: String,
    pub languages: Vec<String>,
    pub vocabulary: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    model: String,
    input: [Voice; 1],
    generation_config: Generation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Voice {
    #[serde(rename = "type")]
    kind: String,
    data: String,
    mime_type: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Generation {
    transcription_config: Transcription,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transcription {
    mode: String,
    language_codes: Vec<String>,
    #[serde(default)]
    custom_vocabulary: Vec<String>,
}

impl Gemini {
    pub async fn listen() -> Self {
        let state = Arc::new(Ear {
            reply: Mutex::new(Reply::Heard { text: "Bonjour le tuteur.".into(), seconds: Some(30.0) }),
            delay: Mutex::default(),
            asked: Mutex::default(),
            held: watch::Sender::new(false),
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1beta/interactions", listener.local_addr().unwrap());
        let routes = Router::new()
            .route("/v1beta/interactions", post(transcribe))
            .layer(DefaultBodyLimit::max(64_000_000))
            .with_state(Arc::clone(&state));
        tokio::spawn(async move { axum::serve(listener, routes).await });
        Self { url, state }
    }

    /// Ce qu'il répondra désormais.
    pub fn replies(&self, reply: Reply) {
        *lock(&self.state.reply) = reply;
    }

    pub fn hears(&self, text: &str, seconds: f64) {
        self.replies(Reply::Heard { text: text.into(), seconds: Some(seconds) });
    }

    /// Le temps qu'il met à répondre.
    pub fn takes(&self, delay: Duration) {
        *lock(&self.state.delay) = delay;
    }

    /// Lui fait garder ses réponses, jusqu'à `hold(false)`.
    pub fn hold(&self, held: bool) {
        self.state.held.send_replace(held);
    }

    /// Tout ce qu'on lui a demandé.
    pub fn asked(&self) -> Vec<Asked> {
        lock(&self.state.asked).clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap()
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": { "message": message, "code": status.as_u16() } }))).into_response()
}

async fn transcribe(State(ear): State<Arc<Ear>>, headers: HeaderMap, Json(request): Json<Value>) -> Response {
    let Request { model, input: [voice], generation_config } = match Request::deserialize(request) {
        Ok(request) => request,
        Err(why) => return error(StatusCode::BAD_REQUEST, &format!("Invalid JSON payload received. {why}")),
    };
    let Ok(audio) = STANDARD.decode(voice.data) else {
        return error(StatusCode::BAD_REQUEST, "Base64 decoding failed");
    };
    if voice.kind != "audio" {
        return error(StatusCode::BAD_REQUEST, "Unsupported input type");
    }
    let Transcription { mode, language_codes: languages, custom_vocabulary: vocabulary } =
        generation_config.transcription_config;
    let key = headers.get("x-goog-api-key").and_then(|key| key.to_str().ok()).unwrap_or_default().to_owned();
    let asked = Asked { key, model, mime: voice.mime_type, audio, mode, languages, vocabulary };
    let rank = {
        let mut all = lock(&ear.asked);
        all.push(asked.clone());
        all.len() - 1
    };
    let delay = *lock(&ear.delay);
    tokio::time::sleep(delay).await;
    let _ = ear.held.subscribe().wait_for(|held| !held).await;

    let reply = lock(&ear.reply).clone();
    match reply {
        Reply::Heard { text, seconds } => heard(Some(&text), seconds),
        Reply::Silence { seconds } => heard(None, Some(seconds)),
        Reply::Spoken(languages) => {
            let wanted = asked.languages.first().map_or("", String::as_str);
            let (_, phrases) = languages.iter().find(|(code, _)| *code == wanted).unwrap_or(&languages[0]);
            heard(Some(phrases[rank % phrases.len()]), Some(8.0))
        }
        Reply::Parrot { seconds } => {
            let copied = asked.vocabulary.iter().map(|word| format!("'{word}'")).collect::<Vec<_>>().join(", ");
            heard(Some(&vec![copied; 18].join(", ")), Some(seconds))
        }
        Reply::Unfinished(status) => Json(json!({ "status": status })).into_response(),
        Reply::Broken => error(StatusCode::INTERNAL_SERVER_ERROR, "An internal error has occurred."),
        Reply::Suspended => {
            let why = format!("Permission denied: Consumer 'api_key:{}' has been suspended.", asked.key);
            error(StatusCode::FORBIDDEN, &why)
        }
        Reply::Turned { retry_after } => {
            let page = (StatusCode::TOO_MANY_REQUESTS, Html("<h1>429</h1>"));
            ([(header::RETRY_AFTER, retry_after)], page).into_response()
        }
        Reply::Refused { retry_after } => {
            let mut refusal =
                error(StatusCode::TOO_MANY_REQUESTS, "Rate limit exceeded (limit: 100 requests per day on Tier 1).");
            if let Some(seconds) = retry_after {
                refusal.headers_mut().insert(header::RETRY_AFTER, seconds.into());
            }
            refusal
        }
    }
}

fn heard(text: Option<&str>, seconds: Option<f64>) -> Response {
    let mut reply = json!({ "status": "completed" });
    if let Some(text) = text {
        reply["steps"] = json!([{ "type": "model_output", "content": [{ "type": "text", "text": text }] }]);
    }
    if let Some(seconds) = seconds {
        let tokens = (seconds * TOKENS_PER_SECOND).round();
        reply["usage"] = json!({ "input_tokens_by_modality": [
            { "modality": "text", "tokens": 1 },
            { "modality": "audio", "tokens": tokens },
        ] });
    }
    Json(reply).into_response()
}
