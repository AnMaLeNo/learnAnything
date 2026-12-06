//! Qui est là : l'identité vient de portier, le back n'a pas de connexion à lui.
//!
//! En production, l'appli est derrière un proxy qui demande à portier, avant chaque requête, si
//! elle peut passer (<https://github.com/AnMaLeNo/portier>). Portier fait la connexion Google et
//! les invitations ; ici, on lui demande seulement à qui appartient la session d'une requête reçue,
//! en lui montrant son en-tête `Cookie` (`POST /session` de son API locale, sur un socket Unix).
//! On ne se fie pas à l'en-tête `X-Portier-Email` : un programme de la machine peut joindre le back
//! sans passer par le proxy et l'inventer, alors que le cookie ne s'invente pas.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

/// Servi par portier, sur l'hôte de l'appli.
const DECONNEXION: &str = "/_portier/deconnexion";
/// Le temps pendant lequel une réponse de portier est gardée.
const MEMOIRE: Duration = Duration::from_secs(60);
const DELAI: Duration = Duration::from_secs(5);

/// Portier ne répond pas : on ne sait pas qui est là, donc personne n'entre.
#[derive(Debug)]
pub struct Injoignable(pub String);

/// Ce que portier dit d'une session.
#[derive(Clone, Debug, PartialEq)]
pub struct Qui {
    pub email: String,
    pub proprietaire: bool,
}

/// D'où vient l'identité des personnes.
pub enum Identite {
    /// Sans portier : le serveur est à une seule personne, qui en est la propriétaire.
    Seule,
    Portier(Portier),
}

pub struct Portier {
    /// Le socket de l'API locale de portier.
    socket: PathBuf,
    /// Le nom d'hôte sous lequel l'appli est servie. Il est fixé par les réglages, jamais lu dans la requête.
    hote: String,
    /// Empreinte de l'en-tête `Cookie` → (échéance, identité).
    connus: Mutex<HashMap<String, (Instant, Qui)>>,
    portail: Mutex<Option<String>>,
}

impl Identite {
    pub fn portier(socket: PathBuf, hote: String) -> Self {
        Identite::Portier(Portier { socket, hote, connus: Mutex::new(HashMap::new()), portail: Mutex::new(None) })
    }

    /// L'identité de la session que porte cet en-tête `Cookie` ; `None` s'il n'y en a pas.
    pub async fn qui(&self, cookie: &str) -> Result<Option<Qui>, Injoignable> {
        match self {
            Identite::Seule => Ok(Some(Qui { email: "local".into(), proprietaire: true })),
            Identite::Portier(portier) => portier.qui(cookie).await,
        }
    }

    /// L'adresse où se déconnecter, s'il y a une connexion.
    pub fn deconnexion(&self) -> Option<&'static str> {
        matches!(self, Identite::Portier(_)).then_some(DECONNEXION)
    }

    /// L'adresse de la page où le propriétaire invite des gens, si portier la donne.
    pub async fn portail(&self) -> Option<String> {
        match self {
            Identite::Seule => None,
            Identite::Portier(portier) => portier.portail().await,
        }
    }
}

impl Portier {
    /// Un appel à l'API locale de portier : HTTP sur son socket Unix. Rend le code et le corps.
    async fn appeler(&self, methode: &str, chemin: &str, corps: Option<&Value>) -> Result<(u16, Value), Injoignable> {
        let echange = async {
            let mut liaison = UnixStream::connect(&self.socket).await?;
            let corps = corps.map(Value::to_string).unwrap_or_default();
            let demande = format!(
                "{methode} {chemin} HTTP/1.1\r\nHost: portier\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}",
                corps.len()
            );
            liaison.write_all(demande.as_bytes()).await?;
            let mut reponse = Vec::new();
            liaison.read_to_end(&mut reponse).await?;
            Ok::<_, std::io::Error>(reponse)
        };
        let reponse = tokio::time::timeout(DELAI, echange)
            .await
            .map_err(|_| Injoignable("pas de réponse".into()))?
            .map_err(|e| Injoignable(e.to_string()))?;
        let reponse = String::from_utf8_lossy(&reponse);
        let (entetes, corps) = reponse.split_once("\r\n\r\n").ok_or_else(|| Injoignable("réponse illisible".into()))?;
        let code = entetes.split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or_else(|| Injoignable("réponse illisible".into()))?;
        Ok((code, serde_json::from_str(corps).unwrap_or(Value::Null)))
    }

    async fn qui(&self, cookie: &str) -> Result<Option<Qui>, Injoignable> {
        if cookie.is_empty() {
            return Ok(None);
        }
        let cle = format!("{:x}", Sha256::digest(cookie.as_bytes()));
        let maintenant = Instant::now();
        if let Some((echeance, qui)) = self.connus.lock().unwrap().get(&cle)
            && *echeance > maintenant
        {
            return Ok(Some(qui.clone()));
        }
        let (code, reponse) = self.appeler("POST", "/session", Some(&json!({ "hote": self.hote, "cookie": cookie }))).await?;
        if code == 401 {
            return Ok(None);
        }
        let email = reponse["email"].as_str().filter(|e| code == 200 && !e.is_empty());
        let Some(email) = email else { return Err(Injoignable(format!("réponse inattendue de portier ({code})"))) };
        let qui = Qui { email: email.to_lowercase(), proprietaire: reponse["proprietaire"] == json!(true) };
        let mut connus = self.connus.lock().unwrap();
        if connus.len() > 1000 {
            connus.retain(|_, (echeance, _)| *echeance > maintenant);
        }
        connus.insert(cle, (maintenant + MEMOIRE, qui.clone()));
        Ok(Some(qui))
    }

    async fn portail(&self) -> Option<String> {
        if let Some(portail) = self.portail.lock().unwrap().clone() {
            return Some(portail);
        }
        let (code, reponse) = self.appeler("GET", "/sante", None).await.ok()?;
        let adresse = [&reponse["front"], &reponse["adresse"]]
            .into_iter()
            .filter_map(Value::as_str)
            .find(|a| code == 200 && a.starts_with("https://"))?
            .to_string();
        *self.portail.lock().unwrap() = Some(adresse.clone());
        Some(adresse)
    }
}
