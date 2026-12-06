//! La dictée : un enregistrement de la voix devient du texte.
//!
//! C'est Gemini qui transcrit, par son modèle fait pour ça (`gemini-3.5-transcribe`, API
//! « interactions »). Le tuteur n'en sait rien : il ne reçoit que le texte, que la personne a relu
//! dans la zone de saisie avant de l'envoyer. La clé de Gemini reste ici : elle ne va ni au front
//! ni au tuteur.

use std::time::Duration;

use base64::Engine;
use serde_json::{Value, json};

/// Octets d'audio acceptés : une demi-heure de parole et plus, sous les 20 Mo d'une requête.
pub const TAILLE_MAX: usize = 12_000_000;
const DELAI: Duration = Duration::from_secs(90);
/// Au-delà, d'après la documentation, le vocabulaire aide moins.
const VOCABULAIRE_MAX: usize = 100;
/// Ce que Gemini compte pour une seconde de voix : son tarif dit 2 $ le million de jetons audio,
/// « soit 0,003 $ la minute », donc 1 500 jetons la minute.
const JETONS_PAR_SECONDE: f64 = 25.0;

/// Les réglages de la dictée, lus dans l'environnement.
#[derive(Clone)]
pub struct Dictee {
    pub cle: String,
    pub adresse: String,
    pub modele: String,
    /// Vide : le modèle détecte la langue.
    pub langue: String,
    /// `smart` (sans les « euh » ni les faux départs, ponctué) ou `verbatim` (mot pour mot).
    pub mode: String,
}

/// Ce que Gemini a rendu pour un enregistrement.
pub struct Transcription {
    pub texte: String,
    /// La durée qu'il dit avoir écoutée, en secondes ; `None` s'il ne la donne pas.
    pub secondes: Option<f64>,
    /// Sa réponse entière, pour le journal des dictées.
    pub reponse: Value,
}

/// La transcription n'a pas abouti ; le message est fait pour être montré.
#[derive(Debug)]
pub struct Echec(pub String);

/// Le type de l'enregistrement tel que Gemini l'attend, ou `None` s'il n'est pas accepté.
/// Ce sont les formats qu'un navigateur enregistre.
pub fn genre_connu(genre: &str) -> Option<&'static str> {
    match genre.split(';').next().unwrap_or("").trim().to_lowercase().as_str() {
        "audio/webm" => Some("audio/webm"),
        "audio/ogg" => Some("audio/ogg"),
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => Some("audio/m4a"), // Safari
        "audio/aac" => Some("audio/aac"),
        "audio/mpeg" => Some("audio/mpeg"),
        "audio/wav" => Some("audio/wav"),
        _ => None,
    }
}

impl Dictee {
    /// Ce qu'on demande à Gemini avec l'enregistrement. `vocabulaire` : des termes attendus (les titres des nœuds).
    pub fn reglages(&self, vocabulaire: &[String]) -> Value {
        let mut reglages = json!({ "mode": self.mode });
        if !self.langue.is_empty() {
            reglages["language_codes"] = json!([self.langue]);
        }
        let mut termes: Vec<String> = Vec::new();
        for terme in vocabulaire.iter().map(|t| crate::outils::espaces_reduits(t)) {
            if !terme.is_empty() && !termes.contains(&terme) {
                termes.push(terme);
            }
        }
        if !termes.is_empty() {
            reglages["custom_vocabulary"] = json!(termes[termes.len().saturating_sub(VOCABULAIRE_MAX)..]);
        }
        reglages
    }

    /// Le corps de la demande de transcription.
    pub fn requete(&self, audio: &[u8], genre: &str, vocabulaire: &[String]) -> Value {
        json!({
            "model": self.modele,
            "input": [{ "type": "audio", "data": base64::engine::general_purpose::STANDARD.encode(audio), "mime_type": genre }],
            "generation_config": { "transcription_config": self.reglages(vocabulaire) },
        })
    }

    /// Fait transcrire un enregistrement.
    pub async fn transcrire(&self, audio: &[u8], genre: &str, vocabulaire: &[String]) -> Result<Transcription, Echec> {
        let reponse = reqwest::Client::new()
            .post(&self.adresse)
            .header("x-goog-api-key", &self.cle)
            .timeout(DELAI)
            .json(&self.requete(audio, genre, vocabulaire))
            .send()
            .await
            .map_err(|e| Echec(format!("Gemini ne répond pas : {e}")))?;
        let code = reponse.status();
        let corps: Value = reponse.json().await.map_err(|e| Echec(format!("Gemini ne répond pas : {e}")))?;
        if !code.is_success() {
            let detail = corps["error"]["message"].as_str().unwrap_or(code.canonical_reason().unwrap_or(""));
            return Err(Echec(format!("Gemini a refusé la transcription ({}) : {detail}", code.as_u16())));
        }
        if let Some(etat) = corps["status"].as_str().filter(|e| *e != "completed") {
            return Err(Echec(format!("La transcription n'a pas abouti ({etat}).")));
        }
        Ok(Transcription { texte: texte_de(&corps), secondes: duree_de(&corps), reponse: corps })
    }
}

/// Le texte transcrit, dans la réponse de l'API.
pub fn texte_de(reponse: &Value) -> String {
    let etapes = reponse["steps"].as_array().or(reponse["outputs"].as_array());
    let mut morceaux = Vec::new();
    for etape in etapes.into_iter().flatten() {
        let contenus = etape["content"].as_array().cloned().unwrap_or_else(|| vec![etape.clone()]);
        morceaux.extend(contenus.iter().filter_map(|c| c["text"].as_str()).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string));
    }
    morceaux.join(" ")
}

/// La durée de l'enregistrement, en secondes, d'après les jetons audio que l'API dit avoir lus.
pub fn duree_de(reponse: &Value) -> Option<f64> {
    reponse["usage"]["input_tokens_by_modality"]
        .as_array()?
        .iter()
        .find(|lu| lu["modality"] == json!("audio"))
        .and_then(|lu| lu["tokens"].as_f64())
        .map(|jetons| jetons / JETONS_PAR_SECONDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demande_a_gemini() {
        let dictee = Dictee { cle: "cle".into(), adresse: String::new(), modele: "gemini-3.5-transcribe".into(), langue: "fr-FR".into(), mode: "smart".into() };
        let vocabulaire = ["Le gradient", " Le  gradient ", "", "La sigmoïde"].map(String::from);
        let demande = dictee.requete(b"son", "audio/webm", &vocabulaire);
        assert_eq!(demande["model"], "gemini-3.5-transcribe");
        assert_eq!(demande["input"], json!([{ "type": "audio", "data": "c29u", "mime_type": "audio/webm" }]));
        assert_eq!(
            demande["generation_config"]["transcription_config"],
            json!({ "mode": "smart", "language_codes": ["fr-FR"], "custom_vocabulary": ["Le gradient", "La sigmoïde"] })
        );
        assert!(dictee.requete(b"son", "audio/webm", &[])["generation_config"]["transcription_config"]["custom_vocabulary"].is_null());
        let reponse = json!({ "status": "completed", "steps": [{ "type": "model_output", "content": [{ "text": " Bonjour. " }] }] });
        assert_eq!(texte_de(&reponse), "Bonjour.");
        assert_eq!(texte_de(&json!({ "status": "completed" })), "");
        // La durée écoutée : 25 jetons audio par seconde, d'après le tarif de Gemini.
        let lu = json!({ "usage": { "input_tokens_by_modality": [{ "modality": "text", "tokens": 1 }, { "modality": "audio", "tokens": 1500 }] } });
        assert_eq!(duree_de(&lu), Some(60.0));
        assert_eq!(duree_de(&json!({ "status": "completed" })), None);
        assert_eq!(genre_connu("audio/mp4"), Some("audio/m4a"));
        assert_eq!(genre_connu("audio/webm;codecs=opus"), Some("audio/webm"));
        assert_eq!(genre_connu("text/plain"), None);
    }
}
