//! Ce que le back répond au navigateur.
//!
//! ```text
//! GET  /                                  le front (et ses fichiers)
//! GET  /api/moi                           la personne connectée, et si elle a atteint ses limites du mois
//! GET  /api/parcours                      la liste de ses parcours
//! POST /api/parcours                      {"nom", "objectif", "depart", "depuis_notions"} : crée un parcours
//! GET  /api/parcours/<id>                 sa conversation, ses nœuds, et s'il est en train de répondre
//! POST /api/parcours/<id>/messages        {"texte": …} : envoie un message au tuteur ; la réponse arrive au
//!                                         fil de l'eau (text/event-stream : chaque événement a son numéro,
//!                                         ligne « id: », et son contenu en JSON, ligne « data: »)
//! GET  /api/parcours/<id>/flux?depuis=N   reprend le fil de la réponse en cours à partir de l'événement N,
//!                                         après une liaison perdue ; 204 si le tuteur ne répond pas (ou plus)
//! POST /api/parcours/<id>/transcription   un enregistrement de la voix (Content-Type: audio/…) : rend {"texte": …}
//! ```
//!
//! Pour le propriétaire seulement (les autres reçoivent un 404) :
//!
//! ```text
//! GET  /gestion                           la page de gestion : qui se sert de l'appli, combien, avec quelles limites
//! GET  /api/gestion                       les mêmes données
//! POST /api/gestion/limites               {"dollars": x, "minutes": y} : les limites par mois de tout le monde
//!                                         (dollars de tuteur, minutes de dictée) ; l'une, l'autre ou les deux
//! POST /api/gestion/personnes/<id>/limites   pareil pour quelqu'un ; null : la limite de tout le monde
//! ```
//!
//! Le serveur n'a pas de connexion à lui : il demande à portier, qui garde la porte, à qui
//! appartient chaque requête (voir `identite.rs`). Une requête sans identité est refusée, jamais
//! traitée comme une personne par défaut.

use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Map, Value, json};
use tokio_stream::wrappers::ReceiverStream;

use crate::application::{Application, message_dictee, message_limite};
use crate::depot::Introuvable;
use crate::outils::maintenant;
use crate::dictee::{self, genre_connu};
use crate::personnes::{Limite, Personne};
use crate::tour::{Suite, Tour};

type App = Arc<Application>;

/// Octets d'un message : de quoi coller une offre entière, pas un livre.
const TAILLE_MAX: usize = 200_000;
/// Le silence au bout duquel le serveur donne un signe de vie sur une réponse en cours. Il garde la
/// liaison ouverte à travers les proxys, et c'est à son absence que la page reconnaît une liaison morte.
const BATTEMENT: Duration = Duration::from_secs(5);
/// Le front coupe le micro au bout de ce temps, en secondes.
const DICTEE_MAX: f64 = 600.0;

pub fn routes(app: App) -> Router {
    Router::new()
        .route("/api/moi", get(moi))
        .route("/api/gestion", get(gestion))
        .route("/api/gestion/limites", post(limites))
        .route("/api/gestion/personnes/{id}/limites", post(limites_de))
        .route("/api/parcours", get(lister).post(creer))
        .route("/api/parcours/{id}", get(parcours))
        .route("/api/parcours/{id}/flux", get(flux))
        .route("/api/parcours/{id}/messages", post(envoyer))
        .route("/api/parcours/{id}/transcription", post(dicter).layer(DefaultBodyLimit::max(dictee::TAILLE_MAX)))
        .fallback(front)
        .layer(DefaultBodyLimit::max(TAILLE_MAX))
        .layer(axum::middleware::from_fn(journal))
        .with_state(app)
}

/// Une ligne par requête sur la sortie d'erreur : c'est le journal du service.
async fn journal(requete: Request, suite: Next) -> Response {
    let (methode, chemin) = (requete.method().clone(), requete.uri().path().to_string());
    let reponse = suite.run(requete).await;
    eprintln!("{} {methode} {chemin} {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), reponse.status().as_u16());
    reponse
}

fn rendre(code: StatusCode, donnees: Value) -> Response {
    (code, [(header::CACHE_CONTROL, "no-store")], axum::Json(donnees)).into_response()
}

fn erreur(code: StatusCode, message: impl Into<String>) -> Response {
    rendre(code, json!({ "erreur": message.into() }))
}

impl IntoResponse for Introuvable {
    fn into_response(self) -> Response {
        erreur(StatusCode::NOT_FOUND, "Ce parcours n'existe pas.")
    }
}

fn introuvable() -> Response {
    erreur(StatusCode::NOT_FOUND, "Introuvable.")
}

/// La personne connectée. S'il n'y en a pas, la requête est refusée.
struct Moi(Personne);

impl FromRequestParts<App> for Moi {
    type Rejection = Response;

    async fn from_request_parts(parties: &mut Parts, app: &App) -> Result<Self, Response> {
        let cookie = parties.headers.get(header::COOKIE).and_then(|c| c.to_str().ok()).unwrap_or("");
        match app.personne(cookie).await {
            Ok(Some(personne)) => Ok(Moi(personne)),
            // Jamais de personne par défaut : sans identité, on n'entre pas (une appli à comptes
            // réglée par erreur sur « ouverte à tous » chez portier arrive ici).
            Ok(None) => Err(erreur(StatusCode::UNAUTHORIZED, "Tu n'es pas connecté. Recharge la page pour te connecter.")),
            Err(e) => {
                eprintln!("portier ne répond pas : {}", e.0);
                Err(erreur(StatusCode::SERVICE_UNAVAILABLE, "Impossible de savoir qui est connecté pour le moment. Réessaie dans un instant."))
            }
        }
    }
}

/// La même, quand la page n'est que pour le propriétaire : pour les autres, elle n'existe pas.
struct Proprietaire;

impl FromRequestParts<App> for Proprietaire {
    type Rejection = Response;

    async fn from_request_parts(parties: &mut Parts, app: &App) -> Result<Self, Response> {
        let Moi(moi) = Moi::from_request_parts(parties, app).await?;
        if moi.proprietaire { Ok(Proprietaire) } else { Err(introuvable()) }
    }
}

/// Le corps d'une requête, en JSON. Exiger du JSON déclaré empêche un autre site de poster ici par un formulaire.
fn corps_json(entetes: &HeaderMap, corps: Result<Bytes, BytesRejection>) -> Result<Map<String, Value>, Response> {
    let refus = |message: &str| erreur(StatusCode::BAD_REQUEST, message);
    let genre = entetes.get(header::CONTENT_TYPE).and_then(|g| g.to_str().ok()).unwrap_or("");
    if genre.split(';').next().unwrap_or("").trim() != "application/json" {
        return Err(refus("Le corps doit être du JSON (Content-Type: application/json)."));
    }
    let corps = corps.map_err(|_| refus("Message trop long."))?;
    match serde_json::from_slice(if corps.is_empty() { b"{}" } else { &corps[..] }) {
        Ok(Value::Object(objet)) => Ok(objet),
        _ => Err(refus("Un objet JSON est attendu.")),
    }
}

// ------------------------------------------------------------------ La personne et ses parcours

async fn moi(State(app): State<App>, Moi(moi): Moi) -> Response {
    rendre(StatusCode::OK, app.moi(&moi))
}

async fn lister(State(app): State<App>, Moi(moi): Moi) -> Response {
    rendre(StatusCode::OK, json!({ "parcours": app.depot.lister(Some(&moi.id)) }))
}

async fn creer(State(app): State<App>, Moi(moi): Moi, entetes: HeaderMap, corps: Result<Bytes, BytesRejection>) -> Response {
    let corps = match corps_json(&entetes, corps) {
        Ok(corps) => corps,
        Err(refus) => return refus,
    };
    let champ = |nom: &str| corps.get(nom).and_then(Value::as_str).unwrap_or("").to_string();
    let depuis_notions = corps.get("depuis_notions") == Some(&json!(true));
    match app.depot.creer(&champ("nom"), &champ("objectif"), &champ("depart"), depuis_notions, &moi.id) {
        Ok(identifiant) => match app.depot.resume(&identifiant) {
            Ok(resume) => rendre(StatusCode::CREATED, resume),
            Err(e) => e.into_response(),
        },
        Err(refus) => erreur(StatusCode::BAD_REQUEST, refus),
    }
}

async fn parcours(State(app): State<App>, Moi(moi): Moi, Path(identifiant): Path<String>) -> Result<Response, Introuvable> {
    app.depot.dossier(&identifiant, Some(&moi.id))?;
    let mut etat = app.depot.resume(&identifiant)?;
    etat["messages"] = json!(app.depot.messages(&identifiant));
    etat["noeuds"] = json!(app.depot.noeuds(&identifiant));
    etat["en_cours"] = json!(app.en_cours(&identifiant));
    Ok(rendre(StatusCode::OK, etat))
}

// ------------------------------------------------------------------ La réponse du tuteur, au fil de l'eau

async fn envoyer(
    State(app): State<App>,
    Moi(moi): Moi,
    Path(identifiant): Path<String>,
    entetes: HeaderMap,
    corps: Result<Bytes, BytesRejection>,
) -> Result<Response, Introuvable> {
    app.depot.dossier(&identifiant, Some(&moi.id))?;
    if app.personnes.bloquee(&moi) {
        return Ok(erreur(StatusCode::TOO_MANY_REQUESTS, message_limite()));
    }
    let corps = match corps_json(&entetes, corps) {
        Ok(corps) => corps,
        Err(refus) => return Ok(refus),
    };
    let texte = corps.get("texte").and_then(Value::as_str).unwrap_or("").trim();
    if texte.is_empty() {
        return Ok(erreur(StatusCode::BAD_REQUEST, "Le message est vide."));
    }
    Ok(match app.envoyer(&identifiant, texte) {
        Some(tour) => diffuser(tour, 0),
        None => erreur(StatusCode::CONFLICT, "Le tuteur est déjà en train de répondre."),
    })
}

async fn flux(
    State(app): State<App>,
    Moi(moi): Moi,
    Path(identifiant): Path<String>,
    Query(requete): Query<HashMap<String, String>>,
) -> Result<Response, Introuvable> {
    app.depot.dossier(&identifiant, Some(&moi.id))?;
    // Le tuteur a fini (ou n'a rien en cours) : la page relira le parcours.
    let Some(tour) = app.tour(&identifiant) else { return Ok((StatusCode::NO_CONTENT, [(header::CACHE_CONTROL, "no-store")]).into_response()) };
    Ok(match requete.get("depuis").map_or(Ok(0), |d| d.parse()) {
        Ok(depuis) => diffuser(tour, depuis),
        Err(_) => erreur(StatusCode::BAD_REQUEST, "« depuis » est un numéro d'événement."),
    })
}

/// Envoie les événements d'un tour au fil de l'eau, à partir du numéro `depuis`.
fn diffuser(tour: Arc<Tour>, depuis: usize) -> Response {
    let (envoi, reception) = tokio::sync::mpsc::channel::<Result<Bytes, Infallible>>(64);
    tokio::spawn(async move {
        let mut rang = depuis;
        loop {
            let morceau = match tour.suivre(rang, BATTEMENT).await {
                Suite::Evenements(premier, evenements) => {
                    rang = premier + evenements.len();
                    evenements.iter().enumerate().map(|(i, e)| format!("id: {}\ndata: {e}\n\n", premier + i)).collect::<String>()
                }
                // Un commentaire pendant que le tuteur réfléchit : sans lui, un proxy (Cloudflare coupe
                // après 100 s de silence) fermerait la liaison.
                Suite::Silence => ": le tuteur reflechit\n\n".to_string(),
                Suite::Fin => return,
            };
            if envoi.send(Ok(Bytes::from(morceau))).await.is_err() {
                return; // le navigateur est parti : le tour continue sans lui
            }
        }
    });
    let entetes = [
        (header::CONTENT_TYPE, "text/event-stream; charset=utf-8"),
        (header::CACHE_CONTROL, "no-store"),
        (header::HeaderName::from_static("x-accel-buffering"), "no"),
    ];
    (entetes, Body::from_stream(ReceiverStream::new(reception))).into_response()
}

// ------------------------------------------------------------------ La dictée

/// Transcrit l'enregistrement reçu. Les titres des nœuds du parcours servent de vocabulaire attendu.
async fn dicter(
    State(app): State<App>,
    Moi(moi): Moi,
    Path(identifiant): Path<String>,
    entetes: HeaderMap,
    audio: Result<Bytes, BytesRejection>,
) -> Result<Response, Introuvable> {
    app.depot.dossier(&identifiant, Some(&moi.id))?;
    if app.personnes.bloquee(&moi) {
        return Ok(erreur(StatusCode::TOO_MANY_REQUESTS, message_limite()));
    }
    if app.personnes.sans_dictee(&moi) {
        return Ok(erreur(StatusCode::TOO_MANY_REQUESTS, message_dictee()));
    }
    let Some(dictee) = &app.dictee else { return Ok(erreur(StatusCode::SERVICE_UNAVAILABLE, "La dictée n'est pas réglée sur ce serveur.")) };
    // Un type audio/… déclaré, comme le JSON ailleurs : un autre site ne peut pas poster ici.
    let genre = entetes.get(header::CONTENT_TYPE).and_then(|g| g.to_str().ok()).and_then(genre_connu);
    let Some(genre) = genre else { return Ok(erreur(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Cet enregistrement n'est pas dans un format accepté.")) };
    let Ok(audio) = audio else { return Ok(erreur(StatusCode::PAYLOAD_TOO_LARGE, "L'enregistrement est trop long.")) };
    if audio.is_empty() {
        return Ok(erreur(StatusCode::BAD_REQUEST, "L'enregistrement est vide."));
    }
    let titres: Vec<String> = app.depot.noeuds(&identifiant).iter().filter_map(|n| n["titre"].as_str().map(str::to_string)).collect();
    // Tout est gardé (`enregistrements.rs`) : ce que le micro a capté, ce qu'on demande à Gemini, ce qu'il répond.
    let mesuree = entetes.get("x-duree").and_then(|d| d.to_str().ok()).and_then(|d| d.parse::<f64>().ok()).filter(|d| d.is_finite());
    let mut trace = json!({
        "le": maintenant(),
        "personne": moi.id,
        "parcours": identifiant,
        "audio": app.enregistrements.garder(&audio, genre).await,
        "genre": genre,
        "octets": audio.len(),
        "duree_navigateur": mesuree,
        "demande": { "model": dictee.modele, "transcription_config": dictee.reglages(&titres) },
    });
    let depart = Instant::now();
    let transcrit = dictee.transcrire(&audio, genre, &titres).await;
    trace["delai"] = json!((depart.elapsed().as_secs_f64() * 1000.0).round() / 1000.0);
    let transcrit = match transcrit {
        Ok(transcrit) => transcrit,
        Err(echec) => {
            trace["erreur"] = json!(echec.detail);
            app.enregistrements.noter(&trace);
            // Pas 502 : Cloudflare remplace une réponse 502 ou 504 par sa propre page, et le message se perd.
            return Ok(erreur(StatusCode::SERVICE_UNAVAILABLE, echec.message));
        }
    };
    // Un texte trop long pour la durée écoutée n'a pas été dit : la personne n'en reçoit rien, le journal le garde.
    let invente = transcrit.secondes.or(mesuree).is_some_and(|ecoute| dictee::invente(&transcrit.texte, ecoute));
    trace["texte"] = json!(transcrit.texte);
    trace["secondes"] = json!(transcrit.secondes);
    trace["reponse"] = transcrit.reponse;
    if invente {
        trace["invente"] = json!(true);
    }
    app.enregistrements.noter(&trace);
    let secondes = transcrit.secondes.unwrap_or_else(|| {
        // Gemini n'a pas dit ce qu'il a écouté : à défaut, la durée mesurée par le navigateur.
        let secondes = mesuree.map_or(0.0, |d| d.clamp(0.0, DICTEE_MAX));
        eprintln!("dictée : durée non donnée par Gemini, {secondes:.0} s d'après le navigateur");
        secondes
    });
    app.personnes.compter(Some(&moi.id), "dictee", &identifiant, 0.0, secondes);
    Ok(rendre(StatusCode::OK, json!({ "texte": if invente { "" } else { &transcrit.texte } })))
}

// ------------------------------------------------------------------ La gestion, pour le propriétaire

async fn gestion(State(app): State<App>, _: Proprietaire) -> Response {
    rendre(StatusCode::OK, app.gestion().await)
}

/// Les limites demandées dans une requête : « dollars » (le tuteur), « minutes » (la dictée), ou les
/// deux. Tout est vérifié avant de rien régler. `effacable` : `null` est accepté (pour une personne,
/// il remet la limite de tout le monde).
fn limites_demandees(corps: &Map<String, Value>, effacable: bool) -> Result<Vec<(Limite, Option<f64>)>, String> {
    let mut demandees = Vec::new();
    for (nom, limite) in [("dollars", Limite::Tuteur), ("minutes", Limite::Dictee)] {
        match corps.get(nom) {
            None => {}
            Some(Value::Null) if effacable => demandees.push((limite, None)),
            Some(valeur) => demandees.push((limite, Some(limite.valider(valeur)?))),
        }
    }
    if demandees.is_empty() { Err("Il faut « dollars », « minutes », ou les deux.".into()) } else { Ok(demandees) }
}

async fn limites(State(app): State<App>, _: Proprietaire, entetes: HeaderMap, corps: Result<Bytes, BytesRejection>) -> Response {
    let demandees = match corps_json(&entetes, corps).map(|corps| limites_demandees(&corps, false)) {
        Ok(Ok(demandees)) => demandees,
        Ok(Err(refus)) => return erreur(StatusCode::BAD_REQUEST, refus),
        Err(refus) => return refus,
    };
    for (limite, valeur) in demandees {
        if let Some(valeur) = valeur {
            app.personnes.regler_par_defaut(limite, valeur);
        }
    }
    rendre(StatusCode::OK, app.gestion().await)
}

async fn limites_de(
    State(app): State<App>,
    _: Proprietaire,
    Path(personne): Path<String>,
    entetes: HeaderMap,
    corps: Result<Bytes, BytesRejection>,
) -> Response {
    let demandees = match corps_json(&entetes, corps).map(|corps| limites_demandees(&corps, true)) {
        Ok(Ok(demandees)) => demandees,
        Ok(Err(refus)) => return erreur(StatusCode::BAD_REQUEST, refus),
        Err(refus) => return refus,
    };
    for (limite, valeur) in demandees {
        if !app.personnes.regler(&personne, limite, valeur) {
            return erreur(StatusCode::NOT_FOUND, "Cette personne n'existe pas.");
        }
    }
    rendre(StatusCode::OK, app.gestion().await)
}

// ------------------------------------------------------------------ Le front

fn genre_de(chemin: &str) -> &'static str {
    match chemin.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

/// Sert les fichiers du front, tels que son outil de build les a produits. Ceux de `assets/` portent
/// l'empreinte de leur contenu dans leur nom : le navigateur peut les garder pour toujours, et une
/// nouvelle version de la page en appelle d'autres.
async fn front(State(app): State<App>, requete: Request) -> Response {
    let chemin = requete.uri().path().to_string();
    if requete.method() != axum::http::Method::GET || chemin.starts_with("/api/") {
        return introuvable();
    }
    let (mut parties, _) = requete.into_parts();
    let fichier = match chemin.as_str() {
        "/" => "index.html".to_string(),
        "/gestion" => {
            // La page de gestion n'existe que pour le propriétaire.
            if let Err(refus) = Proprietaire::from_request_parts(&mut parties, &app).await {
                return refus;
            }
            "gestion.html".to_string()
        }
        autre => autre.trim_start_matches('/').to_string(),
    };
    if fichier.split('/').any(|segment| segment.is_empty() || segment.starts_with('.')) {
        return introuvable();
    }
    let Ok(corps) = tokio::fs::read(app.front.join(&fichier)).await else { return introuvable() };
    let cache = if fichier.starts_with("assets/") { "max-age=31536000, immutable" } else { "no-cache" };
    let entetes = [(header::CONTENT_TYPE, HeaderValue::from_static(genre_de(&fichier))), (header::CACHE_CONTROL, HeaderValue::from_static(cache))];
    (entetes, corps).into_response()
}
