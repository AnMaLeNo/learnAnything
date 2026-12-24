//! Ce qu'il écrit sur sa sortie avec `--output-format stream-json` : une ligne par évènement, dans l'ordre où la version
//! 2.1.358 les donne, bruit compris. Le programme doit trouver ce qui le concerne là-dedans.

use std::io::Write;
use std::time::Duration;

use serde_json::{Value, json};

use super::mcp::Answer;
use super::script::{Pace, Script};

/// La longueur des morceaux de texte, relevée dans une vraie réponse.
const PIECES: [usize; 14] = [2, 18, 24, 1, 13, 6, 11, 16, 8, 7, 18, 24, 11, 3];

/// Ce que Claude dit de la part du compte déjà prise.
const FIVE_HOURS: f64 = 0.04;
const SEVEN_DAYS: f64 = 0.4;

pub struct Stream {
    session: String,
    model: String,
    pace: Pace,
    pieces: Vec<usize>,
    /// Le message en cours : le nombre de blocs déjà écrits. `None` : aucun.
    blocks: Option<usize>,
    /// Le texte commencé et pas encore fini.
    begun: String,
    /// Ce que Claude lit et écrit pour chaque réponse, en jetons.
    pub usage: Value,
    /// Le compte n'a encore rien dit de son usage pendant ce lancement.
    quiet: bool,
}

pub fn uuid() -> String {
    std::fs::read_to_string("/proc/sys/kernel/random/uuid").unwrap_or_default().trim().to_owned()
}

fn pause(milliseconds: u64) {
    if milliseconds > 0 {
        std::thread::sleep(Duration::from_millis(milliseconds));
    }
}

/// Un instant à venir, en secondes Unix, à l'heure pile.
fn next_hour(hours: i64) -> i64 {
    (jiff::Timestamp::now().as_second() / 3600 + hours) * 3600
}

impl Stream {
    pub fn new(session: &str, model: &str, script: &Script, usage: Value) -> Self {
        let pieces = if script.pieces.is_empty() { PIECES.to_vec() } else { script.pieces.clone() };
        Self {
            session: session.into(),
            model: model.into(),
            pace: script.pace,
            pieces,
            blocks: None,
            begun: String::new(),
            usage,
            quiet: true,
        }
    }

    pub fn event(&self, mut event: Value) {
        event["session_id"] = json!(self.session);
        event["uuid"] = json!(uuid());
        let mut out = std::io::stdout().lock();
        // Plus personne ne lit : le programme l'a abandonné.
        if writeln!(out, "{event}").and_then(|()| out.flush()).is_err() {
            std::process::exit(1);
        }
    }

    pub fn status(&self, status: Value) {
        self.event(json!({ "type": "system", "subtype": "status", "status": status }));
    }

    fn part(&self, part: Value) {
        self.event(json!({ "type": "stream_event", "event": part, "parent_tool_use_id": null }));
    }

    // --- Les messages -------------------------------------------------------------------------------------------------------------

    /// Commence un message s'il n'y en a pas : une demande à l'API, où il réfléchit d'abord.
    fn open(&mut self) -> usize {
        if let Some(blocks) = self.blocks {
            return blocks;
        }
        self.status(json!("requesting"));
        let message = json!({ "id": format!("msg_{}", uuid()), "type": "message", "role": "assistant", "content": [],
            "model": self.model, "stop_reason": null, "usage": self.usage });
        self.part(json!({ "type": "message_start", "message": message }));
        let thought = json!({ "type": "thinking", "thinking": "", "signature": "" });
        self.part(json!({ "type": "content_block_start", "index": 0, "content_block": thought }));
        self.event(json!({ "type": "system", "subtype": "thinking_tokens", "estimated_tokens": 50, "estimated_tokens_delta": 50 }));
        pause(self.pace.thinking);
        self.part(json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "thinking_delta", "thinking": "", "estimated_tokens": 50 } }));
        self.finish(0, json!({ "type": "thinking", "thinking": "", "signature": "CAQSzQUK" }));
        *self.blocks.insert(1)
    }

    /// Un bloc fini : le bloc entier, puis la fin du bloc.
    fn finish(&self, index: usize, block: Value) {
        self.event(json!({ "type": "assistant", "parent_tool_use_id": null,
            "message": { "model": self.model, "type": "message", "role": "assistant", "content": [block], "stop_reason": null,
                "usage": self.usage } }));
        self.part(json!({ "type": "content_block_stop", "index": index }));
    }

    /// La suite du texte en cours, écrite au fil de l'eau. Rien ne dit encore que c'est la fin.
    pub fn begin(&mut self, text: &str) {
        let index = self.open();
        if self.begun.is_empty() {
            let empty = json!({ "type": "text", "text": "" });
            self.part(json!({ "type": "content_block_start", "index": index, "content_block": empty }));
        }
        self.begun += text;
        let mut letters = text.chars();
        for length in self.pieces.iter().cycle() {
            let piece: String = letters.by_ref().take(*length).collect();
            if piece.is_empty() {
                break;
            }
            let delta = json!({ "type": "text_delta", "text": piece });
            self.part(json!({ "type": "content_block_delta", "index": index, "delta": delta }));
            pause(self.pace.writing);
        }
    }

    /// La fin d'un message. Le rend entier.
    pub fn say(&mut self, text: &str) -> String {
        self.begin(text);
        let (index, whole) = (self.open(), std::mem::take(&mut self.begun));
        self.finish(index, json!({ "type": "text", "text": whole }));
        self.blocks = Some(index + 1);
        whole
    }

    /// Un message qui n'est pas passé au fil de l'eau.
    pub fn whole(&mut self, text: &str) {
        self.begun.clear();
        let index = self.blocks.unwrap_or(0);
        self.finish(index, json!({ "type": "text", "text": text }));
        self.blocks = Some(index + 1);
    }

    /// Refait la demande : le message en cours repart de rien.
    pub fn again(&mut self) {
        self.event(json!({ "type": "system", "subtype": "api_retry", "attempt": 1, "max_retries": 10,
            "retry_delay_ms": 500, "error_status": null, "error": "unknown" }));
        self.blocks = None;
        self.begun.clear();
    }

    /// Demande un outil. `outcome` : ce qu'il a rendu, connu avant que le message soit fini.
    pub fn tool(&mut self, id: &str, name: &str, input: &Value, outcome: impl FnOnce() -> Answer) -> Answer {
        let index = self.open();
        let started = json!({ "type": "tool_use", "id": id, "name": name, "input": {} });
        self.part(json!({ "type": "content_block_start", "index": index, "content_block": started }));
        let written = input.to_string();
        self.part(json!({ "type": "content_block_delta", "index": index,
            "delta": { "type": "input_json_delta", "partial_json": written } }));
        self.finish(index, json!({ "type": "tool_use", "id": id, "name": name, "input": input }));
        let answer = outcome();
        let mut result =
            json!({ "tool_use_id": id, "type": "tool_result", "content": [{ "type": "text", "text": answer.text }] });
        if answer.is_error {
            result["is_error"] = json!(true);
        }
        self.event(
            json!({ "type": "user", "parent_tool_use_id": null, "message": { "role": "user", "content": [result] } }),
        );
        self.close("tool_use");
        answer
    }

    /// Finit le message en cours, s'il y en a un.
    pub fn close(&mut self, reason: &str) {
        if self.blocks.take().is_some() {
            self.part(json!({ "type": "message_delta", "delta": { "stop_reason": reason }, "usage": self.usage }));
            self.part(json!({ "type": "message_stop" }));
            self.account();
        }
    }

    // --- Le compte ------------------------------------------------------------------------------------------------------------------

    /// Où en est le compte : dit une fois par lancement.
    pub fn account(&mut self) {
        if !std::mem::take(&mut self.quiet) {
            return;
        }
        let window =
            |used: f64, resets_at: i64| json!({ "utilization": used, "resetsAt": resets_at, "status": "allowed" });
        let (session, week) = (window(FIVE_HOURS, next_hour(3)), window(SEVEN_DAYS, next_hour(75)));
        self.event(json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "allowed",
            "resetsAt": session["resetsAt"], "rateLimitType": "five_hour", "overageStatus": "rejected", "isUsingOverage": false,
            "unifiedWindows": { "five_hour": session, "seven_day": week } } }));
    }

    /// Le compte n'a plus de quoi répondre jusqu'à `resets_at`.
    pub fn exhausted(&self, resets_at: i64) {
        let window = |used: f64, resets_at: i64, status: &str| json!({ "utilization": used, "resetsAt": resets_at, "status": status });
        self.event(
            json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "rejected", "resetsAt": resets_at,
            "rateLimitType": "five_hour", "overageStatus": "rejected", "isUsingOverage": false,
            "unifiedWindows": { "five_hour": window(1.0, resets_at, "rejected"),
                "seven_day": window(SEVEN_DAYS, next_hour(75), "allowed") } } }),
        );
    }

    /// Ce que l'API a refusé, écrit comme un message du tuteur : ce n'en est pas un.
    pub fn api_error(&self, kind: &str, status: Option<u16>, text: &str) {
        self.event(
            json!({ "type": "assistant", "error": kind, "is_api_error_message": true, "api_error_status": status,
            "parent_tool_use_id": null, "message": { "model": "<synthetic>", "role": "assistant",
                "content": [{ "type": "text", "text": text }], "usage": { "input_tokens": 0, "output_tokens": 0 } } }),
        );
    }

    /// `cost` : ce lancement seulement. `total` : toute la session depuis son premier message.
    pub fn result(&self, text: &str, cost: f64, total: f64, details: Value) {
        let mut result = json!({ "type": "result", "subtype": "success", "is_error": false, "api_error_status": null, "num_turns": 1,
            "result": text, "total_cost_usd": total, "modelUsage": { &self.model: { "costUSD": total } },
            "model_usage_since_last_result": { &self.model: { "costUSD": cost } }, "usage": self.usage });
        for (name, value) in details.as_object().into_iter().flatten() {
            result[name] = value.clone();
        }
        self.event(result);
    }
}
