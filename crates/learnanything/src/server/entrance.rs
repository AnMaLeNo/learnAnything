//! Qui entre : la personne connectée, et seulement depuis notre page.

use std::net::{IpAddr, SocketAddr};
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
use crate::identity::Identity;
use crate::store::Person;

/// La personne connectée.
pub struct Learner(pub Person);

/// La même, quand la demande n'est que pour le propriétaire : pour les autres, elle n'existe pas.
pub struct Owner;

impl FromRequestParts<Arc<App>> for Learner {
    type Rejection = No;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Result<Self, No> {
        // Sans portier, tout est à qui passe : un site d'ailleurs, dont le nom mènerait à cette machine, serait chez lui.
        if matches!(app.identity, Identity::Alone) && !by_address(&parts.headers) {
            let message = "Sans connexion, learnAnything ne répond pas sous un nom de domaine : ouvre-le par l'adresse de la \
                           machine, comme 127.0.0.1.";
            return Err(No::new(StatusCode::FORBIDDEN, Reason::Foreign, message));
        }
        // Un autre site du même domaine a pu poser un cookie accentué à côté du nôtre : il ne doit pas le rendre illisible.
        let cookies = parts.headers.get_all(header::COOKIE).iter().map(|line| String::from_utf8_lossy(line.as_bytes()));
        let cookie = cookies.collect::<Vec<_>>().join("; ");
        // Jamais de personne par défaut : une appli réglée par erreur sur « ouverte à tous » chez portier arrive ici.
        let Some(who) = app.identity.who(&cookie).await? else {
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

/// La page est ouverte par une adresse IP, ou par `localhost` : un nom de domaine, lui, peut être à n'importe qui.
fn by_address(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|host| host.to_str().ok()) else { return false };
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let address = host.trim_matches(['[', ']']);
    name == "localhost" || host.parse::<SocketAddr>().is_ok() || address.parse::<IpAddr>().is_ok()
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

    #[test]
    fn un_nom_de_domaine_n_est_pas_une_adresse() {
        let from = |host: &str| by_address(&[(header::HOST, host.parse().unwrap())].into_iter().collect());
        for host in ["localhost", "localhost:8420", "127.0.0.1:8420", "192.168.1.20", "[::1]:8420", "[::1]"] {
            assert!(from(host), "{host}");
        }
        for host in ["mechant.exemple.org:8420", "localhost.exemple.org", "127.0.0.1.exemple.org", ""] {
            assert!(!from(host), "{host}");
        }
        assert!(!by_address(&HeaderMap::new()));
    }
}
