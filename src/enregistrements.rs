//! Ce que la dictée a entendu, gardé pour pouvoir y revenir.
//!
//! Chaque dictée laisse deux traces sous `<données>/dictees/` :
//!
//! ```text
//! 2026-12/20261206T172003-1a2b3c4d.webm   l'enregistrement, tel que le navigateur l'a envoyé
//!                                         et tel que Gemini l'a reçu
//! journal.jsonl                           une ligne par dictée : qui, quand, dans quel parcours,
//!                                         quel enregistrement, ce qui a été demandé à Gemini,
//!                                         et ce qu'il a répondu (ou pourquoi ça a échoué)
//! ```
//!
//! C'est Antoine qui l'a voulu : quand quelqu'un dit « j'ai dit ça et il a écrit autre chose »,
//! on réécoute et on compare ; et les enregistrements, avec leur transcription, serviront à
//! essayer d'autres modèles. Rien ici n'est servi par le back : ça se lit sur le disque.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::Value;

pub struct Enregistrements {
    racine: PathBuf,
    verrou: Mutex<()>,
}

/// L'extension d'un enregistrement, d'après son type (ceux de `dictee::genre_connu`).
fn extension(genre: &str) -> &'static str {
    match genre {
        "audio/webm" => "webm",
        "audio/ogg" => "ogg",
        "audio/m4a" => "m4a",
        "audio/aac" => "aac",
        "audio/mpeg" => "mp3",
        "audio/wav" => "wav",
        _ => "audio",
    }
}

impl Enregistrements {
    pub fn ouvrir(donnees: &Path) -> Self {
        Self { racine: donnees.join("dictees"), verrou: Mutex::new(()) }
    }

    /// Garde un enregistrement et rend son chemin sous `dictees/` ; `None` si le disque refuse
    /// (la dictée continue : on perd la trace, pas la transcription).
    pub async fn garder(&self, audio: &[u8], genre: &str) -> Option<String> {
        let instant = chrono::Utc::now();
        let nom = format!("{}-{:08x}.{}", instant.format("%Y-%m/%Y%m%dT%H%M%S"), rand::random::<u32>(), extension(genre));
        let chemin = self.racine.join(&nom);
        let ecrit = async {
            tokio::fs::create_dir_all(chemin.parent().unwrap_or(&self.racine)).await?;
            tokio::fs::write(&chemin, audio).await
        };
        match ecrit.await {
            Ok(()) => Some(nom),
            Err(e) => {
                eprintln!("dictée : impossible de garder l'enregistrement {} : {e}", chemin.display());
                None
            }
        }
    }

    /// Ajoute une ligne au journal des dictées.
    pub fn noter(&self, ligne: &Value) {
        let _verrou = self.verrou.lock().unwrap();
        let ecrit = fs::create_dir_all(&self.racine)
            .and_then(|()| fs::OpenOptions::new().create(true).append(true).open(self.racine.join("journal.jsonl")))
            .and_then(|mut f| writeln!(f, "{ligne}"));
        if let Err(e) = ecrit {
            eprintln!("dictée : impossible d'écrire dictees/journal.jsonl : {e}");
        }
    }
}
