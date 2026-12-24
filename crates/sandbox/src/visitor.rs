//! Une personne devant sa page : ce que le navigateur envoie pour elle, et le flux de son parcours, évènement par évènement.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, COOKIE, HeaderMap};
use serde_json::{Value, json};

use crate::portier;

/// Au-delà, ce qu'on attend n'arrivera pas.
pub const PATIENCE: Duration = Duration::from_secs(30);

/// L'adresse du serveur : une autre à chaque fois qu'il redémarre.
#[derive(Clone, Default)]
pub(crate) struct Address(Arc<Mutex<String>>);

impl Address {
    pub fn set(&self, address: String) {
        *self.0.lock().unwrap() = address;
    }

    pub fn get(&self) -> String {
        self.0.lock().unwrap().clone()
    }
}

#[derive(Clone)]
pub struct Visitor {
    http: reqwest::Client,
    address: Address,
    /// Le prénom que porte son cookie ; `None` : personne n'est connecté.
    name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
    pub text: String,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }

    /// Ce qu'on attend d'une demande qui réussit.
    pub fn ok(self) -> Value {
        assert!((200..300).contains(&self.status), "{} {}", self.status, self.text);
        self.json()
    }

    /// Ce qu'on attend d'un refus, dont on rend la phrase.
    pub fn refused(self, status: u16, reason: &str) -> String {
        let refusal = self.json();
        assert_eq!((self.status, &refusal["reason"]), (status, &json!(reason)), "{}", self.text);
        let message = refusal["message"].as_str().unwrap_or_default().to_owned();
        assert!(!message.is_empty(), "un refus se dit : {}", self.text);
        message
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or_default()
    }
}

impl Visitor {
    pub(crate) fn new(address: Address, name: Option<&str>) -> Self {
        // Sans liaison gardée : le serveur redémarre pendant certains essais. Sans certificats : tout est en HTTP, et lire
        // ceux de la machine prendrait vingt millisecondes à chaque fois.
        let http = reqwest::Client::builder().pool_max_idle_per_host(0).tls_certs_only([]).timeout(PATIENCE);
        let http = http.build().unwrap();
        Self { http, address, name: name.map(Into::into) }
    }

    pub fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let request = self.http.request(method, format!("{}{path}", self.address.get()));
        match &self.name {
            Some(name) => request.header(COOKIE, format!("theme=clair; {}={name}", portier::COOKIE)),
            None => request,
        }
    }

    pub async fn send(&self, request: reqwest::RequestBuilder) -> Answer {
        let answer = request.send().await.expect("le serveur répond");
        let (status, headers) = (answer.status().as_u16(), answer.headers().clone());
        Answer { status, headers, text: answer.text().await.unwrap() }
    }

    async fn change(&self, method: Method, path: &str, body: Option<Value>) -> Answer {
        let request = self.request(method, path).header("Sec-Fetch-Site", "same-origin");
        self.send(match body {
            Some(body) => request.json(&body),
            None => request,
        })
        .await
    }

    pub async fn get(&self, path: &str) -> Answer {
        self.send(self.request(Method::GET, path)).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Answer {
        self.change(Method::POST, path, Some(body)).await
    }

    pub async fn put(&self, path: &str, body: Value) -> Answer {
        self.change(Method::PUT, path, Some(body)).await
    }

    pub async fn delete(&self, path: &str) -> Answer {
        self.change(Method::DELETE, path, None).await
    }

    // --- Un parcours --------------------------------------------------------------------------------------------------------------

    pub async fn courses(&self) -> Vec<Value> {
        self.get("/api/courses").await.ok().as_array().unwrap().clone()
    }

    /// Crée un parcours en français, et attend que le tuteur l'ait ouvert. Rend son identifiant.
    pub async fn learns(&self, goal: &str) -> String {
        self.starts(json!({ "goal": goal, "language": "fr" })).await
    }

    /// Pareil, avec toutes les réponses du formulaire.
    pub async fn starts(&self, form: Value) -> String {
        let course = self.post("/api/courses", form).await.ok();
        let id = course["id"].as_str().unwrap().to_owned();
        self.live(&id).await.answered().await;
        id
    }

    /// Envoie un message, sous une clé neuve : le serveur en accuse réception, la suite vient par le flux.
    pub async fn say(&self, course: &str, text: &str) -> Answer {
        static SENT: AtomicU32 = AtomicU32::new(0);
        let key = format!("message-{}", SENT.fetch_add(1, Ordering::Relaxed));
        self.post(&format!("/api/courses/{course}/messages"), json!({ "text": text, "key": key })).await
    }

    /// Envoie un message et attend la fin de la réponse. Rend tout ce qu'une page ouverte a reçu entre-temps.
    pub async fn tells(&self, course: &str, text: &str) -> Vec<Value> {
        let mut page = self.live(course).await;
        page.next().await;
        let answer = self.say(course, text).await;
        assert_eq!(answer.status, 202, "{}", answer.text);
        page.answered().await
    }

    pub async fn retry(&self, course: &str) -> Answer {
        self.post(&format!("/api/courses/{course}/retry"), json!({})).await
    }

    /// Toute la discussion, telle que la montre une page qu'on ouvre.
    pub async fn discussion(&self, course: &str) -> Vec<Value> {
        let opened = self.live(course).await.next().await.unwrap();
        opened["page"]["entries"].as_array().unwrap().clone()
    }

    /// Ouvre la page d'un parcours.
    pub async fn live(&self, course: &str) -> Live {
        self.watch(course, None).await.expect("ce parcours existe")
    }

    /// La rouvre, en disant le dernier élément qu'elle a.
    pub async fn live_after(&self, course: &str, entry: i64) -> Live {
        self.watch(course, Some(entry)).await.expect("ce parcours existe")
    }

    /// Se branche sur un parcours, à la suite de l'élément `after` s'il est donné. `None` : ce parcours n'existe pas.
    pub async fn watch(&self, course: &str, after: Option<i64>) -> Option<Live> {
        let after = after.map(|entry| format!("?after={entry}")).unwrap_or_default();
        // Un flux dure plus que n'importe quelle demande.
        let request = self.request(Method::GET, &format!("/api/courses/{course}/live{after}"));
        let response = request.timeout(Duration::from_secs(3600)).send().await.expect("le serveur répond");
        if response.status() == 404 {
            return None;
        }
        assert_eq!(response.status(), 200, "le flux de {course}");
        assert!(response.headers()[CONTENT_TYPE].to_str().unwrap().starts_with("text/event-stream"));
        Some(Live { response, received: Vec::new() })
    }

    // --- La dictée ----------------------------------------------------------------------------------------------------------------

    /// Envoie une voix. `seconds` : la durée mesurée par la page.
    pub async fn dictate(&self, course: &str, audio: &'static [u8], seconds: Option<f64>) -> Answer {
        let request = self.request(Method::POST, &format!("/api/courses/{course}/dictations"));
        let request = request.header("Sec-Fetch-Site", "same-origin").header(CONTENT_TYPE, "audio/webm;codecs=opus");
        let request = match seconds {
            Some(seconds) => request.header("X-Duration", seconds.to_string()),
            None => request,
        };
        self.send(request.body(audio)).await
    }
}

/// Le flux d'une page qui a un parcours ouvert.
pub struct Live {
    response: reqwest::Response,
    received: Vec<u8>,
}

impl Live {
    /// Le bloc suivant : un évènement, ou `Some(None)` pour un signe de vie. `None` : le serveur a fermé le flux.
    async fn block(&mut self) -> Option<Option<Value>> {
        loop {
            if let Some(end) = self.received.windows(2).position(|pair| pair == b"\n\n") {
                let block: Vec<u8> = self.received.drain(..end + 2).collect();
                let block = String::from_utf8(block).unwrap();
                let data: Vec<&str> = block.lines().filter_map(|line| line.strip_prefix("data:")).collect();
                let read = || serde_json::from_str(&data.join("\n")).unwrap_or_else(|why| panic!("{why} dans {block}"));
                return Some((!data.is_empty()).then(read));
            }
            let chunk = tokio::time::timeout(PATIENCE, self.response.chunk()).await;
            match chunk.expect("le flux ne dit plus rien") {
                Ok(Some(bytes)) => self.received.extend_from_slice(&bytes),
                Ok(None) | Err(_) => return None,
            }
        }
    }

    /// L'évènement suivant ; `None` : le serveur a fermé le flux.
    pub async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(event) = self.block().await? {
                return Some(event);
            }
        }
    }

    /// Attend un signe de vie ; faux si le serveur a fermé le flux.
    pub async fn pulse(&mut self) -> bool {
        loop {
            match self.block().await {
                Some(None) => return true,
                Some(Some(_)) => {}
                None => return false,
            }
        }
    }

    /// Tout ce qui arrive, jusqu'au premier évènement qui convient, compris.
    pub async fn until(&mut self, what: &str, wanted: impl Fn(&Value) -> bool) -> Vec<Value> {
        let mut events = Vec::new();
        loop {
            let Some(event) = self.next().await else {
                panic!("le flux s'est fermé avant « {what} » : {events:#?}")
            };
            let found = wanted(&event);
            events.push(event);
            if found {
                return events;
            }
        }
    }

    /// Tout ce qui arrive jusqu'à ce que le tuteur n'ait plus rien à dire.
    pub async fn answered(&mut self) -> Vec<Value> {
        let over = |event: &Value| match event["type"].as_str() {
            Some("opened" | "turn") => event["turn"].is_null(),
            _ => false,
        };
        self.until("la fin de la réponse", over).await
    }

    /// Tout ce qui arrive jusqu'à ce que le tuteur ait écrit ces mots, dans le message en cours.
    pub async fn hears(&mut self, words: &str) -> Vec<Value> {
        let mut written = String::new();
        let mut events = Vec::new();
        while !written.contains(words) {
            let event = self.next().await.unwrap_or_else(|| panic!("le flux s'est fermé avant « {words} »"));
            match event["type"].as_str() {
                Some("text") => written += event["text"].as_str().unwrap(),
                Some("opened" | "turn") => event["turn"]["text"].as_str().unwrap_or_default().clone_into(&mut written),
                _ => {}
            }
            events.push(event);
        }
        events
    }
}
