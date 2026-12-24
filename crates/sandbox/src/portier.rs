//! La doublure de portier : son API locale, en HTTP sur un socket Unix.
//!
//! Le cookie [`COOKIE`] porte un prénom, qui dit qui est là ; [`OWNER`] est la propriétaire. Comme le vrai, une session ne vaut
//! que pour le nom d'hôte où elle a été ouverte : ici, [`HOST`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use tokio::net::UnixListener;

/// Le nom d'hôte de l'appli.
pub const HOST: &str = "learn.exemple.com";
/// Le cookie qu'il pose dans le navigateur.
pub const COOKIE: &str = "portier_app";
/// Où l'on invite des gens.
pub const FRONT: &str = "https://auth.exemple.com";
/// Le prénom de la propriétaire.
pub const OWNER: &str = "ada";

pub struct Portier {
    pub socket: PathBuf,
    state: Arc<Door>,
}

#[derive(Default)]
struct Door {
    asked: AtomicUsize,
    broken: AtomicBool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shown {
    hote: String,
    cookie: String,
}

/// L'adresse d'une personne, d'après son prénom.
pub fn email(name: &str) -> String {
    format!("{name}@exemple.com")
}

impl Portier {
    pub fn listen(folder: &Path) -> Self {
        let (socket, state) = (folder.join("portier.sock"), Arc::<Door>::default());
        let listener = UnixListener::bind(&socket).unwrap();
        let routes = Router::new()
            .route("/session", post(session))
            .route("/sante", get(health))
            .fallback(|| async { (StatusCode::NOT_FOUND, Json(json!({ "error": "inconnu" }))) })
            .with_state(Arc::clone(&state));
        tokio::spawn(async move { axum::serve(listener, routes).await });
        Self { socket, state }
    }

    /// Combien de fois on lui a demandé à qui était une session.
    pub fn asked(&self) -> usize {
        self.state.asked.load(Ordering::SeqCst)
    }

    /// Le met en panne, ou le répare.
    pub fn break_down(&self, broken: bool) {
        self.state.broken.store(broken, Ordering::SeqCst);
    }
}

async fn session(State(door): State<Arc<Door>>, Json(shown): Json<Shown>) -> Response {
    door.asked.fetch_add(1, Ordering::SeqCst);
    if door.broken.load(Ordering::SeqCst) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "la base est verrouillée" })))
            .into_response();
    }
    let mut cookies = shown.cookie.split(';').filter_map(|pair| pair.trim().split_once('='));
    let name = cookies.find_map(|(name, value)| (name == COOKIE).then_some(value));
    match name.filter(|name| !name.is_empty() && shown.hote == HOST) {
        Some(name) => Json(json!({ "email": email(name), "proprietaire": name == OWNER })).into_response(),
        None => {
            (StatusCode::UNAUTHORIZED, Json(json!({ "error": "pas de session valable pour cet hôte" }))).into_response()
        }
    }
}

async fn health(State(door): State<Arc<Door>>) -> Response {
    if door.broken.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    Json(json!({ "machine": "essai", "nom": "essai", "portail": "auth-essai.exemple.com",
        "adresse": "https://auth-essai.exemple.com", "front": FRONT, "proprietaires": [email(OWNER)] }))
    .into_response()
}
