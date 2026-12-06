//! Les parcours d'apprentissage sur le disque.
//!
//! Un parcours, c'est un objectif, un point de départ, les nœuds (les notions apprises) et une
//! conversation avec le tuteur. Il appartient à une personne (voir `personnes.rs`), et elle seule
//! le voit. Son tuteur, lui, lit aussi les nœuds des autres parcours de la même personne (voir
//! `mcp.rs`) : ce qu'elle a appris ailleurs n'est pas à réapprendre. Chacun a son dossier sous `<données>/parcours/<id>/` :
//!
//! ```text
//! parcours.json    son nom, son objectif, son point de départ (un texte, et `depuis_notions` quand
//!                  elle part des notions de ses autres parcours), la personne à qui il est,
//!                  la session du tuteur, la taille de cette session (en jetons) et
//!                  l'heure du dernier tour
//! noeuds.json      les nœuds (écrit par le serveur MCP du tuteur seulement)
//! messages.jsonl   la conversation telle qu'elle s'affiche, une ligne par élément
//! consignes.md, cout.json   écrits par `tuteur.rs` : le prompt du tuteur, et ce que sa session a déjà coûté
//! ```

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::outils::{ecrire_json, espaces_reduits, lire_json, maintenant, sans_accents};

/// Ce parcours n'existe pas, ou pas pour cette personne.
#[derive(Debug)]
pub struct Introuvable;

/// Tous les parcours d'un dossier de données.
pub struct Depot {
    racine: PathBuf,
    verrou: Mutex<()>,
}

/// Un identifiant vient de l'URL : des minuscules, des chiffres et des tirets, 64 caractères au plus.
fn identifiant_valide(identifiant: &str) -> bool {
    let autorise = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    (1..=64).contains(&identifiant.len())
        && identifiant.starts_with(autorise)
        && identifiant.chars().all(|c| autorise(c) || c == '-')
}

impl Depot {
    pub fn ouvrir(donnees: &Path) -> std::io::Result<Self> {
        let racine = donnees.join("parcours");
        fs::create_dir_all(&racine)?;
        Ok(Self { racine, verrou: Mutex::new(()) })
    }

    /// Le dépôt dont `dossier` est un parcours, et l'identifiant de ce parcours : c'est ainsi que le
    /// serveur MCP du tuteur, lancé sur un parcours, retrouve les autres.
    pub fn autour(dossier: &Path) -> Option<(Self, String)> {
        let identifiant = dossier.file_name()?.to_str()?.to_string();
        Some((Self { racine: dossier.parent()?.to_path_buf(), verrou: Mutex::new(()) }, identifiant))
    }

    /// Le dossier d'un parcours existant. Avec `personne`, le parcours doit être le sien : celui
    /// d'un autre est introuvable pour elle.
    pub fn dossier(&self, identifiant: &str, personne: Option<&str>) -> Result<PathBuf, Introuvable> {
        let meta = self.meta(identifiant)?;
        if personne.is_some_and(|p| meta["personne"].as_str() != Some(p)) {
            return Err(Introuvable);
        }
        Ok(self.racine.join(identifiant))
    }

    /// Le contenu de `parcours.json`.
    pub fn meta(&self, identifiant: &str) -> Result<Value, Introuvable> {
        if !identifiant_valide(identifiant) {
            return Err(Introuvable);
        }
        lire_json(&self.racine.join(identifiant).join("parcours.json")).filter(Value::is_object).ok_or(Introuvable)
    }

    /// Crée un parcours et rend son identifiant, tiré de son nom. Refuse, avec un message fait pour
    /// être montré, un nom, un objectif ou un point de départ vide.
    ///
    /// `depuis_notions` : la personne part de ce qu'elle a appris dans ses autres parcours, et n'a
    /// pas d'autre point de départ à donner.
    pub fn creer(&self, nom: &str, objectif: &str, depart: &str, depuis_notions: bool, personne: &str) -> Result<String, String> {
        let nom: String = espaces_reduits(nom).chars().take(80).collect();
        let (objectif, depart) = (objectif.trim(), if depuis_notions { "" } else { depart.trim() });
        if nom.is_empty() {
            return Err("Le nom du parcours est vide.".into());
        }
        if objectif.is_empty() {
            return Err("L'objectif est vide.".into());
        }
        if depuis_notions && self.lister(Some(personne)).iter().all(|p| p["noeuds"] == json!(0)) {
            return Err("Tu n'as encore appris aucune notion dans un autre parcours : donne un point de départ.".into());
        }
        if depart.is_empty() && !depuis_notions {
            return Err("Le point de départ est vide.".into());
        }
        let mut base = String::new();
        for c in sans_accents(&nom).to_lowercase().chars() {
            if c.is_ascii_lowercase() || c.is_ascii_digit() {
                base.push(c);
            } else if !base.ends_with('-') {
                base.push('-');
            }
        }
        let base: String = base.trim_matches('-').chars().take(40).collect();
        let base = match base.trim_matches('-') {
            "" => "parcours",
            base => base,
        };
        let _garde = self.verrou.lock().unwrap();
        let mut identifiant = base.to_string();
        let mut n = 1;
        while self.racine.join(&identifiant).exists() {
            n += 1;
            identifiant = format!("{base}-{n}");
        }
        let meta = json!({
            "nom": nom, "objectif": objectif, "depart": depart, "depuis_notions": depuis_notions, "personne": personne,
            "cree_le": maintenant(), "session": null
        });
        ecrire_json(&self.racine.join(&identifiant).join("parcours.json"), &meta)
            .map_err(|e| format!("Le parcours n'a pas pu être enregistré : {e}"))?;
        Ok(identifiant)
    }

    fn identifiants(&self) -> Vec<String> {
        let Ok(entrees) = fs::read_dir(&self.racine) else { return Vec::new() };
        entrees.flatten().filter_map(|e| e.file_name().into_string().ok()).collect()
    }

    /// Les parcours d'une personne, du plus ancien au plus récent ; sans `personne`, tous.
    pub fn lister(&self, personne: Option<&str>) -> Vec<Value> {
        let mut parcours: Vec<Value> = self
            .identifiants()
            .iter()
            .filter(|i| self.dossier(i, personne).is_ok())
            .filter_map(|i| self.resume(i).ok())
            .collect();
        parcours.sort_by_key(|p| (p["cree_le"].as_str().unwrap_or("").to_string(), p["id"].as_str().unwrap_or("").to_string()));
        parcours
    }

    /// Pour chaque parcours, la personne à qui il est (`None` : il date d'avant les comptes).
    pub fn proprietaires(&self) -> Vec<(String, Option<String>)> {
        self.identifiants()
            .into_iter()
            .filter_map(|i| self.meta(&i).ok().map(|m| (i, m["personne"].as_str().map(str::to_string))))
            .collect()
    }

    /// Ce que le front montre d'un parcours dans la liste.
    pub fn resume(&self, identifiant: &str) -> Result<Value, Introuvable> {
        let meta = self.meta(identifiant)?;
        Ok(json!({
            "id": identifiant,
            "nom": meta["nom"].as_str().unwrap_or(identifiant),
            "objectif": meta["objectif"].as_str().unwrap_or(""),
            "depart": meta["depart"].as_str().unwrap_or(""),
            "depuis_notions": meta["depuis_notions"] == json!(true),
            "cree_le": meta["cree_le"].as_str().unwrap_or(""),
            "noeuds": self.noeuds(identifiant).len(),
        }))
    }

    /// Note dans `parcours.json` ce que le back suit : session, contexte, dernier_tour, personne.
    pub fn noter(&self, identifiant: &str, champs: Value) {
        let _garde = self.verrou.lock().unwrap();
        let Ok(Value::Object(mut meta)) = self.meta(identifiant) else { return };
        if let Value::Object(champs) = champs {
            meta.extend(champs);
        }
        if let Err(e) = ecrire_json(&self.racine.join(identifiant).join("parcours.json"), &Value::Object(meta)) {
            eprintln!("parcours {identifiant} : impossible d'écrire parcours.json : {e}");
        }
    }

    pub fn noeuds(&self, identifiant: &str) -> Vec<Value> {
        crate::noeuds::lire(&self.racine.join(identifiant).join("noeuds.json")).unwrap_or_default()
    }

    /// La conversation affichée, dans l'ordre.
    pub fn messages(&self, identifiant: &str) -> Vec<Value> {
        let Ok(texte) = fs::read_to_string(self.racine.join(identifiant).join("messages.jsonl")) else { return Vec::new() };
        texte.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    /// Ajoute un élément à la conversation affichée : `{"role": "eleve" | "tuteur" | "outil" | "erreur", …}`.
    pub fn ajouter_message(&self, identifiant: &str, message: Value) {
        let Value::Object(mut message) = message else { return };
        message.insert("le".into(), json!(maintenant()));
        let _garde = self.verrou.lock().unwrap();
        let ecrit = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.racine.join(identifiant).join("messages.jsonl"))
            .and_then(|mut f| writeln!(f, "{}", Value::Object(message)));
        if let Err(e) = ecrit {
            eprintln!("parcours {identifiant} : impossible d'écrire messages.jsonl : {e}");
        }
    }

    pub fn racine(&self) -> &Path {
        &self.racine
    }
}
