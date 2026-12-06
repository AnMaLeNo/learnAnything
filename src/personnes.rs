//! Les personnes qui se servent de l'appli, ce qu'elles consomment, et leurs limites.
//!
//! Ce n'est pas une authentification : qui a le droit d'entrer, c'est portier qui le sait (voir
//! `identite.rs`). Ici, on donne à chaque adresse un identifiant à nous, à sa première visite, pour
//! ranger ses parcours et compter ce qu'elle consomme.
//!
//! Deux choses se comptent, chacune avec sa limite par mois, remise à zéro le 1er :
//!
//! - le tuteur, en dollars : le prix que ses réponses et les résumés de sa session coûteraient par
//!   l'API (Claude Code le donne à la fin de chaque tour). Avec un abonnement Claude, ce n'est pas
//!   une facture : c'est la mesure de ce que chacun prend sur le compte commun ;
//! - la dictée, en minutes de voix transcrites par Gemini, qui, elle, se paie.
//!
//! Le propriétaire n'a aucune limite.
//!
//! ```text
//! personnes.json       les deux limites par défaut, et pour chaque identifiant : l'adresse,
//!                      la date d'arrivée, des limites à elle s'il y en a
//! consommation.jsonl   une ligne par dépense : quand, qui, quel parcours, quoi, et
//!                      combien (`dollars` pour le tuteur, `secondes` pour la dictée)
//! ```

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::outils::{ecrire_json, lire_json, maintenant};

/// Une des deux limites d'une personne.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Limite {
    /// Les dollars de tuteur par mois.
    Tuteur,
    /// Les minutes de dictée par mois.
    Dictee,
}

impl Limite {
    /// Le nom du champ dans `personnes.json`.
    fn champ(self) -> &'static str {
        match self {
            Limite::Tuteur => "limite",
            Limite::Dictee => "limite_dictee",
        }
    }

    /// La limite tant que le propriétaire n'a rien réglé.
    fn par_defaut(self) -> f64 {
        match self {
            Limite::Tuteur => 5.0,
            Limite::Dictee => 60.0,
        }
    }

    /// Le plus que le propriétaire peut régler.
    fn maximum(self) -> f64 {
        match self {
            Limite::Tuteur => 10_000.0,
            Limite::Dictee => 100_000.0,
        }
    }

    /// Une limite acceptable, arrondie au centième, ou un refus fait pour être montré.
    pub fn valider(self, valeur: &Value) -> Result<f64, String> {
        match valeur.as_f64().filter(|v| valeur.is_number() && (0.0..=self.maximum()).contains(v)) {
            Some(v) => Ok((v * 100.0).round() / 100.0),
            None => Err(format!("Une limite est un nombre entre 0 et {}.", self.maximum())),
        }
    }
}

/// Une personne connue de l'appli.
#[derive(Clone, Debug)]
pub struct Personne {
    pub id: String,
    pub email: String,
    pub proprietaire: bool,
    pub arrivee_le: String,
    /// Ses limites à elle, quand le propriétaire lui en a donné.
    pub limite: Option<f64>,
    pub limite_dictee: Option<f64>,
}

impl Personne {
    fn lire(id: &str, v: &Value) -> Self {
        Self {
            id: id.to_string(),
            email: v["email"].as_str().unwrap_or("").to_string(),
            proprietaire: v["proprietaire"] == json!(true),
            arrivee_le: v["arrivee_le"].as_str().unwrap_or("").to_string(),
            limite: v["limite"].as_f64(),
            limite_dictee: v["limite_dictee"].as_f64(),
        }
    }

    fn propre(&self, limite: Limite) -> Option<f64> {
        match limite {
            Limite::Tuteur => self.limite,
            Limite::Dictee => self.limite_dictee,
        }
    }
}

struct Etat {
    /// Le contenu de `personnes.json`.
    fichier: Value,
    /// (identifiant, mois, « dollars » ou « secondes ») → combien.
    totaux: HashMap<(String, String, &'static str), f64>,
}

pub struct Personnes {
    chemin: PathBuf,
    journal: PathBuf,
    etat: Mutex<Etat>,
}

/// Le mois en cours, à l'heure de la machine : « 2026-12 ».
pub fn mois_courant() -> String {
    chrono::Local::now().format("%Y-%m").to_string()
}

/// Le jour où les limites repartent de zéro, en toutes lettres : « 1er janvier ».
pub fn reprise() -> String {
    const MOIS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    let numero: usize = mois_courant()[5..].parse().unwrap_or(1);
    format!("1er {}", MOIS[numero % 12])
}

fn unite(nom: &str) -> Option<&'static str> {
    ["dollars", "secondes"].into_iter().find(|u| *u == nom)
}

impl Personnes {
    pub fn ouvrir(donnees: &Path) -> Self {
        let chemin = donnees.join("personnes.json");
        let mut fichier = lire_json(&chemin).filter(Value::is_object).unwrap_or_else(|| json!({}));
        for limite in [Limite::Tuteur, Limite::Dictee] {
            if !fichier[limite.champ()].is_number() {
                fichier[limite.champ()] = json!(limite.par_defaut());
            }
        }
        if !fichier["personnes"].is_object() {
            fichier["personnes"] = json!({});
        }
        let journal = donnees.join("consommation.jsonl");
        let mut totaux = HashMap::new();
        // Une ligne abîmée ne doit pas empêcher le serveur de démarrer : elle est sautée.
        for ligne in fs::read_to_string(&journal).unwrap_or_default().lines() {
            let Ok(d) = serde_json::from_str::<Value>(ligne) else { continue };
            let (Some(personne), Some(mois)) = (d["personne"].as_str(), d["mois"].as_str()) else { continue };
            for u in ["dollars", "secondes"] {
                if let Some(combien) = d[u].as_f64() {
                    *totaux.entry((personne.to_string(), mois.to_string(), u)).or_insert(0.0) += combien;
                }
            }
        }
        Self { chemin, journal, etat: Mutex::new(Etat { fichier, totaux }) }
    }

    fn enregistrer(&self, etat: &Etat) {
        if let Err(e) = ecrire_json(&self.chemin, &etat.fichier) {
            eprintln!("impossible d'écrire personnes.json : {e}");
        }
    }

    /// La personne de cette adresse, créée à sa première visite.
    pub fn venir(&self, email: &str, proprietaire: bool) -> Personne {
        let mut etat = self.etat.lock().unwrap();
        let connue = etat.fichier["personnes"]
            .as_object()
            .and_then(|p| p.iter().find(|(_, v)| v["email"] == json!(email)).map(|(i, _)| i.clone()));
        let identifiant = match connue {
            Some(identifiant) => {
                if etat.fichier["personnes"][&identifiant]["proprietaire"] != json!(proprietaire) {
                    etat.fichier["personnes"][&identifiant]["proprietaire"] = json!(proprietaire);
                    self.enregistrer(&etat);
                }
                identifiant
            }
            None => {
                let mut identifiant = format!("{:08x}", rand::random::<u32>());
                while !etat.fichier["personnes"][&identifiant].is_null() {
                    identifiant = format!("{:08x}", rand::random::<u32>());
                }
                etat.fichier["personnes"][&identifiant] = json!({ "email": email, "arrivee_le": maintenant(), "proprietaire": proprietaire });
                self.enregistrer(&etat);
                identifiant
            }
        };
        Personne::lire(&identifiant, &etat.fichier["personnes"][&identifiant])
    }

    pub fn toutes(&self) -> Vec<Personne> {
        let etat = self.etat.lock().unwrap();
        etat.fichier["personnes"].as_object().map(|p| p.iter().map(|(i, v)| Personne::lire(i, v)).collect()).unwrap_or_default()
    }

    // Ce qui est consommé.

    /// Note une dépense : `quoi` vaut « tuteur » ou « compactage » (en dollars), ou « dictee » (en secondes).
    pub fn compter(&self, personne: Option<&str>, quoi: &str, parcours: &str, dollars: f64, secondes: f64) {
        let Some(personne) = personne else { return };
        let combien: Vec<(&'static str, f64)> = [("dollars", dollars), ("secondes", secondes)]
            .into_iter()
            .filter(|(_, v)| *v > 0.0)
            .map(|(u, v)| (u, (v * 1e6).round() / 1e6))
            .collect();
        if combien.is_empty() {
            return;
        }
        let mois = mois_courant();
        let mut ligne = json!({ "le": maintenant(), "mois": mois, "personne": personne, "parcours": parcours, "quoi": quoi });
        for (u, v) in &combien {
            ligne[*u] = json!(v);
        }
        let mut etat = self.etat.lock().unwrap();
        let ecrit = fs::OpenOptions::new().create(true).append(true).open(&self.journal).and_then(|mut f| writeln!(f, "{ligne}"));
        if let Err(e) = ecrit {
            eprintln!("impossible d'écrire consommation.jsonl : {e}");
        }
        for (u, v) in combien {
            *etat.totaux.entry((personne.to_string(), mois.clone(), u)).or_insert(0.0) += v;
        }
    }

    fn total(&self, personne: &str, quoi: &str) -> f64 {
        let Some(u) = unite(quoi) else { return 0.0 };
        self.etat.lock().unwrap().totaux.get(&(personne.to_string(), mois_courant(), u)).copied().unwrap_or(0.0)
    }

    /// Ce que le tuteur de cette personne a coûté ce mois-ci.
    pub fn dollars(&self, personne: &str) -> f64 {
        self.total(personne, "dollars")
    }

    /// Ce que cette personne a dicté ce mois-ci.
    pub fn minutes(&self, personne: &str) -> f64 {
        self.total(personne, "secondes") / 60.0
    }

    // Les limites.

    /// La limite de tout le monde, tant qu'une personne n'en a pas une à elle.
    pub fn par_defaut(&self, limite: Limite) -> f64 {
        self.etat.lock().unwrap().fichier[limite.champ()].as_f64().unwrap_or(limite.par_defaut())
    }

    /// La limite du mois pour cette personne ; `None` pour le propriétaire, qui n'en a pas.
    pub fn limite(&self, personne: &Personne, limite: Limite) -> Option<f64> {
        if personne.proprietaire {
            return None;
        }
        Some(personne.propre(limite).unwrap_or_else(|| self.par_defaut(limite)))
    }

    /// Vrai quand la personne a atteint sa limite de tuteur : elle relit tout, mais n'envoie plus rien.
    pub fn bloquee(&self, personne: &Personne) -> bool {
        self.limite(personne, Limite::Tuteur).is_some_and(|l| self.dollars(&personne.id) >= l)
    }

    /// Vrai quand la personne a dicté toutes ses minutes du mois.
    pub fn sans_dictee(&self, personne: &Personne) -> bool {
        self.limite(personne, Limite::Dictee).is_some_and(|l| self.minutes(&personne.id) >= l)
    }

    // Ce que règle le propriétaire.

    pub fn regler_par_defaut(&self, limite: Limite, valeur: f64) {
        let mut etat = self.etat.lock().unwrap();
        etat.fichier[limite.champ()] = json!(valeur);
        self.enregistrer(&etat);
    }

    /// Donne à une personne une limite à elle ; `None` la remet à la limite de tout le monde.
    /// Rend faux si cette personne n'existe pas.
    pub fn regler(&self, personne: &str, limite: Limite, valeur: Option<f64>) -> bool {
        let mut etat = self.etat.lock().unwrap();
        let Some(fiche) = etat.fichier["personnes"].get_mut(personne).and_then(Value::as_object_mut) else { return false };
        match valeur {
            Some(v) => fiche.insert(limite.champ().into(), json!(v)),
            None => fiche.remove(limite.champ()),
        };
        self.enregistrer(&etat);
        true
    }

    pub fn existe(&self, personne: &str) -> bool {
        self.etat.lock().unwrap().fichier["personnes"].get(personne).is_some()
    }
}
