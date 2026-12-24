//! Qui est là : l'identité vient de portier, le programme n'a pas de connexion à lui.
//!
//! En production, un proxy demande à portier, avant chaque requête, si elle peut passer (<https://github.com/AnMaLeNo/portier>).
//! Ici, on lui demande seulement à qui est la session d'une requête reçue, en lui montrant son cookie. On ne croit pas
//! l'en-tête `X-Portier-Email` : un programme de la machine peut nous joindre sans passer par le proxy et l'inventer, alors
//! qu'un cookie ne s'invente pas.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::config;

/// Servi par portier, sur le nom d'hôte de l'appli.
const SIGN_OUT: &str = "/_portier/deconnexion";
/// Le temps pendant lequel on se souvient de ce que portier a dit.
const MEMORY: Duration = Duration::from_secs(60);
const REMEMBERED: usize = 1000;
const PATIENCE: Duration = Duration::from_secs(5);

/// Ce que portier dit d'une session.
#[derive(Debug, Clone, PartialEq)]
pub struct Who {
    pub email: String,
    pub owner: bool,
}

/// Portier ne répond pas : on ne sait pas qui est là, donc personne n'entre.
#[derive(Debug, thiserror::Error)]
#[error("portier ne répond pas : {0}")]
pub struct Unreachable(String);

impl From<reqwest::Error> for Unreachable {
    fn from(error: reqwest::Error) -> Self {
        Self(error.without_url().to_string())
    }
}

pub enum Identity {
    /// Sans portier : une seule personne, propriétaire.
    Alone,
    Portier(Portier),
}

pub struct Portier {
    host: String,
    client: reqwest::Client,
    /// Empreinte d'un cookie → l'échéance de ce souvenir, et la personne.
    known: Mutex<HashMap<[u8; 32], (Instant, Who)>>,
}

#[derive(Deserialize)]
struct Session {
    email: String,
    #[serde(default)]
    proprietaire: bool,
}

#[derive(Deserialize)]
struct Health {
    front: Option<String>,
    adresse: Option<String>,
}

impl Identity {
    pub fn new(portier: Option<config::Portier>) -> reqwest::Result<Self> {
        let Some(config::Portier { socket, host }) = portier else { return Ok(Self::Alone) };
        let client = reqwest::Client::builder().unix_socket(socket).timeout(PATIENCE).build()?;
        Ok(Self::Portier(Portier { host, client, known: Mutex::default() }))
    }

    /// À qui est la session de ce cookie ; `None` : à personne.
    pub async fn who(&self, cookie: &str) -> Result<Option<Who>, Unreachable> {
        match self {
            Self::Alone => Ok(Some(Who { email: "local".into(), owner: true })),
            Self::Portier(_) if cookie.is_empty() => Ok(None),
            Self::Portier(portier) => portier.who(cookie).await,
        }
    }

    /// Où se déconnecter.
    pub fn sign_out(&self) -> Option<&'static str> {
        matches!(self, Self::Portier(_)).then_some(SIGN_OUT)
    }

    /// Où le propriétaire invite des gens, si portier le dit.
    pub async fn portal(&self) -> Option<String> {
        let Self::Portier(portier) = self else { return None };
        let health: Health = portier.client.get("http://portier/sante").send().await.ok()?.json().await.ok()?;
        [health.front, health.adresse].into_iter().flatten().find(|address| address.starts_with("https://"))
    }
}

impl Portier {
    async fn who(&self, cookie: &str) -> Result<Option<Who>, Unreachable> {
        let key: [u8; 32] = Sha256::digest(cookie.as_bytes()).into();
        let now = Instant::now();
        let known = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((until, who)) = known().get(&key)
            && *until > now
        {
            return Ok(Some(who.clone()));
        }
        // Le nom d'hôte vient de nos réglages, jamais de la requête : c'est lui qui lie le cookie à cette appli.
        let asked = self.client.post("http://portier/session").json(&json!({ "hote": self.host, "cookie": cookie }));
        let reply = asked.send().await?;
        if reply.status() == StatusCode::UNAUTHORIZED {
            return Ok(None);
        }
        let session: Session = reply.error_for_status()?.json().await?;
        if session.email.is_empty() {
            return Err(Unreachable("une session sans adresse".into()));
        }
        let who = Who { email: session.email.to_lowercase(), owner: session.proprietaire };
        let mut known = known();
        if known.len() >= REMEMBERED {
            known.retain(|_, (until, _)| *until > now);
        }
        known.insert(key, (now + MEMORY, who.clone()));
        Ok(Some(who))
    }
}
