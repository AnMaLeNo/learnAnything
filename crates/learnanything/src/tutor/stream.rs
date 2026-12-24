//! Ce que Claude Code écrit : une ligne JSON par évènement (`--output-format stream-json`). On n'en lit que ce qui sert.

use std::collections::HashMap;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer};

/// Un champ qui manque ou qui vaut `null` prend sa valeur par défaut : ce qu'on ne sait pas ne doit pas faire perdre le reste.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(value: D) -> Result<T, D::Error> {
    Option::deserialize(value).map(Option::unwrap_or_default)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Line {
    System(System),
    /// Un bout de message, au fil de l'eau.
    StreamEvent {
        event: Partial,
    },
    /// Un bloc fini : un texte, ou l'appel d'un outil.
    Assistant(Assistant),
    /// Ce qu'un outil a rendu.
    User {
        message: Message,
    },
    RateLimitEvent {
        rate_limit_info: RateLimit,
    },
    Result(Finish),
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct System {
    #[serde(default, deserialize_with = "or_default")]
    pub subtype: String,
    #[serde(default, deserialize_with = "or_default")]
    pub tools: Vec<String>,
    #[serde(default, deserialize_with = "or_default")]
    pub mcp_servers: Vec<McpServer>,
    pub compact_metadata: Option<Compacted>,
}

#[derive(Debug, Deserialize)]
pub struct McpServer {
    pub name: String,
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct Compacted {
    /// La taille de la session après le résumé, en jetons.
    pub post_tokens: u64,
}

#[derive(Debug, Deserialize)]
pub struct Partial {
    /// `message_start` : le modèle commence un message. S'il en avait déjà un en cours, il le recommence.
    #[serde(rename = "type", default, deserialize_with = "or_default")]
    pub kind: String,
    #[serde(default, deserialize_with = "or_default")]
    pub delta: Delta,
}

/// Ce qui s'ajoute. Seul un texte a un `text` : ni une signature, ni la fin d'un message.
#[derive(Debug, Default, Deserialize)]
pub struct Delta {
    pub text: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Assistant {
    pub message: Message,
    /// Le genre d'erreur, quand ce n'est pas le modèle qui parle mais Claude Code qui dit un refus de l'API.
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    pub content: Blocks,
    pub usage: Option<Usage>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Blocks {
    Several(Vec<Block>),
    /// Un texte tout simple : le résumé d'une session.
    One(IgnoredAny),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
    },
    ToolResult {
        tool_use_id: String,
        is_error: Option<bool>,
    },
    #[serde(other)]
    Other,
}

impl Message {
    pub fn blocks(self) -> Vec<Block> {
        match self.content {
            Blocks::Several(blocks) => blocks,
            Blocks::One(_) => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Usage {
    input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

impl Usage {
    /// La taille de la session après ce message : tout ce qui a été lu, et ce qui vient d'être écrit.
    pub fn context(self) -> u64 {
        let Self { input_tokens, cache_creation_input_tokens, cache_read_input_tokens, output_tokens } = self;
        [input_tokens, cache_creation_input_tokens, cache_read_input_tokens, output_tokens].into_iter().flatten().sum()
    }
}

/// Où en est l'abonnement. Les instants sont en secondes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimit {
    #[serde(default, deserialize_with = "or_default")]
    pub status: String,
    pub resets_at: Option<i64>,
    #[serde(default, deserialize_with = "or_default")]
    pub unified_windows: Windows,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Windows {
    pub five_hour: Option<Quota>,
    pub seven_day: Option<Quota>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Quota {
    pub utilization: f64,
    #[serde(rename = "resetsAt")]
    pub resets_at: i64,
}

/// La fin du tour.
#[derive(Debug, Deserialize)]
pub struct Finish {
    #[serde(default, deserialize_with = "or_default")]
    pub is_error: bool,
    pub result: Option<String>,
    #[serde(default, deserialize_with = "or_default")]
    pub errors: Vec<String>,
    pub stop_reason: Option<String>,
    pub startup_failure_reason: Option<String>,
    pub api_error_status: Option<u16>,
    /// Ce que ce lancement a consommé, modèle par modèle. (`total_cost_usd`, lui, compte toute la session.)
    #[serde(default, deserialize_with = "or_default")]
    model_usage_since_last_result: HashMap<String, Spending>,
}

#[derive(Debug, Deserialize)]
struct Spending {
    #[serde(rename = "costUSD", default, deserialize_with = "or_default")]
    cost: f64,
}

impl Finish {
    pub fn dollars(&self) -> f64 {
        self.model_usage_since_last_result.values().map(|model| model.cost).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Line {
        serde_json::from_str(line).expect("une ligne de Claude Code")
    }

    /// Des lignes relevées sur Claude Code 2.1.358 le 24 décembre 2026, raccourcies.
    #[test]
    fn les_vraies_lignes_se_lisent() {
        let Line::System(init) = read(
            r#"{"type":"system","subtype":"init","cwd":"/x","session_id":"cf3c","tools":["mcp__cours__creer_notion"],"mcp_servers":[{"name":"cours","status":"connected","source":"dynamic"}],"model":"claude-opus-5-6","plugins":[]}"#,
        ) else {
            panic!()
        };
        assert_eq!((init.tools.len(), init.mcp_servers[0].status.as_str()), (1, "connected"));

        let Line::StreamEvent { event } = read(
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":" 2, car 5 "}},"session_id":"cf3c","parent_tool_use_id":null}"#,
        ) else {
            panic!()
        };
        assert_eq!(event.delta.text.as_deref(), Some(" 2, car 5 "));
        for silent in [
            r#"{"type":"stream_event","event":{"type":"message_stop"},"session_id":"cf3c"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"signature_delta","signature":"x"}}}"#,
            r#"{"type":"stream_event","event":{"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{}}}"#,
        ] {
            let Line::StreamEvent { event } = read(silent) else { panic!() };
            assert_eq!(event.delta.text, None);
        }

        let Line::RateLimitEvent { rate_limit_info: limit } = read(
            r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1798152000,"rateLimitType":"five_hour","unifiedWindows":{"five_hour":{"utilization":0.04,"resetsAt":1798152000,"status":"allowed"},"seven_day":{"utilization":0.4,"resetsAt":1798336800,"status":"allowed"}}}}"#,
        ) else {
            panic!()
        };
        assert_eq!(limit.unified_windows.seven_day.map(|w| w.utilization), Some(0.4));

        let Line::Result(finish) = read(
            r#"{"type":"result","subtype":"success","is_error":false,"result":"Bien.","total_cost_usd":0.0203,"model_usage_since_last_result":{"claude-opus-5-6":{"inputTokens":2,"costUSD":0.0032024},"claude-haiku-5-5":{"costUSD":0.0001}},"api_error_status":null}"#,
        ) else {
            panic!()
        };
        assert!((finish.dollars() - 0.0033024).abs() < 1e-9, "le coût de ce tour, pas celui de la session");
        assert!(matches!(read(r#"{"type":"du_nouveau","x":1}"#), Line::Other));
    }

    #[test]
    fn un_champ_accessoire_vide_ne_fait_pas_perdre_la_ligne() {
        let Line::Assistant(said) = read(
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Oui."}],"usage":{"input_tokens":7,"output_tokens":null}}}"#,
        ) else {
            panic!()
        };
        assert_eq!(said.message.usage.map(Usage::context), Some(7));
        let Line::Result(finish) = read(
            r#"{"type":"result","is_error":null,"errors":null,"model_usage_since_last_result":{"x":{"costUSD":null}}}"#,
        ) else {
            panic!()
        };
        assert_eq!((finish.is_error, finish.dollars()), (false, 0.0));
    }

    #[test]
    fn un_resume_et_le_resultat_d_un_outil_se_distinguent() {
        let Line::User { message } = read(r#"{"type":"user","message":{"role":"user","content":"Un résumé."}}"#)
        else {
            panic!()
        };
        assert!(message.blocks().is_empty());
        let Line::User { message } = read(
            r#"{"type":"user","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","is_error":true,"content":[{"type":"text","text":"non"}]}]}}"#,
        ) else {
            panic!()
        };
        assert!(matches!(&message.blocks()[..], [Block::ToolResult { is_error: Some(true), .. }]));
    }
}
