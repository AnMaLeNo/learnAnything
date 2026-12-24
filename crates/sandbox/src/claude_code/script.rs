//! Ce que le faux Claude fait de ses tours.
//!
//! L'environnement du tuteur est vidé : ses consignes passent donc par un fichier de son dossier de réglages, relu à chaque
//! lancement. En JSON, tel qu'on l'écrirait à la main :
//!
//! ```json
//! {
//!   "rules": [
//!     { "message": "panne", "steps": [{ "begin": "Je com" }, { "crash": "boum" }] },
//!     { "steps": [{ "say": "C'est ça." }, { "call": { "tool": "creer_notion", "input": {} } }], "cost": 0.5 }
//!   ],
//!   "pace": { "thinking": 1500, "writing": 40 }
//! }
//! ```

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::teaching::Teaching;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Script {
    /// La première qui convient dit ce que fait le tour. Aucune : il enseigne « Notion 1 », puis « Notion 2 »…
    pub rules: Vec<Rule>,
    pub pace: Pace,
    /// La longueur des morceaux de texte, tour à tour. Aucune : celles d'une vraie réponse.
    pub pieces: Vec<usize>,
}

/// Sa vitesse, en millisecondes. Zéro : aussitôt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pace {
    /// Avant le premier mot d'un message.
    pub thinking: u64,
    /// Entre deux morceaux de texte.
    pub writing: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    /// Un morceau de ce que la personne a écrit, sans regarder la casse ; ce qui vient de l'appli n'en est pas. Absent :
    /// n'importe quel message.
    pub message: Option<String>,
    /// Pas deux fois de suite pour ce que la personne a écrit : une panne qui se répare quand on réessaie.
    pub once: bool,
    /// Un morceau de ses consignes : l'objectif d'un parcours, par exemple. Absent : n'importe lesquelles.
    pub prompt: Option<String>,
    pub steps: Vec<Step>,
    /// À la place de `steps` : un cours, une notion par tour.
    pub teaching: Option<Teaching>,
    /// La taille de la session après ce tour, en jetons. Absente : d'après ce qui s'y est dit.
    pub context: Option<u64>,
    /// Ce que coûte ce tour, en dollars.
    pub cost: Option<f64>,
    /// À la place de tout : ces lignes, telles quelles. Une version de Claude Code qu'on n'a pas encore vue.
    pub raw: Vec<Value>,
    /// Des outils annoncés en plus de ceux du serveur MCP.
    pub extra_tools: Vec<String>,
    /// Son serveur MCP ne répond pas.
    pub mcp_failed: bool,
}

/// Une chose que fait le tuteur pendant un tour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// Un message, écrit au fil de l'eau ; ou la fin de celui que `Begin` a commencé.
    Say(String),
    /// Le début d'un message : rien ne dit encore qu'il est fini.
    Begin(String),
    /// Un message arrivé d'un bloc : il remplace ce que `Begin` a commencé, dont il n'est pas la suite.
    Whole(String),
    /// La liaison a coupé : Claude Code oublie ce qui s'écrivait, et refait sa demande depuis le début.
    Again,
    /// Un outil de son serveur MCP.
    Call {
        tool: String,
        input: Value,
    },
    /// Rien, pendant tant de millisecondes.
    Wait(u64),
    /// Rien, jusqu'à ce que ce fichier existe : l'essai décide quand.
    WaitFor(PathBuf),

    // Ce qui suit met fin au tour.
    /// Le processus meurt sans `result`, avec ces mots sur sa sortie d'erreur.
    Crash(String),
    /// L'API de Claude répond par une erreur : `400`, `529`…
    ApiError {
        status: u16,
        text: String,
    },
    /// Claude ne veut pas répondre à ce que contient la session.
    Declined,
    /// Le compte n'a plus de quoi répondre jusqu'à cet instant, en secondes Unix.
    UsageLimit {
        resets_at: i64,
    },
    TokenRefused,
}

impl Step {
    pub fn say(text: &str) -> Self {
        Self::Say(text.into())
    }

    pub fn begin(text: &str) -> Self {
        Self::Begin(text.into())
    }

    pub fn crash(why: &str) -> Self {
        Self::Crash(why.into())
    }

    pub fn call(tool: &str, input: Value) -> Self {
        Self::Call { tool: tool.into(), input }
    }

    /// Il enregistre une notion qu'elle connaît sans qu'il l'ait expliquée ici. Les autres se déclarent dans son message, par
    /// `> [!appris]`.
    pub fn create(title: &str, explanation: &str) -> Self {
        Self::call("creer_notion", json!({ "titre": title, "explication": explanation }))
    }
}

impl Rule {
    pub fn always(steps: impl IntoIterator<Item = Step>) -> Self {
        Self { steps: steps.into_iter().collect(), ..Self::default() }
    }

    /// Pour les messages où il y a ces mots.
    pub fn on(message: &str, steps: impl IntoIterator<Item = Step>) -> Self {
        Self { message: Some(message.into()), ..Self::always(steps) }
    }

    /// Seulement pour les parcours dont les consignes parlent de cela.
    pub fn about(self, prompt: &str) -> Self {
        Self { prompt: Some(prompt.into()), ..self }
    }

    pub fn costing(self, dollars: f64) -> Self {
        Self { cost: Some(dollars), ..self }
    }

    pub fn filling(self, tokens: u64) -> Self {
        Self { context: Some(tokens), ..self }
    }

    pub(super) fn suits(&self, said: &str, prompt: &str) -> bool {
        let holds = |text: &str, part: &Option<String>| part.as_ref().is_none_or(|part| text.contains(part.as_str()));
        holds(&said.to_lowercase(), &self.message.as_ref().map(|part| part.to_lowercase()))
            && holds(prompt, &self.prompt)
    }
}

/// Ce que la personne a écrit, sans ce que l'appli a glissé entre `<appli>` et `</appli>`.
pub fn said(message: &str) -> String {
    let mut said = String::new();
    let mut rest = message;
    while let Some((before, inside)) = rest.split_once("<appli>") {
        said += before;
        rest = inside.split_once("</appli>").map_or("", |(_, after)| after);
    }
    (said + rest).trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_scenario_s_ecrit_a_la_main() {
        let script: Script = serde_json::from_str(
            r#"{ "rules": [{ "message": "panne", "steps": [{ "begin": "Je com" }, { "crash": "boum" }] },
                           { "prompt": "chimie", "steps": [{ "wait": 5 }, "token_refused"], "cost": 0.5 }] }"#,
        )
        .unwrap();
        assert_eq!(script.rules[0], Rule::on("panne", [Step::Begin("Je com".into()), Step::Crash("boum".into())]));
        assert_eq!(script.rules[1], Rule::always([Step::Wait(5), Step::TokenRefused]).about("chimie").costing(0.5));
        assert!(serde_json::from_str::<Script>(r#"{ "regles": [] }"#).is_err());
    }

    #[test]
    fn une_regle_regarde_ce_que_la_personne_a_ecrit() {
        let message = "<appli>\nElle avait écrit « panne ».\n</appli>\n\nJe connais déjà.";
        assert_eq!(said(message), "Je connais déjà.");
        assert_eq!(said("<appli>Commence.</appli>"), "");
        let rule = Rule::on("panne", []);
        assert!(!rule.suits(&said(message), "") && rule.suits("Panne !", ""));
        assert!(!rule.about("chimie").suits("panne", "Les statistiques"));
    }
}
