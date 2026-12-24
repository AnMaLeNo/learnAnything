//! Les fichiers de la version d'avant, tels qu'elle les écrivait.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::Context;
use jiff::Timestamp;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub struct Old {
    pub people: People,
    pub expenses: Vec<Spent>,
    pub courses: Vec<Course>,
    pub dictations: Vec<Dictation>,
}

#[derive(Deserialize)]
pub struct People {
    pub limite: f64,
    pub limite_dictee: f64,
    pub personnes: BTreeMap<String, Person>,
}

#[derive(Deserialize)]
pub struct Person {
    pub email: String,
    pub arrivee_le: String,
    #[serde(default)]
    pub proprietaire: bool,
    pub limite: Option<f64>,
    pub limite_dictee: Option<f64>,
}

#[derive(Deserialize)]
pub struct Spent {
    pub le: String,
    pub mois: String,
    pub personne: String,
    pub quoi: String,
    #[serde(default)]
    pub dollars: f64,
    #[serde(default)]
    pub secondes: f64,
}

pub struct Course {
    pub id: String,
    pub meta: Meta,
    pub nodes: Vec<Node>,
    pub said: Vec<Said>,
}

#[derive(Deserialize)]
pub struct Meta {
    pub nom: String,
    pub objectif: String,
    #[serde(default)]
    pub depart: String,
    #[serde(default)]
    pub depuis_notions: bool,
    pub personne: Option<String>,
    pub cree_le: String,
    pub session: Option<String>,
    pub contexte: Option<u64>,
}

#[derive(Deserialize)]
struct Nodes {
    noeuds: Vec<Node>,
}

#[derive(Deserialize)]
pub struct Node {
    pub titre: String,
    pub explication: String,
    pub cree_le: String,
}

#[derive(Deserialize)]
#[serde(tag = "role")]
pub enum Said {
    #[serde(rename = "eleve")]
    Learner { texte: String, le: String },
    #[serde(rename = "tuteur")]
    Tutor { texte: String, le: String },
    #[serde(rename = "outil")]
    Tool { outil: String, entree: Entry, le: String },
    #[serde(rename = "erreur")]
    Failure {},
}

#[derive(Deserialize)]
pub struct Entry {
    pub titre: Option<String>,
}

#[derive(Deserialize)]
pub struct Dictation {
    pub le: String,
    pub parcours: String,
    pub audio: Option<String>,
    pub genre: String,
    pub octets: usize,
    pub duree_navigateur: Option<f64>,
    pub demande: Value,
    pub delai: f64,
    pub texte: Option<String>,
    pub secondes: Option<f64>,
    pub reponse: Option<Value>,
    #[serde(default)]
    pub invente: bool,
    pub erreur: Option<String>,
}

/// `2026-12-06T13:25:33+00:00`, en millisecondes depuis 1970.
pub fn instant(written: &str) -> anyhow::Result<i64> {
    let at: Timestamp = written.parse().with_context(|| format!("une date qui ne se lit pas : {written}"))?;
    Ok(at.as_millisecond())
}

fn json<T: DeserializeOwned>(path: &Path) -> anyhow::Result<T> {
    let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
    serde_json::from_str(&text).with_context(|| path.display().to_string())
}

/// Un fichier d'une ligne par élément ; absent, il n'y en a aucun.
fn lines<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Vec<T>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path).with_context(|| path.display().to_string())?;
    let read = |(n, line): (usize, &str)| {
        serde_json::from_str(line).with_context(|| format!("{}, ligne {}", path.display(), n + 1))
    };
    text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()).map(read).collect()
}

impl Old {
    pub fn read(data: &Path) -> anyhow::Result<Self> {
        let mut courses = Vec::new();
        for folder in fs::read_dir(data.join("parcours")).context("les anciens parcours")? {
            let folder = folder?;
            let path = folder.path();
            let nodes = path.join("noeuds.json");
            courses.push(Course {
                id: folder.file_name().to_string_lossy().into_owned(),
                meta: json(&path.join("parcours.json"))?,
                nodes: if nodes.exists() { json::<Nodes>(&nodes)?.noeuds } else { Vec::new() },
                said: lines(&path.join("messages.jsonl"))?,
            });
        }
        courses.sort_by(|a, b| a.meta.cree_le.cmp(&b.meta.cree_le));
        Ok(Self {
            people: json(&data.join("personnes.json"))?,
            expenses: lines(&data.join("consommation.jsonl"))?,
            courses,
            dictations: lines(&data.join("dictees/journal.jsonl"))?,
        })
    }
}
