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
/// Ce qu'une personne dit au plus, en caractères par seconde : le double d'une parole très rapide.
const DEBIT_MAX: f64 = 30.0;
/// Les caractères laissés en plus à un enregistrement très court, dont la durée est mal connue.
const MARGE: f64 = 20.0;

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

/// La transcription n'a pas abouti.
#[derive(Debug)]
pub struct Echec {
    /// Ce qu'on montre à la personne.
    pub message: String,
    /// Ce qui s'est passé, pour le journal des dictées.
    pub detail: String,
}

impl Echec {
    fn dit(detail: String) -> Self {
        Self { message: detail.clone(), detail }
    }
}

/// Ce qu'on dit à la personne quand Gemini n'accepte plus de transcription : il en limite le nombre
/// par minute et par jour. `attente` : les secondes au bout desquelles il dit de revenir.
pub fn message_de_quota(attente: Option<u64>) -> String {
    let quand = match attente {
        Some(s) if s >= 3600 => format!("dans {} h environ", (s + 1800) / 3600),
        Some(s) if s >= 90 => format!("dans {} min environ", (s + 30) / 60),
        Some(_) => "dans une minute".to_string(),
        None => "plus tard".to_string(),
    };
    format!("La dictée a atteint la limite de Gemini : elle reviendra {quand}. En attendant, écris au clavier.")
}

/// Vrai si ce texte est trop long pour avoir été dit en `secondes` : Gemini l'a inventé. Sur un
/// enregistrement presque vide, il lui arrive de recopier le vocabulaire qu'on lui a donné.
pub fn invente(texte: &str, secondes: f64) -> bool {
    texte.chars().count() as f64 > MARGE + DEBIT_MAX * secondes
}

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
            .map_err(|e| Echec::dit(format!("Gemini ne répond pas : {e}")))?;
        let code = reponse.status();
        let attente = reponse.headers().get(reqwest::header::RETRY_AFTER).and_then(|a| a.to_str().ok()).and_then(|a| a.parse::<u64>().ok());
        let corps: Value = reponse.json().await.map_err(|e| Echec::dit(format!("Gemini ne répond pas : {e}")))?;
        if !code.is_success() {
            let raison = corps["error"]["message"].as_str().unwrap_or(code.canonical_reason().unwrap_or(""));
            let detail = format!("Gemini a refusé la transcription ({}) : {raison}", code.as_u16());
            return Err(if code == reqwest::StatusCode::TOO_MANY_REQUESTS { Echec { message: message_de_quota(attente), detail } } else { Echec::dit(detail) });
        }
        if let Some(etat) = corps["status"].as_str().filter(|e| *e != "completed") {
            return Err(Echec::dit(format!("La transcription n'a pas abouti ({etat}).")));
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
        // Ce que Gemini a rendu pour 0,4 s de silence : le vocabulaire recopié. Une parole rapide, elle, passe.
        assert!(invente(&"'Addition', 'Multiplication', ".repeat(18), 0.4));
        assert!(!invente("Oui, je crois que j'ai compris.", 0.4) && !invente(&"a".repeat(394), 27.6));
        assert_eq!(message_de_quota(Some(34130)), "La dictée a atteint la limite de Gemini : elle reviendra dans 9 h environ. En attendant, écris au clavier.");
        assert!(message_de_quota(Some(600)).contains("dans 10 min environ") && message_de_quota(Some(20)).contains("dans une minute") && message_de_quota(None).contains("plus tard"));
    }
}
