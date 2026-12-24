//! Dire non, avec une phrase faite pour être lue.

use axum::Json;
use axum::extract::rejection::{BytesRejection, JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::api::{Reason, Refusal};
use crate::classroom::Denied;
use crate::dictation::Missed;
use crate::identity::Unknown;
use crate::{clock, store};

const RESTARTING: &str = "L'appli redémarre. Réessaie dans un instant.";
pub const TOO_LONG: &str = "L'enregistrement est trop long.";

/// Un refus et son code HTTP. Jamais 502 ni 504 : Cloudflare les remplace par sa propre page.
#[derive(Debug)]
pub struct No(StatusCode, Refusal);

pub type Answer<T> = Result<T, No>;

impl IntoResponse for No {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

impl No {
    pub fn new(status: StatusCode, reason: Reason, message: impl Into<String>) -> Self {
        Self(status, Refusal { message: message.into(), reason })
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, Reason::Invalid, message)
    }

    pub fn too_large(message: impl Into<String>) -> Self {
        Self::new(StatusCode::PAYLOAD_TOO_LARGE, Reason::Invalid, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, Reason::NotFound, message)
    }

    pub fn no_course() -> Self {
        Self::not_found("Ce parcours n'existe pas, ou plus.")
    }

    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, Reason::Unavailable, message)
    }

    fn internal(detail: &dyn std::fmt::Display) -> Self {
        tracing::error!("{detail}");
        let message = "Quelque chose a cassé de notre côté. Réessaie dans un instant.";
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, Reason::Internal, message)
    }
}

impl From<store::Error> for No {
    fn from(error: store::Error) -> Self {
        // Un autre écran l'a supprimé, entre le moment où on l'a trouvé et celui où on y écrit.
        if store::is_orphan(&error) {
            return Self::no_course();
        }
        Self::internal(&format!("la base : {error}"))
    }
}

impl From<Unknown> for No {
    fn from(unknown: Unknown) -> Self {
        tracing::error!("{unknown}");
        match unknown {
            Unknown::Unreachable(_) => {
                Self::unavailable("Impossible de savoir qui est connecté pour le moment. Réessaie dans un instant.")
            }
            Unknown::Twice => {
                let message = "Ton navigateur se présente avec deux connexions à la fois. Efface les cookies de ce site, puis \
                               recharge la page.";
                Self::new(StatusCode::FORBIDDEN, Reason::Foreign, message)
            }
        }
    }
}

impl From<Denied> for No {
    fn from(denied: Denied) -> Self {
        let busy = |message| Self::new(StatusCode::CONFLICT, Reason::Busy, message);
        match denied {
            Denied::Busy => busy("Le tuteur est déjà en train de répondre."),
            Denied::Elsewhere => busy("Le tuteur te répond déjà dans d'autres parcours. Attends qu'il ait fini."),
            Denied::Nothing => busy("Il n'y a rien à réessayer : le tuteur a répondu."),
            Denied::Closing => Self::unavailable(RESTARTING),
            Denied::Store(error) => error.into(),
        }
    }
}

impl From<Missed> for No {
    fn from(missed: Missed) -> Self {
        let unavailable = |reason, message| Self::new(StatusCode::SERVICE_UNAVAILABLE, reason, message);
        match missed {
            Missed::Busy => {
                let message = "Une autre dictée est en train d'être transcrite. Attends qu'elle ait fini.";
                Self::new(StatusCode::CONFLICT, Reason::Busy, message)
            }
            Missed::Paused(until) => {
                let when = clock::soon(until, clock::now());
                let message = format!("La dictée est en pause : elle revient {when}. En attendant, écris au clavier.");
                unavailable(Reason::DictationPaused, message)
            }
            Missed::Failed => unavailable(Reason::DictationFailed, "La transcription n'a pas marché.".into()),
            Missed::Closing => unavailable(Reason::DictationFailed, RESTARTING.into()),
            Missed::Store(error) => error.into(),
        }
    }
}

impl From<JsonRejection> for No {
    fn from(rejection: JsonRejection) -> Self {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return Self::too_large("C'est trop long. Raccourcis un peu.");
        }
        tracing::warn!("une demande mal formée : {rejection}");
        Self::invalid("Cette demande ne se lit pas. Recharge la page.")
    }
}

/// Seule une voix se reçoit ainsi.
impl From<BytesRejection> for No {
    fn from(rejection: BytesRejection) -> Self {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            return Self::too_large(TOO_LONG);
        }
        let message = "L'enregistrement n'est pas arrivé en entier.";
        Self::new(StatusCode::BAD_REQUEST, Reason::DictationFailed, message)
    }
}

impl From<PathRejection> for No {
    fn from(_: PathRejection) -> Self {
        Self::not_found("Introuvable.")
    }
}

impl From<QueryRejection> for No {
    fn from(_: QueryRejection) -> Self {
        Self::invalid("Cette adresse ne se lit pas.")
    }
}
