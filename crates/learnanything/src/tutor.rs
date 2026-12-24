//! Le tuteur : un Claude Code sans écran, lancé pour un tour et isolé de tout.
//!
//! On ne lui donne que ses règles et nos outils. Ce qu'on sait de lui se rejoue contre le vrai à chaque changement de
//! version : `cargo test -p sandbox --test vrai_claude -- --ignored`.

pub mod prompts;
mod stream;
pub mod tools;

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::Context;
use serde_json::json;
use tempfile::NamedTempFile;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::timeout;

use crate::api::{AccountUsage, Instant, UsageWindow};
use crate::{clock, config, id};
use stream::{Block, Finish, Line, Quota, RateLimit, System};

/// La taille de session, en jetons, à laquelle Claude Code la résume de lui-même.
const SUMMARIZE_AT: u64 = 150_000;
/// Il se règle par une « fenêtre », et résume 33 000 jetons avant qu'elle soit pleine (mesuré).
const WINDOW: u64 = SUMMARIZE_AT + 33_000;

/// Sans une ligne de lui pendant ce temps, il ne répondra plus.
const SILENCE: Duration = Duration::from_secs(180);
/// Un résumé n'écrit rien avant d'avoir fini.
const SUMMARY_SILENCE: Duration = Duration::from_secs(600);
/// Ce qu'on lui laisse pour s'éteindre une fois le tour fini : il écrit sa session.
const GOODBYE: Duration = Duration::from_secs(15);
/// Et pour refermer sa sortie d'erreur, qu'un processus à lui pourrait garder ouverte.
const LAST_ERRORS: Duration = Duration::from_secs(2);

/// Ce qu'un tour peut coûter au plus, en dollars : au-delà, il s'est emballé. Un tour coûte quelques centimes, et le premier après
/// une pause bien plus, parce que Claude n'a plus la session en cache : 34 centimes pour 42 000 jetons (mesuré), un peu plus d'un
/// dollar à 150 000. Claude Code ne compte que le tour en cours, même quand la session se reprend (mesuré aussi).
const COSTLIEST: &str = "3";

/// Ce qu'il reçoit de l'environnement du programme : de quoi tourner.
const INHERITED: [&str; 5] = ["HOME", "PATH", "LANG", "USER", "LOGNAME"];
/// Ce que Claude Code glisserait de lui-même dans la conversation, ou ferait dans notre dos.
const SWITCHED_OFF: [&str; 7] = [
    // Sans ces deux-là, `@/un/fichier` dans le message d'une personne lui donnerait le contenu de ce fichier : la base, les
    // discussions des autres, le jeton du compte (constaté le 24 décembre 2026).
    "CLAUDE_CODE_DISABLE_ATTACHMENTS",
    "CLAUDE_CODE_DISABLE_FILE_MENTIONS",
    "CLAUDE_CODE_DISABLE_CURRENT_DATE",
    "CLAUDE_CODE_DISABLE_ENVIRONMENT_INFO",
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS",
    "DISABLE_AUTOUPDATER",
];

pub struct Tutor {
    claude: config::Claude,
    /// Son dossier de travail, toujours le même : Claude Code range les sessions d'après lui.
    desk: PathBuf,
    /// Le port de ses outils.
    port: u16,
}

/// La session d'un tour : à ouvrir sous ce nom, ou à reprendre.
#[derive(Debug, Clone, Copy)]
pub enum Session<'a> {
    New(&'a str),
    Resume(&'a str),
}

pub struct Launch<'a> {
    pub system: &'a str,
    pub session: Session<'a>,
    /// Le jeton de ses outils, pour ce tour.
    pub pass: &'a str,
}

/// Ce qui se passe pendant un tour.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Il commence un message. S'il en avait un en cours, il le recommence : une liaison coupée fait refaire la demande.
    Begin,
    /// La suite du message en cours.
    Text(String),
    /// Le message est fini. Voici son texte entier : c'est lui qui fait foi.
    Message(String),
    /// Un outil dont l'effet se montre a fait son travail.
    Done,
    /// Où en est le compte Claude.
    Account(AccountUsage),
}

#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub end: End,
    /// Ce que le tour a coûté, au prix de l'API.
    pub dollars: f64,
    /// La taille de la session à la fin, en jetons.
    pub context: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum End {
    Finished,
    /// La session à reprendre n'existe plus.
    SessionLost,
    Failed(Failure),
}

/// Pourquoi le tuteur n'a pas répondu. `detail` est pour le propriétaire.
#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub cause: Cause,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cause {
    /// Le compte Claude a atteint sa limite, jusqu'à cet instant s'il est connu.
    AccountLimit(Option<Instant>),
    /// Claude refuse le jeton du compte.
    SignedOut,
    /// Claude refuse ce que contient la session : la reprendre donnerait le même refus.
    Refused,
    /// Tout le reste : réessayer peut marcher.
    Broken,
}

impl Failure {
    pub fn broken(detail: impl Into<String>) -> Self {
        Self { cause: Cause::Broken, detail: detail.into() }
    }
}

impl Tutor {
    /// `desk` : un dossier à lui, dans les données. `port` : celui où ses outils sont servis.
    pub fn new(claude: config::Claude, desk: PathBuf, port: u16) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&desk).with_context(|| format!("le dossier du tuteur, {}", desk.display()))?;
        std::fs::write(desk.join("RESUME.md"), prompts::SUMMARY).context("la consigne de résumé")?;
        Ok(Self { claude, desk: desk.canonicalize()?, port })
    }

    /// Lui donne un message et raconte sa réponse à mesure.
    pub async fn answer(&self, launch: &Launch<'_>, text: &str, tell: impl FnMut(Event)) -> Outcome {
        // Un message qui commence par une barre oblique serait une commande de Claude Code, qui n'irait pas jusqu'au modèle.
        let text = if text.starts_with('/') { format!(" {text}") } else { text.to_string() };
        self.run(launch, &text, false, tell).await
    }

    /// Fait résumer sa session.
    pub async fn summarize(&self, launch: &Launch<'_>) -> Outcome {
        self.run(launch, "/compact", true, |_| {}).await
    }

    async fn run(&self, launch: &Launch<'_>, text: &str, summary: bool, mut tell: impl FnMut(Event)) -> Outcome {
        let mut reading = Reading::default();
        let end = match self.converse(launch, text, summary, &mut reading, &mut tell).await {
            Ok(Closing { finish: Some(finish), .. }) => reading.end(&finish),
            Ok(Closing { errors, code, .. }) if errors.is_empty() => {
                End::Failed(Failure::broken(format!("Claude Code s'est arrêté sans finir (code {code:?})")))
            }
            Ok(Closing { errors, .. }) => End::Failed(Failure::broken(errors)),
            Err(failure) => End::Failed(failure),
        };
        Outcome { end, dollars: reading.dollars, context: reading.context }
    }

    async fn converse(
        &self,
        launch: &Launch<'_>,
        text: &str,
        summary: bool,
        reading: &mut Reading,
        tell: &mut impl FnMut(Event),
    ) -> Result<Closing, Failure> {
        let file = |text: &str| written(text).map_err(|e| Failure::broken(format!("ses consignes : {e}")));
        let (rules, access) = (file(launch.system)?, file(&self.access(launch.pass))?);
        let mut child = self
            .command(launch, rules.path(), access.path(), summary)
            .spawn()
            .map_err(|e| Failure::broken(format!("« {} » ne se lance pas : {e}", self.claude.program.display())))?;

        // Son entrée et sa sortie d'erreur ont chacune leur tâche : un tube plein d'un côté bloquerait tout.
        let feeding = child.stdin.take().map(|mut input| {
            let text = text.to_string();
            // S'il est déjà mort, sa sortie d'erreur dira mieux pourquoi.
            tokio::spawn(async move { _ = input.write_all(text.as_bytes()).await })
        });
        let errors = child.stderr.take().map(|mut errors| {
            tokio::spawn(async move {
                let mut text = Vec::new();
                let _ = errors.read_to_end(&mut text).await;
                String::from_utf8_lossy(&text).trim().to_string()
            })
        });

        let mut finish = None;
        let mut lines = child.stdout.take().map(|output| BufReader::new(output).lines());
        while let Some(lines) = &mut lines {
            let patience = match (&finish, summary) {
                (Some(_), _) => GOODBYE,
                (None, true) => SUMMARY_SILENCE,
                (None, false) => SILENCE,
            };
            let line = match timeout(patience, lines.next_line()).await {
                Ok(Ok(Some(line))) => line,
                Ok(_) => break,
                // Il a fini mais traîne : ce qu'il a dit reste dit.
                Err(_) if finish.is_some() => break,
                Err(_) => {
                    let _ = child.kill().await;
                    return Err(Failure::broken(format!("rien reçu de Claude Code en {} s", patience.as_secs())));
                }
            };
            match serde_json::from_str(&line) {
                Ok(Line::Result(end)) => {
                    reading.dollars += end.dollars();
                    finish = Some(end);
                }
                Ok(line) => {
                    if let Err(failure) = reading.hear(line, tell) {
                        let _ = child.kill().await;
                        return Err(failure);
                    }
                }
                // Ni la ligne ni l'erreur entière : elles peuvent porter un morceau de la discussion.
                Err(e) => tracing::warn!("une ligne de Claude Code ne se lit pas ({:?}, {})", e.classify(), e.column()),
            }
        }
        let code = goodbye(&mut child).await;
        if let Some(feeding) = feeding {
            feeding.abort();
        }
        let errors = match errors {
            Some(mut errors) => {
                let text = timeout(LAST_ERRORS, &mut errors).await;
                errors.abort();
                text.ok().and_then(Result::ok).unwrap_or_default()
            }
            None => String::new(),
        };
        Ok(Closing { finish, errors: end_of(&errors), code })
    }

    fn command(&self, launch: &Launch<'_>, rules: &Path, access: &Path, summary: bool) -> Command {
        let config::Claude { program, model, effort, home, token } = &self.claude;
        let mut command = Command::new(program);
        command
            .args(["--print", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
            // Nos règles remplacent le prompt de Claude Code, et se relisent à chaque tour : sans « off », il garderait
            // celles du premier message jusqu'au prochain résumé.
            .arg("--system-prompt-file")
            .arg(rules)
            .args(["--system-prompt-snapshot", "off"])
            // Rien de la machine : ni réglage, ni CLAUDE.md, ni navigateur, ni outil intégré, ni autre serveur MCP.
            .args(["--setting-sources", "", "--no-chrome", "--tools", "", "--strict-mcp-config"])
            .arg("--mcp-config")
            .arg(access)
            .args(["--allowedTools", &format!("mcp__{}", tools::SERVER)])
            .arg("--settings")
            .arg(self.settings())
            .args(["--autocompact", &WINDOW.to_string(), "--max-budget-usd", COSTLIEST, "--model", model]);
        if let Some(effort) = effort {
            command.args(["--effort", effort]);
        }
        // `/compact` n'est accepté que si les commandes de Claude Code ne sont pas coupées.
        if !summary {
            command.arg("--disable-slash-commands");
        }
        match launch.session {
            Session::New(session) => command.args(["--session-id", session]),
            Session::Resume(session) => command.args(["--resume", session]),
        };
        command.env_clear().envs(INHERITED.iter().filter_map(|name| Some((name, std::env::var_os(name)?))));
        command.envs(SWITCHED_OFF.map(|name| (name, "1")));
        if let Some(home) = home {
            command.env("CLAUDE_CONFIG_DIR", home);
        }
        if let Some(token) = token {
            command.env("CLAUDE_CODE_OAUTH_TOKEN", token);
        }
        command.current_dir(&self.desk);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        command
    }

    /// Où sont ses outils, et le jeton qui les ouvre.
    fn access(&self, pass: &str) -> String {
        json!({ "mcpServers": { tools::SERVER: {
            "type": "http",
            "url": format!("http://127.0.0.1:{}/", self.port),
            "headers": { "Authorization": format!("Bearer {pass}") },
        } } })
        .to_string()
    }

    fn settings(&self) -> String {
        let summary = self.desk.join("RESUME.md").display().to_string().replace('\'', r"'\''");
        json!({
            // Claude Code efface les vieilles sessions : un parcours peut rester des mois sans qu'on y revienne.
            "cleanupPeriodDays": 3650,
            // Ce qu'affiche ce crochet est la consigne de résumé, du sien comme du nôtre.
            "hooks": { "PreCompact": [{ "hooks": [{ "type": "command", "command": format!("cat '{summary}'") }] }] },
        })
        .to_string()
    }

    /// Efface une session, où que Claude Code l'ait rangée : la conversation, et ce qu'il garde à côté sous le même nom.
    pub fn forget(&self, session: &str) {
        // Un nom trop court serait aussi le début d'autres sessions.
        if session.len() != id::UUID {
            return;
        }
        let home = self.claude.home.clone().or_else(|| Some(Path::new(&std::env::var_os("HOME")?).join(".claude")));
        let Some(Ok(projects)) = home.map(|home| std::fs::read_dir(home.join("projects"))) else { return };
        let kept = projects.flatten().filter_map(|project| std::fs::read_dir(project.path()).ok()).flatten().flatten();
        for kept in kept.filter(|kept| kept.file_name().to_string_lossy().starts_with(session)) {
            let path = kept.path();
            let erased = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            if let Err(e) = erased {
                tracing::warn!("{} n'a pas pu être effacé : {e}", path.display());
            }
        }
    }
}

/// Comment le processus a fini.
struct Closing {
    finish: Option<Finish>,
    errors: String,
    code: Option<i32>,
}

/// Ce qu'on retient d'un tour en le lisant.
#[derive(Default)]
struct Reading {
    /// Il a dit de quels outils il dispose, et ce sont les nôtres.
    isolated: bool,
    dollars: f64,
    context: Option<u64>,
    /// Les outils appelés dont l'effet se montrera, en attente de leur résultat.
    called: HashSet<String>,
    /// Un refus de l'API : son genre, et la phrase de Claude Code.
    refusal: Option<(String, String)>,
    /// Quand la limite du compte sera levée, si elle est atteinte.
    limit: Option<Option<i64>>,
}

impl Reading {
    fn hear(&mut self, line: Line, tell: &mut impl FnMut(Event)) -> Result<(), Failure> {
        match line {
            Line::System(system) if system.subtype == "init" => {
                check_tools(&system)?;
                self.isolated = true;
            }
            Line::System(System { compact_metadata: Some(summary), .. }) => self.context = Some(summary.post_tokens),
            Line::StreamEvent { event } if event.kind == "message_start" => tell(Event::Begin),
            Line::StreamEvent { event } => {
                if let Some(text) = event.delta.text.filter(|text| !text.is_empty()) {
                    self.trusted()?;
                    tell(Event::Text(text));
                }
            }
            Line::Assistant(assistant) => {
                let usage = assistant.message.usage;
                let blocks = assistant.message.blocks();
                if let Some(kind) = assistant.error {
                    let said = blocks.into_iter().find_map(|block| match block {
                        Block::Text { text } => Some(text),
                        _ => None,
                    });
                    self.refusal = Some((kind, said.unwrap_or_default()));
                    return Ok(());
                }
                self.trusted()?;
                self.context = usage.map(stream::Usage::context).filter(|size| *size > 0).or(self.context);
                for block in blocks {
                    match block {
                        Block::Text { text } if !text.trim().is_empty() => tell(Event::Message(text.trim().into())),
                        Block::ToolUse { id, name } if shows(&name) => _ = self.called.insert(id),
                        _ => {}
                    }
                }
            }
            Line::User { message } => {
                for block in message.blocks() {
                    if let Block::ToolResult { tool_use_id, is_error } = block
                        && self.called.remove(&tool_use_id)
                        && is_error != Some(true)
                    {
                        tell(Event::Done);
                    }
                }
            }
            Line::RateLimitEvent { rate_limit_info: limit } => {
                if limit.status == "rejected" {
                    self.limit = Some(limit.resets_at);
                }
                if let Some(usage) = account(&limit) {
                    tell(Event::Account(usage));
                }
            }
            Line::System(_) | Line::Result(_) | Line::Other => {}
        }
        Ok(())
    }

    /// Rien de ce qu'il écrit ne passe tant qu'on ne sait pas de quoi il dispose.
    fn trusted(&self) -> Result<(), Failure> {
        if self.isolated {
            Ok(())
        } else {
            Err(Failure::broken("le tuteur a parlé sans dire de quels outils il dispose"))
        }
    }

    fn end(&self, finish: &Finish) -> End {
        if finish.startup_failure_reason.as_deref() == Some("resume_target_not_found") {
            return End::SessionLost;
        }
        let refused = finish.stop_reason.as_deref() == Some("refusal");
        if !finish.is_error && !refused {
            return End::Finished;
        }
        let (kind, said) = self.refusal.clone().unwrap_or_default();
        let detail = [said, finish.result.clone().unwrap_or_default(), finish.errors.join(" ; ")]
            .into_iter()
            .find(|text| !text.is_empty())
            .unwrap_or_else(|| "Claude Code a échoué sans dire pourquoi".into());
        let cause = match (kind.as_str(), finish.api_error_status) {
            ("rate_limit", _) if self.limit.is_some() => {
                Cause::AccountLimit(self.limit.flatten().map(|seconds| seconds * 1000))
            }
            ("authentication_failed" | "oauth_org_not_allowed" | "account_on_hold", _) | (_, Some(401 | 403)) => {
                Cause::SignedOut
            }
            // Une demande que l'API ne prendra jamais, telle quelle : trop longue, abîmée, contraire à ses règles.
            (_, Some(400 | 413 | 422)) => Cause::Refused,
            _ if refused => Cause::Refused,
            _ => Cause::Broken,
        };
        End::Failed(Failure { cause, detail })
    }
}

/// Un outil dont l'effet se montre dans la discussion.
fn shows(name: &str) -> bool {
    let prefix = format!("mcp__{}__", tools::SERVER);
    name.strip_prefix(&prefix).is_some_and(|tool| tools::SHOWN.contains(&tool))
}

/// Il a nos outils, tous, et rien d'autre. Une mise à jour de Claude Code qui lui en donnerait de nouveaux, ou un serveur
/// qui n'a pas répondu, se voit ici plutôt que chez un élève.
fn check_tools(init: &System) -> Result<(), Failure> {
    let expected: HashSet<String> = tools::NAMES.iter().map(|tool| format!("mcp__{}__{tool}", tools::SERVER)).collect();
    let given: HashSet<String> = init.tools.iter().cloned().collect();
    if given == expected {
        return Ok(());
    }
    let list = |tools: Vec<&String>| tools.into_iter().cloned().collect::<Vec<_>>().join(", ");
    let servers: HashMap<_, _> = init.mcp_servers.iter().map(|s| (s.name.as_str(), s.status.as_str())).collect();
    Err(Failure::broken(format!(
        "le tuteur n'a pas exactement ses outils (en trop : {} ; manquants : {} ; serveurs : {servers:?})",
        list(given.difference(&expected).collect()),
        list(expected.difference(&given).collect()),
    )))
}

fn account(limit: &RateLimit) -> Option<AccountUsage> {
    let window = |quota: Quota| UsageWindow { used: quota.utilization, resets_at: quota.resets_at * 1000 };
    let session = limit.unified_windows.five_hour.map(window);
    let week = limit.unified_windows.seven_day.map(window);
    (session.is_some() || week.is_some()).then(|| AccountUsage { at: clock::now(), session, week })
}

/// Un fichier que lui seul peut lire. Une ligne de commande, tout le monde la lit ; et un objectif peut y être trop long.
fn written(text: &str) -> std::io::Result<NamedTempFile> {
    let mut file = tempfile::Builder::new().prefix("tuteur-").tempfile()?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    Ok(file)
}

/// Attend qu'il s'éteigne : tant qu'il écrit sa session, on ne peut pas la reprendre.
async fn goodbye(child: &mut Child) -> Option<i32> {
    match timeout(GOODBYE, child.wait()).await {
        Ok(status) => status.ok()?.code(),
        Err(_) => {
            let _ = child.kill().await;
            None
        }
    }
}

fn end_of(text: &str) -> String {
    let skipped = text.chars().count().saturating_sub(600);
    text.chars().skip(skipped).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tutor(desk: &Path) -> Tutor {
        let claude = config::Claude {
            program: "claude".into(),
            model: "opus".into(),
            effort: None,
            home: Some("/claude".into()),
            token: Some("jeton".into()),
        };
        Tutor::new(claude, desk.to_path_buf(), 4242).unwrap()
    }

    fn told(tutor: &Tutor, session: Session, summary: bool) -> (Vec<String>, HashMap<String, String>) {
        let launch = Launch { system: "", session, pass: "laissez-passer" };
        let command = tutor.command(&launch, Path::new("/regles"), Path::new("/outils"), summary);
        let text = |value: &std::ffi::OsStr| value.to_string_lossy().into_owned();
        let command = command.as_std();
        let environment = command.get_envs().filter_map(|(name, value)| Some((text(name), text(value?)))).collect();
        (command.get_args().map(text).collect(), environment)
    }

    #[test]
    fn il_n_herite_de_rien() {
        let desk = tempfile::tempdir().unwrap();
        let (arguments, environment) = told(&tutor(desk.path()), Session::Resume("abc"), false);
        let after = |name: &str| arguments[arguments.iter().position(|a| a == name).expect(name) + 1].as_str();
        assert_eq!((after("--tools"), after("--setting-sources")), ("", ""));
        for option in ["--strict-mcp-config", "--no-chrome", "--disable-slash-commands"] {
            assert!(arguments.iter().any(|a| a == option), "{option}");
        }
        assert_eq!((after("--resume"), after("--autocompact")), ("abc", "183000"));
        // Une ligne de commande se lit par tous les comptes de la machine.
        assert_eq!((after("--system-prompt-file"), after("--mcp-config")), ("/regles", "/outils"));
        assert!(!arguments.iter().any(|a| a.contains("laissez-passer")));

        let allowed = |name: &String| {
            INHERITED.contains(&name.as_str())
                || SWITCHED_OFF.contains(&name.as_str())
                || ["CLAUDE_CONFIG_DIR", "CLAUDE_CODE_OAUTH_TOKEN"].contains(&name.as_str())
        };
        assert!(environment.keys().all(allowed), "{:?}", environment.keys());
        assert_eq!(environment["CLAUDE_CODE_OAUTH_TOKEN"], "jeton");
    }

    #[test]
    fn un_resume_a_besoin_des_commandes_de_claude_code() {
        let desk = tempfile::tempdir().unwrap();
        let (arguments, _) = told(&tutor(desk.path()), Session::Resume("abc"), true);
        assert!(!arguments.iter().any(|a| a == "--disable-slash-commands"));
        assert!(std::fs::read_to_string(desk.path().join("RESUME.md")).unwrap().contains("Ce résumé remplace"));
    }

    fn hear(lines: &[&str]) -> (Vec<Event>, Reading, Result<(), Failure>) {
        let (mut events, mut reading) = (Vec::new(), Reading::default());
        for line in lines {
            if let Err(failure) = reading.hear(serde_json::from_str(line).unwrap(), &mut |event| events.push(event)) {
                return (events, reading, Err(failure));
            }
        }
        (events, reading, Ok(()))
    }

    #[test]
    fn un_outil_de_plus_ou_de_moins_arrete_le_tour() {
        let init = |tools: &str| format!(r#"{{"type":"system","subtype":"init","tools":[{tools}],"mcp_servers":[]}}"#);
        let ours = tools::NAMES.map(|tool| format!(r#""mcp__cours__{tool}""#)).join(",");
        assert!(hear(&[&init(&ours)]).2.is_ok());
        let extra = hear(&[&init(&format!(r#"{ours},"Bash""#))]).2.unwrap_err();
        assert!(extra.detail.contains("en trop : Bash"), "{}", extra.detail);
        assert!(hear(&[&init("")]).2.unwrap_err().detail.contains("manquants : mcp__cours__"));
        // Sans `init`, ou s'il ne se lit pas, on ne sait pas : rien ne passe.
        let spoken = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Bonjour."}]}}"#;
        let (events, _, unknown) = hear(&[spoken]);
        assert_eq!((events, unknown.is_err()), (vec![], true));
    }

    #[test]
    fn une_reponse_se_raconte_dans_l_ordre() {
        let ours = tools::NAMES.map(|tool| format!(r#""mcp__cours__{tool}""#)).join(",");
        let init = format!(r#"{{"type":"system","subtype":"init","tools":[{ours}]}}"#);
        let (events, reading, _) = hear(&[
            &init,
            r#"{"type":"stream_event","event":{"type":"message_start","message":{}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Ju"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Juste.\n"}],"usage":{"input_tokens":2,"cache_read_input_tokens":4000,"output_tokens":98}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__cours__creer_notion","input":{}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"mcp__cours__lister_notions","input":{}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2"},{"type":"tool_result","tool_use_id":"t1"}]}}"#,
        ]);
        assert_eq!(events, [Event::Begin, Event::Text("Ju".into()), Event::Message("Juste.".into()), Event::Done]);
        assert_eq!(reading.context, Some(4100));
    }

    #[test]
    fn un_refus_de_l_api_n_est_pas_une_parole_du_tuteur() {
        let finish = |line: &str| -> Finish { serde_json::from_str(line).unwrap() };
        let (events, reading, _) = hear(&[
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1798152000,"rateLimitType":"five_hour"}}"#,
            r#"{"type":"assistant","error":"rate_limit","message":{"content":[{"type":"text","text":"You've hit your session limit"}]}}"#,
        ]);
        assert_eq!(events, []);
        let End::Failed(failure) = reading.end(&finish(r#"{"is_error":true,"api_error_status":429}"#)) else {
            panic!()
        };
        assert_eq!(failure.cause, Cause::AccountLimit(Some(1_798_152_000_000)));
        assert_eq!(failure.detail, "You've hit your session limit");

        // Un ralentissement passager porte le même nom, sans limite atteinte : réessayer peut marcher.
        let (_, reading, _) = hear(&[
            r#"{"type":"assistant","error":"rate_limit","message":{"content":[{"type":"text","text":"Server is temporarily limiting requests"}]}}"#,
        ]);
        let End::Failed(failure) = reading.end(&finish(r#"{"is_error":true,"api_error_status":429}"#)) else {
            panic!()
        };
        assert_eq!(failure.cause, Cause::Broken);

        let refused = Reading::default().end(&finish(r#"{"is_error":true,"api_error_status":401,"result":"Failed"}"#));
        assert!(matches!(refused, End::Failed(Failure { cause: Cause::SignedOut, .. })));
        for line in [r#"{"is_error":true,"api_error_status":400}"#, r#"{"is_error":false,"stop_reason":"refusal"}"#] {
            let refused = Reading::default().end(&finish(line));
            assert!(matches!(refused, End::Failed(Failure { cause: Cause::Refused, .. })), "{line}");
        }
        let lost = finish(r#"{"is_error":true,"startup_failure_reason":"resume_target_not_found"}"#);
        assert_eq!(Reading::default().end(&lost), End::SessionLost);
    }

    #[test]
    fn oublier_une_session_n_en_touche_pas_d_autre() {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().join("projects/-donnees-tuteur");
        std::fs::create_dir_all(&project).unwrap();
        let (gone, other) = (id::uuid(), id::uuid());
        for session in [&gone, &other] {
            std::fs::create_dir(project.join(session)).unwrap();
            for suffix in [".jsonl", ".jsonl.superseded-1798140000000", ".orphaned-1798140000000-a1.jsonl"] {
                std::fs::write(project.join(format!("{session}{suffix}")), "").unwrap();
            }
        }
        let mut tutor = tutor(home.path());
        tutor.claude.home = Some(home.path().to_path_buf());
        tutor.forget("");
        tutor.forget(&gone);
        let left: Vec<String> =
            std::fs::read_dir(&project).unwrap().map(|file| file.unwrap().file_name().into_string().unwrap()).collect();
        assert!(left.len() == 4 && left.iter().all(|name| name.starts_with(&other)), "{left:?}");
    }
}
