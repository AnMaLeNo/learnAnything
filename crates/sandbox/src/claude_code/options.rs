//! La ligne de commande par laquelle le programme lance Claude Code.
//!
//! Tout ce qui s'en écarte est refusé : une option inconnue, comme le vrai, mais aussi une option d'isolement qui manque.
//! Le vrai s'en passerait sans rien dire, et le tuteur hériterait de la machine où il tourne.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Options {
    pub system_prompt_file: PathBuf,
    /// Les réglages : le crochet qui donne la consigne d'un résumé.
    pub settings: Value,
    /// La fenêtre, en jetons : la session se résume d'elle-même un peu avant de l'atteindre.
    pub autocompact: u64,
    /// Le fichier qui dit où sont ses outils, avec le jeton du tour.
    pub mcp_config: PathBuf,
    /// Ce qu'un tour peut coûter, en dollars : au-delà, il s'arrête.
    pub budget: f64,
    pub allowed_tools: Vec<String>,
    /// Faux avec `--disable-slash-commands` : `/compact` est alors refusé.
    pub slash_commands: bool,
    pub model: String,
    pub effort: Option<String>,
    pub session: String,
    /// La session existe déjà : `--resume` au lieu de `--session-id`.
    pub resume: bool,
}

const FLAGS: [&str; 6] = [
    "--print",
    "--verbose",
    "--include-partial-messages",
    "--no-chrome",
    "--strict-mcp-config",
    "--disable-slash-commands",
];
const VALUES: [&str; 11] = [
    "--output-format",
    "--system-prompt-file",
    "--system-prompt-snapshot",
    "--setting-sources",
    "--settings",
    "--autocompact",
    "--max-budget-usd",
    "--model",
    "--effort",
    "--session-id",
    "--resume",
];
/// Elles prennent tout ce qui les suit, jusqu'à l'option d'après.
const LISTS: [&str; 3] = ["--tools", "--mcp-config", "--allowedTools"];

/// Ce sans quoi le tuteur ne serait pas le nôtre, ou pas isolé.
const EXPECTED: [(&str, &str); 9] = [
    ("--print", ""),
    ("--verbose", ""),
    ("--include-partial-messages", ""),
    ("--no-chrome", ""),
    ("--strict-mcp-config", ""),
    ("--output-format", "stream-json"),
    ("--system-prompt-snapshot", "off"),
    ("--setting-sources", ""),
    ("--tools", ""),
];
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

impl Options {
    pub fn read(args: &[String]) -> Result<Self, String> {
        let given = split(args)?;
        for (name, expected) in EXPECTED {
            match given.get(name) {
                None => return Err(format!("il manque {name} : le tuteur ne serait plus isolé, ou plus lisible")),
                Some(value) if value != expected => {
                    return Err(format!("{name} vaut « {value} », et devait valoir « {expected} »"));
                }
                Some(_) => {}
            }
        }
        let value = |name: &str| given.get(name).cloned().ok_or_else(|| format!("il manque {name}"));
        let effort = given.get("--effort").cloned();
        if let Some(unknown) = effort.as_ref().filter(|effort| !EFFORTS.contains(&effort.as_str())) {
            return Err(format!("option '--effort <level>' argument '{unknown}' is invalid"));
        }
        let (session, resume) = match (given.get("--session-id"), given.get("--resume")) {
            (Some(id), None) => (id.clone(), false),
            (None, Some(id)) => (id.clone(), true),
            _ => return Err("il faut --session-id ou --resume, et un seul des deux".into()),
        };
        if !is_uuid(&session) {
            return Err("Invalid session ID. Must be a valid UUID.".into());
        }
        Ok(Self {
            system_prompt_file: value("--system-prompt-file")?.into(),
            settings: json_or_file(&value("--settings")?)?,
            autocompact: value("--autocompact")?.parse().map_err(|_| "--autocompact attend un nombre de jetons")?,
            mcp_config: only_a_file(&value("--mcp-config")?)?,
            budget: value("--max-budget-usd")?.parse().map_err(|_| "--max-budget-usd attend des dollars")?,
            allowed_tools: value("--allowedTools")?.split([',', ' ']).map(String::from).collect(),
            slash_commands: !given.contains_key("--disable-slash-commands"),
            model: value("--model")?,
            effort,
            session,
            resume,
        })
    }

    /// L'identifiant complet du modèle : `opus` est un raccourci.
    pub fn model_id(&self) -> &str {
        match self.model.as_str() {
            "opus" => "claude-opus-5-6",
            "sonnet" => "claude-sonnet-5-6",
            "haiku" => "claude-haiku-5-5",
            full => full,
        }
    }

    /// Vrai si cet outil peut servir sans qu'une personne l'accorde. Le nom d'un serveur vaut pour tous ses outils.
    pub fn allows(&self, tool: &str) -> bool {
        self.allowed_tools.iter().any(|allowed| {
            tool == allowed || tool.strip_prefix(allowed.as_str()).is_some_and(|rest| rest.starts_with("__"))
        })
    }
}

/// Chaque option et sa valeur, vide pour une option qui n'en a pas.
fn split(args: &[String]) -> Result<BTreeMap<String, String>, String> {
    let mut given = BTreeMap::new();
    let mut args = args.iter().map(String::as_str).peekable();
    while let Some(arg) = args.next() {
        let value = if FLAGS.contains(&arg) {
            String::new()
        } else if VALUES.contains(&arg) {
            args.next().ok_or_else(|| format!("option '{arg}' argument missing"))?.into()
        } else if LISTS.contains(&arg) {
            let mut values = vec![args.next().ok_or_else(|| format!("option '{arg}' argument missing"))?];
            while let Some(value) = args.next_if(|next| !next.starts_with("--")) {
                values.push(value);
            }
            values.join(" ")
        } else {
            return Err(format!("unknown option '{arg}'"));
        };
        if given.insert(arg.to_owned(), value).is_some() {
            return Err(format!("{arg} est donné deux fois"));
        }
    }
    Ok(given)
}

/// Une configuration se donne telle quelle, ou par le chemin d'un fichier.
fn json_or_file(given: &str) -> Result<Value, String> {
    let written = if given.trim_start().starts_with('{') {
        given.to_owned()
    } else {
        std::fs::read_to_string(Path::new(given)).map_err(|why| format!("{given} : {why}"))?
    };
    serde_json::from_str(&written).map_err(|why| format!("configuration illisible : {why}"))
}

/// Le vrai prendrait aussi la configuration elle-même. Mais elle porte un jeton, et toute la machine lit la liste des processus.
fn only_a_file(given: &str) -> Result<PathBuf, String> {
    if given.trim_start().starts_with('{') {
        return Err("--mcp-config attend un fichier : sur la ligne de commande, le jeton du tour se lirait".into());
    }
    Ok(given.into())
}

fn is_uuid(id: &str) -> bool {
    let lengths: Vec<usize> = id.split('-').map(str::len).collect();
    lengths == [8, 4, 4, 4, 12] && id.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub const SESSION: &str = "cf3ca57f-6484-4795-b4ed-950174550c76";

    /// L'appel tel que `docs/architecture.md` le veut.
    pub fn a_call(session: [&str; 2]) -> Vec<String> {
        let args = [
            "--print",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--system-prompt-file",
            "/tmp/regles.md",
            "--system-prompt-snapshot",
            "off",
            "--setting-sources",
            "",
            "--settings",
            r#"{"hooks":{}}"#,
            "--autocompact",
            "183000",
            "--max-budget-usd",
            "3",
            "--no-chrome",
            "--tools",
            "",
            "--strict-mcp-config",
            "--mcp-config",
            "/tmp/outils.json",
            "--allowedTools",
            "mcp__cours",
            "--disable-slash-commands",
            "--model",
            "opus",
        ];
        args.iter().chain(&session).map(ToString::to_string).collect()
    }

    fn without(name: &str) -> Vec<String> {
        a_call(["--session-id", SESSION]).into_iter().filter(|arg| arg != name).collect()
    }

    #[test]
    fn l_appel_attendu_se_lit() {
        let options = Options::read(&a_call(["--resume", SESSION])).unwrap();
        assert_eq!((options.model_id(), options.resume, options.slash_commands), ("claude-opus-5-6", true, false));
        assert_eq!((options.autocompact, options.budget), (183_000, 3.0));
        assert!(options.allows("mcp__cours__creer_notion"));
        assert!(!options.allows("mcp__cours_bis__creer_notion") && !options.allows("Bash"));
    }

    #[test]
    fn une_option_inconnue_est_refusee() {
        let mut args = a_call(["--session-id", SESSION]);
        args.push("--dangerously-skip-permissions".into());
        assert_eq!(Options::read(&args), Err("unknown option '--dangerously-skip-permissions'".into()));
    }

    #[test]
    fn une_option_qui_isole_le_tuteur_ne_peut_pas_manquer() {
        for name in ["--strict-mcp-config", "--no-chrome", "--verbose"] {
            assert!(Options::read(&without(name)).unwrap_err().contains(name), "{name}");
        }
        let mut open = a_call(["--session-id", SESSION]);
        let tools = open.iter().position(|arg| arg == "--tools").unwrap();
        open[tools + 1] = "Bash".into();
        assert!(Options::read(&open).unwrap_err().contains("--tools vaut « Bash »"));
    }

    #[test]
    fn le_jeton_du_tour_ne_passe_pas_par_la_ligne_de_commande() {
        let mut open = a_call(["--session-id", SESSION]);
        let configuration = open.iter().position(|arg| arg == "--mcp-config").unwrap();
        open[configuration + 1] = r#"{"mcpServers":{}}"#.into();
        assert!(Options::read(&open).unwrap_err().contains("--mcp-config attend un fichier"));
    }

    #[test]
    fn une_session_a_un_vrai_identifiant() {
        assert!(Options::read(&a_call(["--session-id", "session-1"])).unwrap_err().contains("valid UUID"));
        assert!(Options::read(&without("--session-id")).is_err());
    }
}
