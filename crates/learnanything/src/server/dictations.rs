//! Recevoir une voix et rendre ce qui a été dit.

use axum::Json;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};

use super::Shared;
use super::courses::find;
use super::entrance::Learner;
use super::refusal::{Answer, No};
use crate::api::{DictationState, Reason, Transcript};
use crate::clock;
use crate::dictation::{Missed, Take, accepted};
use crate::limits::Allowance;

pub async fn dictate(
    State(app): Shared,
    Learner(person): Learner,
    Path(id): Path<String>,
    headers: HeaderMap,
    audio: Result<Bytes, BytesRejection>,
) -> Answer<Json<Transcript>> {
    let course = find(&app, &person, &id)?;
    let now = clock::now();
    if Allowance::of(&app.store, &person, now)?.dictation_exhausted() {
        let day = clock::renewal_day(now);
        let message = format!("Tu as dicté toutes tes minutes de ce mois-ci. Le micro revient le {day}.");
        return Err(No::new(StatusCode::TOO_MANY_REQUESTS, Reason::DictationLimit, message));
    }
    if app.dictation.state(now).0 == DictationState::Off {
        return Err(No::not_found("Il n'y a pas de dictée ici."));
    }
    let read = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let Some(mime) = read(header::CONTENT_TYPE.as_str()).and_then(accepted) else {
        let message = "Cet enregistrement n'est pas dans un format accepté.";
        return Err(No::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, Reason::Invalid, message));
    };
    let audio = audio?;
    if audio.is_empty() {
        return Err(No::invalid("L'enregistrement est vide."));
    }
    let take = Take {
        person: person.id,
        course: &id,
        language: course.language,
        notions: &app.store.notions_of(&id)?,
        audio: &audio,
        mime,
        measured: read("x-duration").and_then(|seconds| seconds.parse().ok()).filter(|s: &f64| s.is_finite()),
    };
    match app.dictation.transcribe(&app.store, take).await {
        Ok(text) => Ok(Json(Transcript { text })),
        Err(Missed::Busy) => {
            let message = "Une autre dictée est en train d'être transcrite. Attends qu'elle ait fini.";
            Err(No::new(StatusCode::CONFLICT, Reason::Busy, message))
        }
        Err(Missed::Paused(until)) => {
            let when = clock::soon(until, clock::now());
            let message = format!("La dictée est en pause : elle revient {when}. En attendant, écris au clavier.");
            Err(No::new(StatusCode::SERVICE_UNAVAILABLE, Reason::DictationPaused, message))
        }
        Err(Missed::Failed) => {
            let message = "La transcription n'a pas marché.";
            Err(No::new(StatusCode::SERVICE_UNAVAILABLE, Reason::DictationFailed, message))
        }
        Err(Missed::Store(error)) => Err(error.into()),
    }
}
