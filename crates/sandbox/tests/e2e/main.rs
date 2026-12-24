//! learnAnything de bout en bout : le vrai serveur, de vraies demandes HTTP, un vrai client MCP. Seuls Claude, portier et
//! Gemini sont des doublures.
//!
//! Chaque essai porte la règle qu'il vérifie : elle vient de `docs/architecture.md` ou de `api.rs`, pas du code.
#![allow(clippy::unwrap_used)]

mod admin;
mod chance;
mod courses;
mod delivery;
mod dictation;
mod elsewhere;
mod entrance;
mod failures;
mod lesson;
mod limits;
mod live;
mod pages;
mod shown;
mod shutdown;
mod summary;

use std::path::Path;
use std::time::Duration;

use learnanything::config::Config;
use sandbox::{Answer, World};
use serde_json::Value;

const FAKE_CLAUDE: &str = env!("CARGO_BIN_EXE_fake-claude");

/// Un monde ordinaire.
async fn world() -> World {
    world_where(|_| {}).await
}

/// Un monde dont cet essai change les réglages.
async fn world_where(settle: impl FnOnce(&mut Config)) -> World {
    World::open(Path::new(FAKE_CLAUDE), settle).await
}

/// Refait cette demande tant que le tuteur est pris ailleurs.
async fn once_free(ask: impl AsyncFn() -> Answer) -> Answer {
    let insist = async {
        loop {
            let answer = ask().await;
            if answer.status != 409 {
                return answer;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), insist).await.expect("le tuteur ne se libère jamais")
}

/// Ce qui s'est dit, en raccourci : `learner : Douze.`, `tutor : ## Addition`, `learned : Addition`. D'un message, la première
/// ligne.
fn told(entries: &[Value]) -> Vec<String> {
    let line = |entry: &Value| {
        let words = entry["text"].as_str().or(entry["title"].as_str()).unwrap_or_default();
        format!("{} : {}", entry["kind"].as_str().unwrap(), words.lines().next().unwrap_or_default())
    };
    entries.iter().map(line).collect()
}

/// Les éléments qu'une page ouverte a reçus un à un.
fn added(events: &[Value]) -> Vec<Value> {
    events.iter().filter(|event| event["type"] == "entry").map(|event| event["entry"].clone()).collect()
}

/// Le texte reçu au fil de l'eau.
fn written(events: &[Value]) -> String {
    events.iter().filter(|event| event["type"] == "text").filter_map(|event| event["text"].as_str()).collect()
}

/// L'instant présent, tel que l'API le donne.
fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
