//! Le programme : le serveur de learnAnything, et les deux services qu'il rend lui-même au tuteur.
//!
//! ```text
//! learnanything                    lance le serveur
//! learnanything noeuds <fichier>   le serveur MCP du tuteur, branché sur les nœuds d'un parcours
//! learnanything resume             écrit la consigne de résumé (pour le crochet de compactage de Claude Code)
//! ```
//!
//! Réglages du serveur, par l'environnement :
//!
//! ```text
//! APPRENDRE_DONNEES   dossier des données (défaut : ./donnees)
//! APPRENDRE_FRONT     dossier du front construit (défaut : ./front/dist)
//! APPRENDRE_ECOUTE    adresse d'écoute (défaut : 127.0.0.1)
//! APPRENDRE_PORT      port (défaut : 8420)
//! APPRENDRE_CLAUDE    le binaire de Claude Code (défaut : claude)
//! APPRENDRE_MODELE    modèle du tuteur (défaut : opus)
//! APPRENDRE_EFFORT    niveau de raisonnement du tuteur (low, medium, high…)
//! APPRENDRE_PORTIER   le socket de l'API locale de portier ; sans lui, le serveur est à une seule personne
//! APPRENDRE_HOTE      le nom d'hôte sous lequel portier connaît l'appli
//! APPRENDRE_GEMINI_CLE   clé d'API Gemini, pour la dictée ; sans elle, pas de micro
//! APPRENDRE_TRANSCRIPTION_MODELE    défaut : gemini-3.5-transcribe
//! APPRENDRE_TRANSCRIPTION_LANGUE    défaut : fr-FR ; vide pour laisser le modèle détecter la langue
//! APPRENDRE_TRANSCRIPTION_MODE      smart (défaut) ou verbatim
//! APPRENDRE_TRANSCRIPTION_ADRESSE   l'adresse de l'API (défaut : celle de Google)
//! ```

use std::env;
use std::path::{Path, PathBuf};
use std::process::exit;

use learnanything::application::{Application, REPOS, Reglages};
use learnanything::dictee::Dictee;
use learnanything::identite::Identite;
use learnanything::tuteur::{COMPACTAGE_AU_REPOS, RESUME, Tuteur};
use learnanything::{http, mcp};
use tokio::signal::unix::{SignalKind, signal};

const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";

fn reglage(nom: &str, defaut: &str) -> String {
    env::var(nom).unwrap_or_else(|_| defaut.to_string())
}

fn present(nom: &str) -> Option<String> {
    env::var(nom).ok().filter(|v| !v.is_empty())
}

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["noeuds", fichier] => return mcp::servir(Path::new(fichier)),
        ["resume"] => return print!("{RESUME}"),
        _ => {
            eprintln!("usage : learnanything | learnanything noeuds <fichier des nœuds (.json)> | learnanything resume");
            exit(2);
        }
    }

    let identite = match (present("APPRENDRE_PORTIER"), present("APPRENDRE_HOTE")) {
        (Some(socket), Some(hote)) => Identite::portier(PathBuf::from(socket), hote),
        (Some(_), None) => {
            eprintln!("APPRENDRE_PORTIER est réglé : il faut aussi APPRENDRE_HOTE, le nom d'hôte de l'appli.");
            exit(2);
        }
        (None, _) => Identite::Seule,
    };
    let comptes = match &identite {
        Identite::Portier(_) => format!("portier, pour {}", reglage("APPRENDRE_HOTE", "")),
        Identite::Seule => "non, une seule personne (pas de portier)".to_string(),
    };
    let dictee = present("APPRENDRE_GEMINI_CLE").map(|cle| Dictee {
        cle,
        adresse: reglage("APPRENDRE_TRANSCRIPTION_ADRESSE", GEMINI),
        modele: reglage("APPRENDRE_TRANSCRIPTION_MODELE", "gemini-3.5-transcribe"),
        langue: reglage("APPRENDRE_TRANSCRIPTION_LANGUE", "fr-FR").trim().to_string(),
        mode: reglage("APPRENDRE_TRANSCRIPTION_MODE", "smart"),
    });
    let reglages = Reglages {
        donnees: PathBuf::from(reglage("APPRENDRE_DONNEES", "donnees")),
        front: PathBuf::from(reglage("APPRENDRE_FRONT", "front/dist")),
        tuteur: Tuteur { claude: reglage("APPRENDRE_CLAUDE", "claude"), modele: reglage("APPRENDRE_MODELE", "opus"), effort: present("APPRENDRE_EFFORT") },
        dictee,
        identite,
        repos: REPOS,
        seuil: COMPACTAGE_AU_REPOS,
    };
    let adresse = format!("{}:{}", reglage("APPRENDRE_ECOUTE", "127.0.0.1"), reglage("APPRENDRE_PORT", "8420"));
    let (donnees, avec_dictee) = (reglages.donnees.clone(), reglages.dictee.is_some());

    let execution = tokio::runtime::Runtime::new().expect("exécution asynchrone");
    execution.block_on(async {
        let app = Application::ouvrir(reglages).unwrap_or_else(|e| {
            eprintln!("impossible d'ouvrir les données ({}) : {e}", donnees.display());
            exit(1);
        });
        let ecoute = tokio::net::TcpListener::bind(&adresse).await.unwrap_or_else(|e| {
            eprintln!("impossible d'écouter sur {adresse} : {e}");
            exit(1);
        });
        println!(
            "learnAnything écoute sur http://{adresse} (données : {} ; dictée : {} ; comptes : {comptes})",
            donnees.display(),
            if avec_dictee { "oui" } else { "non, pas de clé Gemini" }
        );
        // À l'arrêt, on rend la main tout de suite : les réponses en cours sont abandonnées avec leurs tuteurs.
        let (mut interruption, mut arret) = (signal(SignalKind::interrupt()).expect("signal"), signal(SignalKind::terminate()).expect("signal"));
        tokio::select! {
            fin = axum::serve(ecoute, http::routes(app)) => { if let Err(e) = fin { eprintln!("le serveur s'est arrêté : {e}"); } }
            _ = interruption.recv() => {}
            _ = arret.recv() => {}
        }
    });
}
