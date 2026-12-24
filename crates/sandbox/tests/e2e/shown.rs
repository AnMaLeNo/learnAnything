//! Ce qu'une page montre d'un parcours, tenu à jour comme elle le fait (`web/src/lesson/discussion.ts`).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub entries: Vec<Value>,
    /// Le message que le tuteur est en train d'écrire. `None` : il n'écrit rien.
    pub turn: Option<String>,
}

impl Shown {
    /// Ce qu'elle montre après ces évènements.
    pub fn after(events: &[Value]) -> Self {
        let mut shown = Self::default();
        events.iter().for_each(|event| shown.receive(event));
        shown
    }

    pub fn receive(&mut self, event: &Value) {
        let writing = || event["turn"]["text"].as_str().map(Into::into);
        match event["type"].as_str().unwrap() {
            "opened" => {
                if event["follows"] != true {
                    self.entries.clear();
                }
                event["page"]["entries"].as_array().unwrap().iter().for_each(|entry| self.add(entry));
                self.turn = writing();
            }
            "entry" => {
                if event["entry"]["kind"] == "tutor" {
                    self.turn.iter_mut().for_each(String::clear);
                }
                self.add(&event["entry"]);
            }
            "turn" => self.turn = writing(),
            "text" => self.turn.iter_mut().for_each(|turn| *turn += event["text"].as_str().unwrap()),
            "dropped" => self.entries.retain(|entry| entry["id"] != event["entry"]),
            "notion" => {}
            other => panic!("la page ne connaît pas « {other} »"),
        }
    }

    /// Le serveur le promet : jamais deux fois le même, et toujours à la suite.
    fn add(&mut self, entry: &Value) {
        assert!(self.last() < entry["id"].as_i64(), "{entry} après {:?}", self.entries.last());
        self.entries.push(entry.clone());
    }

    /// Le dernier élément qu'elle a : elle le dit quand elle se rebranche.
    pub fn last(&self) -> Option<i64> {
        self.entries.last()?["id"].as_i64()
    }
}
