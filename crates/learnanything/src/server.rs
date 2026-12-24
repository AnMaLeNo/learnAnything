//! Ce que le programme répond au navigateur. Le contrat est en tête de `api.rs`.

mod admin;
mod courses;
mod dictations;
mod entrance;
mod live;
mod pages;
mod refusal;

use std::sync::Arc;
use std::time::{Duration, Instant as Stopwatch};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderValue, Method, header};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::Response;
use axum::routing::{get, post, put};
use tokio::sync::watch;
use tower_http::timeout::RequestBodyTimeoutLayer;

use crate::classroom::Classroom;
use crate::dictation::{self, Dictation};
use crate::identity::Identity;
use crate::store::Store;
pub use live::Flows;

/// Octets d'un message, ou d'un objectif : de quoi coller un long document, pas un livre.
const LARGEST: usize = 200_000;

/// Un envoi qui n'avance plus pendant ce temps est abandonné : un téléphone qui perd le réseau ne le dit pas.
const STALLED: Duration = Duration::from_secs(20);

/// Rien ne vient d'ailleurs. Les dessins du tuteur sont des images `data:` ; les formules posent leurs mesures en style.
const POLICY: &str = "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; \
                      base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

pub struct App {
    pub store: Arc<Store>,
    pub classroom: Arc<Classroom>,
    pub dictation: Arc<Dictation>,
    pub identity: Identity,
    pub flows: Flows,
    /// Vrai quand le programme s'arrête : les flux se ferment.
    pub closed: watch::Receiver<bool>,
}

type Shared = State<Arc<App>>;

pub fn router(app: App) -> Router {
    let app = Arc::new(app);
    let voice = DefaultBodyLimit::max(dictation::LARGEST);
    Router::new()
        .route("/api/me", get(courses::me))
        .route("/api/courses", get(courses::list).post(courses::create))
        .route("/api/courses/{id}", put(courses::edit).delete(courses::remove))
        .route("/api/courses/{id}/live", get(live::live))
        .route("/api/courses/{id}/entries", get(courses::entries))
        .route("/api/courses/{id}/messages", post(courses::say))
        .route("/api/courses/{id}/retry", post(courses::retry))
        .route("/api/courses/{id}/dictations", post(dictations::dictate).layer(voice))
        .route("/api/notions", get(courses::notions))
        .route("/api/notions/{id}", get(courses::explanation))
        .route("/api/admin", get(admin::admin))
        .route("/api/admin/limits", put(admin::set_limits))
        .route("/api/admin/people/{id}/limits", put(admin::set_own_limits))
        .fallback(pages::page)
        .layer(DefaultBodyLimit::max(LARGEST))
        .layer(RequestBodyTimeoutLayer::new(STALLED))
        .layer(from_fn(entrance::from_our_page))
        .layer(from_fn_with_state(HeaderValue::from_static(pages::version()), dress))
        .layer(from_fn(log))
        .with_state(app)
}

/// Ce que porte toute réponse.
async fn dress(State(version): State<HeaderValue>, request: Request, next: Next) -> Response {
    let api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert("x-version", version);
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLICY));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    if api {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

/// Une ligne par demande à l'API : c'est le journal du service. Les fichiers de la page n'apprennent rien.
async fn log(request: Request, next: Next) -> Response {
    let (method, path) = (request.method().clone(), request.uri().path().to_string());
    let started = Stopwatch::now();
    let response = next.run(request).await;
    if path.starts_with("/api/") || method != Method::GET {
        tracing::info!("{method} {path} {} ({} ms)", response.status().as_u16(), started.elapsed().as_millis());
    }
    response
}
