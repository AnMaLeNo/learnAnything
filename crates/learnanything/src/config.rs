//! Les réglages du programme, lus dans l'environnement.

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, bail};

/// L'API de Google pour la transcription.
const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
const TRANSCRIBER: &str = "gemini-transcribe-1";

pub const USAGE: &str = "\
learnanything                  lance le serveur

Ses réglages sont dans l'environnement :

  APPRENDRE_ECOUTE             adresse et port (défaut : 127.0.0.1:8420)
  APPRENDRE_DONNEES            dossier des données (défaut : donnees)

  APPRENDRE_CLAUDE             le programme de Claude Code (défaut : claude)
  APPRENDRE_MODELE             le modèle du tuteur (défaut : opus)
  APPRENDRE_EFFORT             son niveau de raisonnement (low, medium, high…)
  CLAUDE_CODE_OAUTH_TOKEN      le compte du tuteur, par « claude setup-token » ; à défaut, la connexion de la machine
  CLAUDE_CONFIG_DIR            où Claude Code garde les sessions du tuteur

  APPRENDRE_PORTIER            le socket de l'API locale de portier ; sans lui, le serveur est à une seule personne
  APPRENDRE_HOTE               le nom d'hôte sous lequel portier connaît l'appli

  APPRENDRE_GEMINI_CLE         la clé d'API de la dictée ; sans elle, pas de micro
  APPRENDRE_TRANSCRIPTION      le modèle qui transcrit (défaut : gemini-transcribe-1)

  TZ                           le fuseau des mois et des heures affichées";

#[derive(Debug, Clone)]
pub struct Config {
    pub data: PathBuf,
    pub claude: Claude,
    /// `None` : une seule personne, propriétaire, sans connexion.
    pub portier: Option<Portier>,
    /// `None` : pas de dictée.
    pub gemini: Option<Gemini>,
    pub rest: Rest,
}

/// Comment lancer le tuteur.
#[derive(Clone)]
pub struct Claude {
    pub program: PathBuf,
    pub model: String,
    pub effort: Option<String>,
    /// Où Claude Code garde ses sessions ; `None` : `~/.claude`, avec la connexion de la machine.
    pub home: Option<PathBuf>,
    /// Le compte du tuteur.
    pub token: Option<String>,
}

impl fmt::Debug for Claude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { program, model, effort, home, token: _ } = self;
        let mut shown = f.debug_struct("Claude");
        shown.field("program", program).field("model", model).field("effort", effort).field("home", home);
        shown.finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct Portier {
    pub socket: PathBuf,
    /// Le nom d'hôte de l'appli : il vient d'ici, jamais de la requête.
    pub host: String,
}

#[derive(Clone)]
pub struct Gemini {
    pub key: String,
    pub url: String,
    pub model: String,
}

impl fmt::Debug for Gemini {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gemini").field("url", &self.url).field("model", &self.model).finish_non_exhaustive()
    }
}

/// Quand faire résumer une grosse session : la personne s'est arrêtée, et Claude l'a encore en cache.
#[derive(Debug, Clone, Copy)]
pub struct Rest {
    /// Le temps sans message.
    pub after: Duration,
    /// La taille de la session, en jetons.
    pub above: u64,
}

impl Default for Rest {
    fn default() -> Self {
        Self { after: Duration::from_secs(45 * 60), above: 100_000 }
    }
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

/// L'adresse où écouter.
pub fn address() -> anyhow::Result<SocketAddr> {
    let written = var("APPRENDRE_ECOUTE").unwrap_or_else(|| "127.0.0.1:8420".into());
    written.parse().with_context(|| format!("APPRENDRE_ECOUTE : « {written} » n'est pas une adresse avec son port"))
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let portier = match (var("APPRENDRE_PORTIER"), var("APPRENDRE_HOTE")) {
            (Some(socket), Some(host)) => Some(Portier { socket: socket.into(), host }),
            (Some(_), None) => bail!("avec APPRENDRE_PORTIER, il faut APPRENDRE_HOTE, le nom d'hôte de l'appli"),
            // Un nom d'hôte annonce plusieurs personnes : sans portier, tout serait ouvert à qui passe.
            (None, Some(_)) => bail!("avec APPRENDRE_HOTE, il faut APPRENDRE_PORTIER, le socket de portier"),
            (None, None) => None,
        };
        Ok(Self {
            data: var("APPRENDRE_DONNEES").unwrap_or_else(|| "donnees".into()).into(),
            claude: Claude {
                program: var("APPRENDRE_CLAUDE").unwrap_or_else(|| "claude".into()).into(),
                model: var("APPRENDRE_MODELE").unwrap_or_else(|| "opus".into()),
                effort: var("APPRENDRE_EFFORT"),
                home: var("CLAUDE_CONFIG_DIR").map(Into::into),
                token: var("CLAUDE_CODE_OAUTH_TOKEN"),
            },
            portier,
            gemini: var("APPRENDRE_GEMINI_CLE").map(|key| Gemini {
                key,
                url: GEMINI.into(),
                model: var("APPRENDRE_TRANSCRIPTION").unwrap_or_else(|| TRANSCRIBER.into()),
            }),
            rest: Rest::default(),
        })
    }
}
