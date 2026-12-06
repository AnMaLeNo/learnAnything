//! Les nœuds d'un parcours : les notions que la personne a apprises.
//!
//! Un nœud est une notion apprise : un titre, et l'explication que le tuteur en a donnée, pour
//! qu'elle puisse la relire plus tard. Les nœuds d'un parcours tiennent dans un fichier JSON, que
//! seul le serveur MCP de son tuteur écrit (voir `mcp.rs`). Les tuteurs des autres parcours de la
//! même personne le lisent.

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

/// Une liste de nœuds, chacun sous son numéro : ceux que `garde` retient, avec leur explication si `explique`.
fn liste(entete: String, noeuds: &[Value], garde: impl Fn(usize) -> bool, explique: bool) -> String {
    let mut lignes = vec![entete];
    for (rang, n) in noeuds.iter().enumerate().filter(|(rang, _)| garde(rang + 1)) {
        lignes.push(format!("{}. {}", rang + 1, n["titre"].as_str().unwrap_or("")));
        if explique {
            lignes.extend([String::new(), n["explication"].as_str().unwrap_or("").to_string(), String::new()]);
        }
    }
    lignes.join("\n")
}

pub fn lister_noeuds(chemin: &Path, avec_explications: bool) -> Result<String, Refus> {
    let noeuds = lire(chemin)?;
    if noeuds.is_empty() {
        return Ok("Aucun nœud pour l'instant : la personne n'a encore appris aucune notion ici.".into());
    }
    Ok(liste(format!("Notions apprises ({}), dans l'ordre :", noeuds.len()), &noeuds, |_| true, avec_explications))
}

/// Les notions apprises dans un autre parcours de la personne, nommé `nom` : leurs titres, ou, avec
/// `numeros`, l'explication de celles-là seulement.
pub fn lister_ailleurs(chemin: &Path, nom: &str, numeros: &[u64]) -> Result<String, Refus> {
    let noeuds = lire(chemin)?;
    if noeuds.is_empty() {
        return Ok(format!("La personne n'a encore appris aucune notion dans « {nom} »."));
    }
    if numeros.is_empty() {
        return Ok(liste(format!("Notions apprises dans « {nom} » ({}), dans l'ordre :", noeuds.len()), &noeuds, |_| true, false));
    }
    if let Some(hors) = numeros.iter().find(|n| **n == 0 || **n > noeuds.len() as u64) {
        return Err(Refus(format!("Pas de notion numéro {hors} dans « {nom} » : elles vont de 1 à {}.", noeuds.len())));
    }
    Ok(liste(format!("Notions apprises dans « {nom} », avec leur explication :"), &noeuds, |rang| numeros.contains(&(rang as u64)), true))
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

        // Lues depuis un autre parcours : les titres, ou l'explication des notions demandées seulement.
        let ailleurs = lister_ailleurs(&chemin, "Maths", &[]).unwrap();
        assert!(ailleurs.starts_with("Notions apprises dans « Maths » (2)") && ailleurs.contains("2. Multiplication"));
        assert!(!ailleurs.contains("Ajouter deux nombres"));
        let une = lister_ailleurs(&chemin, "Maths", &[2]).unwrap();
        assert!(une.contains("2. Multiplication\n\nAdditionner plusieurs fois") && !une.contains("Addition\n"));
        assert!(lister_ailleurs(&chemin, "Maths", &[3]).unwrap_err().0.contains("de 1 à 2"));
        assert!(lister_ailleurs(&dossier.path().join("rien.json"), "Vide", &[1]).unwrap().contains("aucune notion dans « Vide »"));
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
