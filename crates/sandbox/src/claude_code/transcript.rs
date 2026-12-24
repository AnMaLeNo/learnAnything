//! Ses sessions sur le disque, rangées et relues comme le vrai : un fichier par conversation, une ligne par fait.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

pub struct Transcript {
    pub path: PathBuf,
    id: String,
    lines: Vec<Value>,
}

/// Le dossier des sessions ouvertes depuis `folder`. Le vrai change en tiret tout ce qui n'est ni lettre ni chiffre.
pub fn project(home: &Path, folder: &Path) -> PathBuf {
    let name = folder.to_string_lossy().replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    home.join("projects").join(name)
}

/// Tout ce que les sessions ont laissé, d'où qu'elles aient été ouvertes : leur conversation, et parfois un dossier du même nom.
pub fn all(home: &Path) -> Vec<PathBuf> {
    let list = |folder: &Path| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    list(&home.join("projects")).flat_map(|project| list(&project)).collect()
}

impl Transcript {
    pub fn create(home: &Path, folder: &Path, id: &str) -> std::io::Result<Self> {
        let project = project(home, folder);
        std::fs::create_dir_all(&project)?;
        Ok(Self { path: project.join(format!("{id}.jsonl")), id: id.into(), lines: Vec::new() })
    }

    /// La session de cet identifiant. Comme le vrai, il la reprend même depuis un autre dossier.
    pub fn find(home: &Path, id: &str) -> Option<Self> {
        let name = format!("{id}.jsonl");
        let path = all(home).into_iter().find(|file| file.file_name().is_some_and(|known| known == name.as_str()))?;
        let written = std::fs::read_to_string(&path).ok()?;
        let lines = written.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
        Some(Self { path, id: id.into(), lines })
    }

    /// Met de côté ce qu'un résumé remplace, dans un dossier à elle.
    pub fn set_aside(&self) -> std::io::Result<()> {
        let folder = self.path.with_extension("");
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("precompact.json"), "[]")
    }

    pub fn add(&mut self, mut line: Value) -> std::io::Result<()> {
        line["sessionId"] = json!(self.id);
        line["timestamp"] = json!(jiff::Timestamp::now().to_string());
        let mut file = std::fs::File::options().create(true).append(true).open(&self.path)?;
        file.write_all(format!("{line}\n").as_bytes())?;
        self.lines.push(line);
        Ok(())
    }

    /// Tout ce que le tuteur y a écrit.
    pub fn written(&self) -> String {
        let messages = self.lines.iter().filter(|line| line["type"] == "assistant");
        let texts: Vec<&str> = messages.filter_map(|line| line["message"]["content"][0]["text"].as_str()).collect();
        texts.join("\n\n")
    }

    /// Le dernier message reçu.
    pub fn heard(&self) -> Option<&str> {
        let messages = self.lines.iter().rev().filter(|line| line["type"] == "user");
        messages.filter_map(|line| line["message"]["content"].as_str()).next()
    }

    /// Ce qu'elle a coûté depuis son premier message, en dollars.
    pub fn spent(&self) -> f64 {
        self.lines.iter().rev().find_map(|line| line["totalCostUSD"].as_f64()).unwrap_or(0.0)
    }

    /// Sa taille, en jetons : ce que Claude a lu à sa dernière réponse, ou ce qu'un résumé en a laissé.
    pub fn context(&self) -> u64 {
        let size = |line: &Value| {
            let usage = &line["message"]["usage"];
            let read = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"];
            let read: u64 = read.iter().filter_map(|part| usage[part].as_u64()).sum();
            line["compactMetadata"]["postTokens"].as_u64().or((read > 0).then_some(read))
        };
        self.lines.iter().rev().find_map(size).unwrap_or(0)
    }
}
