//! Ce qui sert partout : l'heure, les fichiers JSON écrits sans risque, les titres comparés sans accents.

use std::fs;
use std::io::Write;
use std::path::Path;

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// L'instant présent, tel qu'il s'écrit dans les fichiers : `2026-12-06T13:25:33+00:00`.
pub fn maintenant() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S+00:00").to_string()
}

/// Les secondes écoulées depuis 1970, avec leurs fractions.
pub fn horloge() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Lit un fichier JSON ; `None` s'il n'existe pas ou s'il est abîmé.
pub fn lire_json(chemin: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(chemin).ok()?).ok()
}

/// Écrit un fichier JSON dans un fichier voisin puis le renomme : une coupure au mauvais moment ne
/// laisse jamais un fichier à moitié écrit.
pub fn ecrire_json(chemin: &Path, donnees: &Value) -> std::io::Result<()> {
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier)?;
    }
    let provisoire = chemin.with_extension(format!("provisoire-{}", std::process::id()));
    let mut fichier = fs::File::create(&provisoire)?;
    fichier.write_all(serde_json::to_string_pretty(donnees)?.as_bytes())?;
    fichier.write_all(b"\n")?;
    fs::rename(&provisoire, chemin)
}

/// Un texte sans ses accents : « Dérivée » devient « Derivee ».
pub fn sans_accents(texte: &str) -> String {
    texte.nfkd().filter(|c| !is_combining_mark(*c)).collect()
}

/// Les espaces en trop retirés : un seul entre deux mots, aucun au bord.
pub fn espaces_reduits(texte: &str) -> String {
    texte.split_whitespace().collect::<Vec<_>>().join(" ")
}
