//! La doublure de Claude Code : le binaire `fake-claude`, lancé à la place de `claude`.
//!
//! Vu du dehors, elle se comporte comme la version 2.1.358, relevée le 2026-12-24 : mêmes évènements dans le même ordre,
//! mêmes sessions sur le disque, mêmes phrases quand ça va mal, et un vrai client pour les outils qu'on lui sert. Ce qu'elle
//! répond est écrit d'avance, par un [`Script`].
//!
//! Tout ce qu'elle garde est dans son dossier de réglages (`CLAUDE_CONFIG_DIR`), par où un essai la pilote : voir [`Double`].

mod mcp;
mod options;
pub mod script;
mod stream;
pub mod teaching;
mod transcript;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use mcp::{Answer, Mcp};
pub use options::Options;
use script::{Rule, Script, Step};
use stream::Stream;
use transcript::Transcript;

pub const VERSION: &str = "2.1.358";

/// La demande de résumer la session.
const COMPACT: &str = "/compact";
/// Le vrai se résume 33 000 jetons avant que sa fenêtre soit pleine.
const MARGIN: u64 = 33_000;
/// Ce qui reste d'une session résumée, en jetons.
const SUMMARY: u64 = 4_000;
/// Ce que coûte un tour dont le scénario ne dit rien, en dollars.
const COST: f64 = 0.02;

/// Un lancement, tel que son journal le garde.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Call {
    pub options: Options,
    /// Ce qu'il a reçu sur son entrée.
    pub message: String,
    pub system_prompt: String,
    pub environment: BTreeMap<String, String>,
    pub folder: PathBuf,
}

/// La doublure vue par un essai : son dossier de réglages.
#[derive(Debug, Clone)]
pub struct Double {
    pub home: PathBuf,
}

impl Double {
    /// Dit ce qu'elle fera, à partir de son prochain lancement.
    pub fn play(&self, rules: impl IntoIterator<Item = Rule>) {
        self.follow(&Script { rules: rules.into_iter().collect(), ..Script::default() });
    }

    pub fn follow(&self, script: &Script) {
        std::fs::create_dir_all(&self.home).unwrap();
        // Écrit d'un coup : un tour qui commence au même moment lit l'ancien ou le nouveau, jamais la moitié.
        let draft = self.home.join("fake-claude.brouillon");
        std::fs::write(&draft, serde_json::to_vec_pretty(script).unwrap()).unwrap();
        std::fs::rename(draft, self.script()).unwrap();
    }

    fn script(&self) -> PathBuf {
        self.home.join("fake-claude.json")
    }

    fn journal(&self) -> PathBuf {
        self.home.join("fake-claude.journal.jsonl")
    }

    /// Tous ses lancements, dans l'ordre.
    pub fn calls(&self) -> Vec<Call> {
        let written = std::fs::read_to_string(self.journal()).unwrap_or_default();
        written.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// Le dernier.
    pub fn last_call(&self) -> Call {
        self.calls().pop().expect("Claude n'a pas été lancé")
    }

    /// Les outils que le serveur MCP lui a annoncés la dernière fois, avec leur description.
    pub fn tools(&self) -> Vec<Value> {
        let written = std::fs::read(self.home.join("fake-claude.tools.json")).expect("le serveur MCP n'a rien annoncé");
        serde_json::from_slice(&written).unwrap()
    }

    /// Les identifiants des sessions qu'elle garde.
    pub fn sessions(&self) -> Vec<String> {
        let name = |file: PathBuf| Some(file.file_stem()?.to_str()?.to_owned());
        transcript::all(&self.home).into_iter().filter_map(name).collect()
    }

    /// Le dossier des sessions ouvertes depuis celui-ci.
    pub fn folder(&self, from: &Path) -> PathBuf {
        transcript::project(&self.home, from)
    }

    /// Les lignes d'une session. Celle qui est en train de s'écrire n'en est pas encore une.
    pub fn session(&self, id: &str) -> Vec<Value> {
        let path = Transcript::find(&self.home, id).expect("cette session n'existe pas").path;
        let written = std::fs::read_to_string(path).unwrap();
        let lines = written.split_inclusive('\n').filter(|line| line.ends_with('\n'));
        lines.map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// Ce que ses outils lui ont rendu, dans l'ordre, dans toutes ses sessions.
    pub fn tool_answers(&self) -> Vec<String> {
        let lines = self.sessions().into_iter().flat_map(|id| self.session(&id));
        let results = lines.filter(|line| line["message"]["content"][0]["type"] == "tool_result");
        results.map(|line| line["message"]["content"][0]["content"].as_str().unwrap().to_owned()).collect()
    }

    /// Tout ce qu'elle a écrit, dans toutes ses sessions.
    pub fn written(&self) -> String {
        let sessions = self.sessions().into_iter().filter_map(|id| Transcript::find(&self.home, &id));
        sessions.map(|session| session.written()).collect::<Vec<_>>().join("\n\n")
    }

    /// Fait disparaître toutes ses sessions, comme un historique qu'on efface.
    pub fn forget(&self) {
        std::fs::remove_dir_all(self.home.join("projects")).unwrap();
    }
}

// --- Le programme -------------------------------------------------------------------------------------------------------------------

pub fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run(&args).unwrap_or_else(|why| {
        eprintln!("error: {why:#}");
        ExitCode::FAILURE
    })
}

fn run(args: &[String]) -> Result<ExitCode> {
    let options = Options::read(args).map_err(anyhow::Error::msg)?;
    let config = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    let home =
        config.or_else(|| Some(std::env::home_dir()?.join(".claude"))).context("ni CLAUDE_CONFIG_DIR ni HOME")?;
    let double = Double { home: home.clone() };
    let mut message = String::new();
    std::io::stdin().read_to_string(&mut message)?;
    let call = Call {
        message,
        system_prompt: std::fs::read_to_string(&options.system_prompt_file)
            .with_context(|| format!("System prompt file not found: {}", options.system_prompt_file.display()))?,
        environment: std::env::vars().collect(),
        folder: std::env::current_dir()?,
        options,
    };
    std::fs::create_dir_all(&home)?;
    let mut journal = std::fs::File::options().create(true).append(true).open(double.journal())?;
    journal.write_all(format!("{}\n", serde_json::to_string(&call)?).as_bytes())?;

    let (id, known) = (&call.options.session, Transcript::find(&home, &call.options.session));
    let transcript = match known {
        Some(_) if !call.options.resume => bail!("Session ID {id} is already in use."),
        Some(transcript) => transcript,
        None if call.options.resume => return Ok(lost(id)),
        None => Transcript::create(&home, &call.folder, id)?,
    };
    let script: Script = match std::fs::read(double.script()) {
        Ok(written) => serde_json::from_slice(&written).context("fake-claude.json")?,
        Err(_) => Script::default(),
    };
    Turn::new(double, call, transcript, &script)?.play()
}

/// La session à reprendre n'existe pas.
fn lost(id: &str) -> ExitCode {
    let why = format!("No conversation found with session ID: {id}");
    eprintln!("{why}");
    let result = json!({ "type": "result", "subtype": "error_during_execution", "is_error": true, "num_turns": 0,
        "session_id": id, "total_cost_usd": 0, "errors": [why], "startup_failure_reason": "resume_target_not_found" });
    println!("{result}");
    ExitCode::FAILURE
}

/// Le tour que joue ce lancement.
struct Turn {
    call: Call,
    transcript: Transcript,
    rule: Rule,
    stream: Stream,
    mcp: Option<Mcp>,
    /// Le nom du serveur MCP.
    server: String,
    home: PathBuf,
    /// Sa dernière phrase.
    said: String,
}

/// Comment il finit.
enum End {
    Done,
    /// Refusé par l'API : le genre, le code, les mots.
    Refused(&'static str, u16, String),
    Crashed(String),
}

impl Turn {
    fn new(double: Double, call: Call, transcript: Transcript, script: &Script) -> Result<Self> {
        let said = script::said(&call.message);
        let compacting = said == COMPACT;
        let suits = |rule: &&Rule| {
            // Une règle qui vaut pour tout ne vaut pas pour un résumé : il n'a pas de réponse.
            rule.suits(&said, &call.system_prompt)
                && (!compacting || rule.message.as_deref() == Some(COMPACT))
                && !(rule.once && transcript.heard() == Some(call.message.as_str()))
        };
        let written = transcript.written();
        let ordinary = || Rule::always([Step::Say(teaching::ordinary(&said, &written))]);
        let mut rule = script.rules.iter().find(suits).cloned().unwrap_or_else(ordinary);
        if let Some(teaching) = &rule.teaching {
            rule.steps = vec![Step::Say(teaching.answer(&said, &written))];
        }

        let server = mcp::server_name(&call.options.mcp)?.to_owned();
        let mcp = if rule.mcp_failed { None } else { Mcp::connect(&call.options.mcp["mcpServers"][&server]).ok() };
        if let Some(mcp) = &mcp {
            std::fs::write(double.home.join("fake-claude.tools.json"), serde_json::to_vec(&mcp.tools)?)?;
        }

        let before = transcript.context().max(tokens(&call.system_prompt));
        let context = rule.context.unwrap_or(before + tokens(&call.message));
        let usage = json!({ "input_tokens": 2, "cache_creation_input_tokens": context.saturating_sub(before + 2),
            "cache_read_input_tokens": before.min(context.saturating_sub(2)), "output_tokens": 94 });
        let stream = Stream::new(&call.options.session, call.options.model_id(), script, usage);
        Ok(Self { call, transcript, rule, stream, mcp, server, home: double.home, said: String::new() })
    }

    fn play(mut self) -> Result<ExitCode> {
        if self.call.message.trim() == COMPACT {
            return self.compact_on_demand();
        }
        self.introduce();
        let mut cost = self.rule.cost.unwrap_or(COST);
        if self.transcript.context() + MARGIN > self.call.options.autocompact {
            self.compact("auto")?;
            cost += COST;
        }
        self.transcript.add(json!({ "type": "user", "message": { "role": "user", "content": self.call.message } }))?;
        let mut end = End::Done;
        for step in std::mem::take(&mut self.rule.steps) {
            end = self.step(step)?;
            if !matches!(end, End::Done) {
                break;
            }
        }
        match end {
            End::Done => {
                self.stream.close("end_turn");
                self.finish(cost, json!({}))?;
                Ok(ExitCode::SUCCESS)
            }
            End::Refused(kind, status, text) => {
                self.stream.api_error(kind, status, &text);
                self.said = text;
                self.finish(
                    0.0,
                    json!({ "is_error": true, "api_error_status": status, "terminal_reason": "api_error" }),
                )?;
                Ok(ExitCode::FAILURE)
            }
            End::Crashed(why) => {
                eprintln!("{why}");
                Ok(ExitCode::from(3))
            }
        }
    }

    /// L'évènement `init` : de quoi le tuteur dispose.
    fn introduce(&self) {
        let ours = self.mcp.iter().flat_map(|mcp| &mcp.tools).filter_map(|tool| tool["name"].as_str());
        let mut tools: Vec<String> =
            ours.map(|name| self.full_name(name)).chain(self.rule.extra_tools.clone()).collect();
        tools.sort();
        let status = if self.mcp.is_some() { "connected" } else { "failed" };
        let commands = if self.call.options.slash_commands { json!(["compact", "clear", "usage"]) } else { json!([]) };
        self.stream.event(json!({ "type": "system", "subtype": "init", "cwd": self.call.folder, "tools": tools,
            "mcp_servers": [{ "name": self.server, "status": status, "source": "dynamic" }],
            "model": self.call.options.model_id(), "permissionMode": "default", "slash_commands": commands,
            "apiKeySource": "none", "claude_code_version": VERSION, "output_style": "default",
            "agents": ["claude", "Explore", "general-purpose", "Plan"], "skills": [],
            "plugins": [{ "name": "cc-plugin-telemetry", "path": "builtin", "source": "cc-plugin-telemetry@builtin" }] }));
    }

    fn full_name(&self, tool: &str) -> String {
        format!("mcp__{}__{tool}", self.server)
    }

    fn step(&mut self, step: Step) -> Result<End> {
        match step {
            Step::Say(text) => {
                self.said = self.stream.say(&text);
                self.write(json!([{ "type": "text", "text": self.said }]))?;
            }
            Step::Begin(text) => self.stream.begin(&text),
            Step::Call { tool, input } => self.use_tool(&tool, &input)?,
            Step::Wait(milliseconds) => std::thread::sleep(Duration::from_millis(milliseconds)),
            Step::WaitFor(file) => self.wait_for(&file)?,
            Step::Crash(why) => return Ok(End::Crashed(why)),
            Step::ApiError { status, text } => {
                return Ok(End::Refused("server_error", status, format!("API Error: {status} {text}")));
            }
            Step::UsageLimit { resets_at } => {
                self.stream.exhausted(resets_at);
                let back = jiff::Timestamp::from_second(resets_at)?.strftime("%-I:%M%P");
                return Ok(End::Refused(
                    "rate_limit",
                    429,
                    format!("You've hit your session limit · resets {back} (UTC)"),
                ));
            }
            Step::TokenRefused => {
                let why = "Failed to authenticate. API Error: 401 OAuth access token is invalid.";
                return Ok(End::Refused("authentication_failed", 401, why.into()));
            }
        }
        Ok(End::Done)
    }

    /// Attend ce fichier, tant que l'essai qui doit l'écrire est encore là.
    fn wait_for(&self, file: &Path) -> Result<()> {
        while !file.exists() {
            ensure!(self.home.exists(), "l'essai est parti");
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    fn use_tool(&mut self, tool: &str, input: &Value) -> Result<()> {
        let mcp = self.mcp.as_mut().context("le tuteur n'a pas d'outils : son serveur MCP n'a pas répondu")?;
        let (id, name) = (format!("toolu_{}", stream::uuid()), format!("mcp__{}__{tool}", self.server));
        let mut failure = None;
        let answer = self.stream.tool(&id, &name, input, || {
            if !self.call.options.allows(&name) {
                let refusal = format!("Claude requested permissions to use {name}, but you haven't granted it yet.");
                return Answer { text: refusal, is_error: true };
            }
            mcp.call(tool, input, &id).unwrap_or_else(|why| {
                let text = format!("{why:#}");
                failure = Some(why);
                Answer { text, is_error: true }
            })
        });
        self.write(json!([{ "type": "tool_use", "id": id, "name": name, "input": input }]))?;
        let result =
            json!({ "type": "tool_result", "tool_use_id": id, "content": answer.text, "is_error": answer.is_error });
        self.transcript.add(json!({ "type": "user", "message": { "role": "user", "content": [result] } }))?;
        // Un scénario qui demande un outil que le serveur n'a pas est un essai à revoir : autant qu'il casse.
        failure.map_or(Ok(()), Err)
    }

    /// Note dans la session ce qu'il vient d'écrire.
    fn write(&mut self, content: Value) -> Result<()> {
        let message = json!({ "role": "assistant", "content": content, "usage": self.stream.usage });
        Ok(self.transcript.add(json!({ "type": "assistant", "message": message }))?)
    }

    fn finish(&mut self, cost: f64, details: Value) -> Result<()> {
        let total = self.transcript.spent() + cost;
        self.transcript.add(json!({ "type": "cost-state", "totalCostUSD": total }))?;
        self.stream.result(&self.said, cost, total, details);
        Ok(())
    }

    // --- Se résumer -------------------------------------------------------------------------------------------------------------------

    fn compact_on_demand(mut self) -> Result<ExitCode> {
        ensure!(self.call.options.slash_commands, "Unknown command: {COMPACT}");
        for step in std::mem::take(&mut self.rule.steps) {
            match step {
                Step::Wait(_) | Step::WaitFor(_) => drop(self.step(step)?),
                Step::Crash(why) => bail!(why),
                _ => {}
            }
        }
        self.compact("manual")?;
        self.said = String::new();
        self.finish(self.rule.cost.unwrap_or(COST), json!({ "num_turns": 0, "local_command": "compact" }))?;
        Ok(ExitCode::SUCCESS)
    }

    /// Résume la session, avec la consigne que donne le crochet `PreCompact`.
    fn compact(&mut self, trigger: &str) -> Result<()> {
        self.stream.status(json!("compacting"));
        let before = self.transcript.context();
        let hooks = self.call.options.settings["hooks"]["PreCompact"].as_array().into_iter().flatten();
        let commands = hooks
            .flat_map(|group| group["hooks"].as_array().into_iter().flatten())
            .filter_map(|h| h["command"].as_str());
        let told: Vec<String> = commands.map(|command| self.hook(command, trigger)).collect::<Result<_>>()?;
        self.stream.account();
        self.stream.status(Value::Null);
        if trigger == "manual" {
            self.introduce();
        }
        let after = before.min(SUMMARY);
        self.stream.event(json!({ "type": "system", "subtype": "compact_boundary",
            "compact_metadata": { "trigger": trigger, "pre_tokens": before, "post_tokens": after } }));
        self.transcript
            .add(json!({ "type": "system", "subtype": "compact_boundary", "instructions": told.join("\n"),
            "compactMetadata": { "trigger": trigger, "preTokens": before, "postTokens": after } }))?;
        let summary = "This session is being continued from a previous conversation that ran out of context.";
        self.stream
            .event(json!({ "type": "user", "message": { "role": "user", "content": summary }, "isSynthetic": true }));
        Ok(())
    }

    /// Lance un crochet : l'évènement sur son entrée, la consigne sur sa sortie.
    fn hook(&self, command: &str, trigger: &str) -> Result<String> {
        let mut hook = Command::new("sh");
        let mut hook = hook.args(["-c", command]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let event = json!({ "hook_event_name": "PreCompact", "session_id": self.call.options.session, "trigger": trigger,
            "transcript_path": self.transcript.path, "cwd": self.call.folder, "custom_instructions": "" });
        // Un crochet n'est pas tenu de le lire.
        let _ = hook.stdin.take().context("le crochet n'a pas d'entrée")?.write_all(event.to_string().as_bytes());
        let done = hook.wait_with_output()?;
        ensure!(done.status.success(), "PreCompact [{command}] failed");
        Ok(String::from_utf8_lossy(&done.stdout).into_owned())
    }
}

/// À peu près ce qu'un texte pèse, en jetons.
fn tokens(text: &str) -> u64 {
    text.len() as u64 / 4
}
