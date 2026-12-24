//! Recevoir une voix et rendre ce qui a été dit.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{FromRequest, Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};

use super::courses::find;
use super::entrance::Learner;
use super::refusal::{Answer, No, TOO_LONG};
use super::{App, Shared};
use crate::api::{DictationState, Reason, Transcript};
use crate::dictation::{LARGEST, Take, accepted};
use crate::limits::Allowance;
use crate::store::Person;
use crate::{clock, limits};

pub async fn dictate(
    State(app): Shared,
    Learner(person): Learner,
    Path(id): Path<String>,
    headers: HeaderMap,
    request: Request,
) -> Answer<Json<Transcript>> {
    let course = find(&app, &person, &id)?;
    allowed(&app, &person)?;
    let read = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let Some(mime) = read(header::CONTENT_TYPE.as_str()).and_then(accepted) else {
        let message = "Cet enregistrement n'est pas dans un format accepté.";
        return Err(No::new(StatusCode::UNSUPPORTED_MEDIA_TYPE, Reason::Invalid, message));
    };
    let measured = read("x-duration").and_then(|seconds| seconds.parse().ok());
    let announced = read(header::CONTENT_LENGTH.as_str()).and_then(|length| length.parse().ok());
    if announced.is_some_and(|length: usize| length > LARGEST) {
        return Err(No::too_large(TOO_LONG));
    }
    // Tout ce qui peut se refuser l'est avant de recevoir la voix.
    let floor = app.dictation.floor(person.id).await?;
    let audio = Bytes::from_request(request, &()).await?;
    if audio.is_empty() {
        return Err(No::invalid("L'enregistrement est vide."));
    }
    let take = Take {
        course: course.id,
        language: course.language,
        notions: app.store.notions_of(&id)?,
        audio,
        mime,
        measured: measured.filter(|seconds: &f64| seconds.is_finite() && *seconds > 0.0),
    };
    Ok(Json(Transcript { text: floor.transcribe(&app.store, take).await? }))
}

fn allowed(app: &App, person: &Person) -> Answer<()> {
    let now = clock::now();
    if app.dictation.state(now).0 == DictationState::Off {
        return Err(No::not_found("Il n'y a pas de dictée ici."));
    }
    let exhausted = |message| Err(No::new(StatusCode::TOO_MANY_REQUESTS, Reason::DictationLimit, message));
    if Allowance::of(&app.store, person, now)?.dictation_exhausted() {
        let day = clock::renewal_day(now);
        return exhausted(format!("Tu as dicté toutes tes minutes de ce mois-ci. Le micro revient le {day}."));
    }
    if let Some(until) = limits::silent_until(&app.store, person, now)? {
        let when = clock::soon(until, now);
        return exhausted(format!(
            "Tu as dicté énormément depuis hier. Le micro revient {when} : en attendant, écris."
        ));
    }
    Ok(())
}
