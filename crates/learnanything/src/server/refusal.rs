//! Dire non, avec une phrase faite pour être lue.

use axum::Json;
use axum::extract::rejection::{BytesRejection, JsonRejection, PathRejection, QueryRejection};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};

use crate::api::{Reason, Refusal};
use crate::classroom::Denied;
use crate::identity::Unreachable;
use crate::store;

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
        Self::internal(&format!("la base : {error}"))
    }
}

impl From<Unreachable> for No {
    fn from(error: Unreachable) -> Self {
        tracing::error!("{error}");
        Self::unavailable("Impossible de savoir qui est connecté pour le moment. Réessaie dans un instant.")
    }
}

impl From<Denied> for No {
    fn from(denied: Denied) -> Self {
        let busy = |message| Self::new(StatusCode::CONFLICT, Reason::Busy, message);
        match denied {
            Denied::Busy => busy("Le tuteur est déjà en train de répondre."),
            Denied::Elsewhere => busy("Le tuteur te répond déjà dans d'autres parcours. Attends qu'il ait fini."),
            Denied::Nothing => busy("Il n'y a rien à réessayer : le tuteur a répondu."),
            Denied::Closing => Self::unavailable("L'appli redémarre. Réessaie dans un instant."),
            Denied::Store(error) => error.into(),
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

impl From<BytesRejection> for No {
    fn from(_: BytesRejection) -> Self {
        Self::too_large("L'enregistrement est trop long.")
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
