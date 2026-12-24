//! Qui entre : la personne connectée, et seulement depuis notre page.

use std::sync::Arc;

use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::App;
use super::refusal::No;
use crate::api::Reason;
use crate::clock;
use crate::store::Person;

/// La personne connectée.
pub struct Learner(pub Person);

/// La même, quand la demande n'est que pour le propriétaire : pour les autres, elle n'existe pas.
pub struct Owner;

impl FromRequestParts<Arc<App>> for Learner {
    type Rejection = No;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, No> {
        // Un autre site du même domaine a pu poser un cookie accentué à côté du nôtre : il ne doit pas le rendre illisible.
        let cookie = parts.headers.get(header::COOKIE).map(|cookie| String::from_utf8_lossy(cookie.as_bytes()));
        // Jamais de personne par défaut : une appli réglée par erreur sur « ouverte à tous » chez portier arrive ici.
        let Some(who) = app.identity.who(cookie.as_deref().unwrap_or_default()).await? else {
            let message = "Tu n'es plus connecté. Recharge la page pour te reconnecter.";
            return Err(No::new(StatusCode::UNAUTHORIZED, Reason::SignedOut, message));
        };
        Ok(Self(app.store.arrive(&who.email, who.owner, clock::now())?))
    }
}

impl FromRequestParts<Arc<App>> for Owner {
    type Rejection = No;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, No> {
        let Learner(person) = Learner::from_request_parts(parts, app).await?;
        if person.owner { Ok(Self) } else { Err(No::not_found("Introuvable.")) }
    }
}

/// Un corps en JSON.
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(No))]
pub struct Body<T>(pub T);

/// Un autre site ne peut rien changer ici avec le cookie de la personne : le navigateur dit d'où vient chaque demande.
pub async fn from_our_page(request: Request, next: Next) -> Response {
    if request.method() == Method::GET || ours(request.headers()) {
        return next.run(request).await;
    }
    No::new(StatusCode::FORBIDDEN, Reason::Foreign, "Cette demande ne vient pas de learnAnything.").into_response()
}

fn ours(headers: &HeaderMap) -> bool {
    let read = |name| headers.get(name).and_then(|value| value.to_str().ok());
    match (read("sec-fetch-site"), read("origin")) {
        (Some(site), _) => site == "same-origin",
        // Un vieux navigateur ne dit que l'origine.
        (None, Some(origin)) => origin.split_once("://").map(|(_, host)| host) == read("host"),
        // Ni l'un ni l'autre : ce n'est pas un navigateur, et personne ne lui a fait envoyer un cookie à son insu.
        (None, None) => true,
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderName;

    use super::*;

    #[test]
    fn seule_notre_page_change_quelque_chose() {
        let from = |headers: &[(&'static str, &'static str)]| {
            let headers = headers.iter().map(|(n, v)| (HeaderName::from_static(n), v.parse().unwrap()));
            ours(&headers.collect())
        };
        assert!(from(&[("sec-fetch-site", "same-origin"), ("origin", "https://learn.exemple.com")]));
        for site in ["same-site", "cross-site", "none"] {
            assert!(!from(&[("sec-fetch-site", site)]), "{site}");
        }
        assert!(from(&[("origin", "https://learn.exemple.com"), ("host", "learn.exemple.com")]));
        assert!(!from(&[("origin", "https://autre.exemple.com"), ("host", "learn.exemple.com")]));
        assert!(!from(&[("origin", "null"), ("host", "learn.exemple.com")]));
        assert!(from(&[]));
    }
}
