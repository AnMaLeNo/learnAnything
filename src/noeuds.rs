//! Les nœuds d'un parcours : les notions que la personne a apprises.
//!
//! Un nœud est une notion apprise : un titre, et l'explication que le tuteur en a donnée, pour
//! qu'elle puisse la relire plus tard. Les nœuds d'un parcours tiennent dans un fichier JSON, que
//! seul le serveur MCP du tuteur écrit (voir `mcp.rs`).

use std::path::Path;

use serde_json::{Value, json};

use crate::outils::{ecrire_json, espaces_reduits, lire_json, maintenant, sans_accents};

/// Une demande refusée ; le message est rendu tel quel au modèle.
#[derive(Debug, PartialEq)]
pub struct Refus(pub String);

/// La forme de comparaison d'un titre : sans accents, sans casse, espaces réduits.
fn cle(titre: &str) -> String {
    espaces_reduits(&sans_accents(titre).to_lowercase())
}

/// Les nœuds du fichier, dans l'ordre où ils ont été créés.
pub fn lire(chemin: &Path) -> Result<Vec<Value>, Refus> {
    if !chemin.exists() {
        return Ok(Vec::new());
    }
    lire_json(chemin)
        .and_then(|v| v.get("noeuds").and_then(Value::as_array).cloned())
        .ok_or_else(|| Refus(format!("Le fichier des nœuds est illisible ou abîmé ({}).", chemin.display())))
}

pub fn lister_noeuds(chemin: &Path, avec_explications: bool) -> Result<String, Refus> {
    let noeuds = lire(chemin)?;
    if noeuds.is_empty() {
        return Ok("Aucun nœud pour l'instant : la personne n'a encore appris aucune notion ici.".into());
    }
    let mut lignes = vec![format!("Notions apprises ({}), dans l'ordre :", noeuds.len())];
    for (rang, n) in noeuds.iter().enumerate() {
        lignes.push(format!("{}. {}", rang + 1, n["titre"].as_str().unwrap_or("")));
        if avec_explications {
            lignes.extend([String::new(), n["explication"].as_str().unwrap_or("").to_string(), String::new()]);
        }
    }
    Ok(lignes.join("\n"))
}

pub fn creer_noeud(chemin: &Path, titre: &str, explication: &str) -> Result<String, Refus> {
    let titre = espaces_reduits(titre);
    let explication = explication.trim();
    if titre.is_empty() {
        return Err(Refus("Le titre est vide.".into()));
    }
    if explication.is_empty() {
        return Err(Refus("L'explication est vide : mets-y l'explication que tu as donnée à la personne.".into()));
    }
    let mut noeuds = lire(chemin)?;
    if let Some(existant) = noeuds.iter().find(|n| cle(n["titre"].as_str().unwrap_or("")) == cle(&titre)) {
        return Err(Refus(format!("Le nœud « {} » existe déjà.", existant["titre"].as_str().unwrap_or(""))));
    }
    let identifiant = noeuds.iter().filter_map(|n| n["id"].as_u64()).max().unwrap_or(0) + 1;
    noeuds.push(json!({ "id": identifiant, "titre": titre, "explication": explication, "cree_le": maintenant() }));
    let total = noeuds.len();
    ecrire_json(chemin, &json!({ "version": 1, "noeuds": noeuds }))
        .map_err(|e| Refus(format!("Le fichier des nœuds n'a pas pu être écrit ({}) : {e}", chemin.display())))?;
    Ok(format!("Nœud « {titre} » créé ({total} notions apprises)."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creer_puis_lister() {
        let dossier = tempfile::tempdir().unwrap();
        let chemin = dossier.path().join("sous").join("noeuds.json");
        assert!(lister_noeuds(&chemin, false).unwrap().contains("Aucun nœud"));
        creer_noeud(&chemin, "Addition", "Ajouter deux nombres : $2 + 3 = 5$.").unwrap();
        creer_noeud(&chemin, " Multiplication ", "Additionner plusieurs fois le même nombre.").unwrap();
        let titres: Vec<_> = lire(&chemin).unwrap().iter().map(|n| n["titre"].as_str().unwrap().to_string()).collect();
        assert_eq!(titres, ["Addition", "Multiplication"]);
        let liste = lister_noeuds(&chemin, false).unwrap();
        assert!(liste.contains("1. Addition") && liste.contains("2. Multiplication"));
        assert!(!liste.contains("Ajouter deux nombres"));
        assert!(lister_noeuds(&chemin, true).unwrap().contains("Ajouter deux nombres"));
    }

    #[test]
    fn refus() {
        let dossier = tempfile::tempdir().unwrap();
        let chemin = dossier.path().join("noeuds.json");
        creer_noeud(&chemin, "Dérivée", "…").unwrap();
        for (titre, explication) in [("  derivee ", "…"), ("", "…"), ("Vecteur", "  ")] {
            assert!(creer_noeud(&chemin, titre, explication).is_err(), "{titre:?}");
        }
        assert_eq!(lire(&chemin).unwrap().len(), 1);
    }
}
