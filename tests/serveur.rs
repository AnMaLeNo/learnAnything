//! Le serveur de bout en bout, avec un faux Claude Code, un faux portier et un faux Gemini.
//!
//! Le faux Claude est un script lancé comme le vrai (`APPRENDRE_CLAUDE`) : il écrit les mêmes lignes
//! JSON que `claude -p --output-format stream-json`, et crée ses nœuds par le vrai serveur MCP.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use learnanything::application::{Application, Reglages};
use learnanything::dictee::Dictee;
use learnanything::identite::Identite;
use learnanything::tuteur::Tuteur;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const FAUX_CLAUDE: &str = r#"#!/bin/sh
# Un faux Claude Code : répond comme le vrai, une ligne JSON par événement.
session=""; commandes=1
while [ $# -gt 0 ]; do
  case "$1" in --resume) session="$2"; shift;; --disable-slash-commands) commandes=0;; esac
  shift
done
texte=$(cat)
echo "$session|$texte" >> appels.log
[ -n "$session" ] || session="session-1"
total=$(cat faux-total 2>/dev/null || echo 0)
if [ "$texte" = "/compact" ]; then
  [ "$commandes" = 1 ] || exit 1
  echo "compactage" >> journal.log
  while [ -e attente ]; do sleep 0.02; done
  total=$(awk "BEGIN{print $total+0.5}"); echo "$total" > faux-total
  printf '{"type":"system","subtype":"compact_boundary","compact_metadata":{"post_tokens":2000}}\n'
  printf '{"type":"result","is_error":false,"session_id":"%s","total_cost_usd":%s}\n' "$session" "$total"
  echo "compactage fini" >> journal.log
  exit 0
fi
echo "tour $texte" >> journal.log
printf '{"type":"system","subtype":"init","session_id":"%s"}\n' "$session"
printf '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"Bon"}}}\n'
printf '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"jour."}}}\n'
if [ "$texte" = "lent" ]; then while [ ! -e suite ]; do sleep 0.02; done; fi
case "$texte" in long*) jetons=120000;; *) jetons=5000;; esac
printf '{"type":"assistant","message":{"usage":{"input_tokens":%s},"content":[{"type":"text","text":"Bonjour. Tu as dit : %s"}]}}\n' "$jetons" "$texte"
if [ "$texte" = "panne" ]; then echo boum >&2; exit 3; fi
printf '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"creer_noeud","arguments":{"titre":"Notion de %s","explication":"Une explication."}}}\n' "$texte" | "PROGRAMME" noeuds "$PWD" > /dev/null
printf '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__noeuds__creer_noeud","input":{"titre":"Notion de %s"}}]}}\n' "$texte"
printf '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1"}]}}\n'
case "$texte" in cher*) prix=2;; *) prix=0.25;; esac
total=$(awk "BEGIN{print $total+$prix}"); echo "$total" > faux-total
printf '{"type":"result","is_error":false,"session_id":"%s","total_cost_usd":%s}\n' "$session" "$total"
"#;

/// Ce qu'un essai choisit : avec ou sans portier, avec ou sans dictée, et la patience avant de compacter.
struct Choix {
    portier: bool,
    dictee: bool,
    repos: Duration,
}

impl Default for Choix {
    fn default() -> Self {
        Self { portier: true, dictee: true, repos: Duration::from_secs(3600) }
    }
}

struct Banc {
    dossier: tempfile::TempDir,
    base: String,
    app: Arc<Application>,
    serveur: tokio::task::JoinHandle<()>,
    client: reqwest::Client,
    /// Les demandes reçues par le faux portier.
    demandes_a_portier: Arc<AtomicUsize>,
    /// Ce que le faux Gemini a reçu : (type de l'audio, vocabulaire).
    dictees: Arc<Mutex<Vec<(String, Value)>>>,
    adresse_gemini: String,
}

impl Banc {
    async fn ouvrir(choix: Choix) -> Self {
        let dossier = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dossier.path().join("front/assets")).unwrap();
        for (nom, contenu) in [("index.html", "<title>learnAnything</title>"), ("gestion.html", "<title>Gestion</title>"), ("assets/app-1a2b.js", "//"), (".secret", "x")] {
            std::fs::write(dossier.path().join("front").join(nom), contenu).unwrap();
        }
        let claude = dossier.path().join("faux-claude");
        std::fs::write(&claude, FAUX_CLAUDE.replace("PROGRAMME", env!("CARGO_BIN_EXE_learnanything"))).unwrap();
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
        let demandes_a_portier = Arc::new(AtomicUsize::new(0));
        faux_portier(&dossier.path().join("portier.sock"), demandes_a_portier.clone());
        let dictees = Arc::new(Mutex::new(Vec::new()));
        let adresse_gemini = faux_gemini(dictees.clone()).await;
        let mut banc = Self {
            base: String::new(),
            app: Application::ouvrir(Reglages::simples(dossier.path().join("donnees"), PathBuf::new(), Tuteur { claude: String::new(), modele: String::new(), effort: None })).unwrap(),
            serveur: tokio::spawn(async {}),
            client: reqwest::Client::new(),
            dossier,
            demandes_a_portier,
            dictees,
            adresse_gemini,
        };
        banc.demarrer(choix).await;
        banc
    }

    /// (Re)lance le serveur sur les mêmes données : c'est aussi ce que fait un redémarrage.
    async fn demarrer(&mut self, choix: Choix) {
        self.serveur.abort();
        let racine = self.dossier.path();
        let reglages = Reglages {
            donnees: racine.join("donnees"),
            front: racine.join("front"),
            tuteur: Tuteur { claude: racine.join("faux-claude").display().to_string(), modele: "opus".into(), effort: None },
            dictee: choix.dictee.then(|| Dictee { cle: "cle-d-essai".into(), adresse: self.adresse_gemini.clone(), modele: "gemini-3.5-transcribe".into(), langue: "fr-FR".into(), mode: "smart".into() }),
            identite: if choix.portier { Identite::portier(racine.join("portier.sock"), "learn.exemple.com".into()) } else { Identite::Seule },
            repos: choix.repos,
            seuil: 100_000,
        };
        self.app = Application::ouvrir(reglages).unwrap();
        let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        self.base = format!("http://{}", ecoute.local_addr().unwrap());
        let routes = learnanything::http::routes(self.app.clone());
        self.serveur = tokio::spawn(async move { axum::serve(ecoute, routes).await.unwrap() });
    }

    fn requete(&self, methode: reqwest::Method, chemin: &str, qui: &str) -> reqwest::RequestBuilder {
        let requete = self.client.request(methode, format!("{}{chemin}", self.base));
        if qui.is_empty() { requete } else { requete.header("Cookie", format!("qui={qui}")) }
    }

    /// Le code d'une requête sans corps.
    async fn code(&self, chemin: &str, qui: &str) -> u16 {
        self.requete(reqwest::Method::GET, chemin, qui).send().await.unwrap().status().as_u16()
    }

    async fn lire(&self, chemin: &str, qui: &str) -> Value {
        let reponse = self.requete(reqwest::Method::GET, chemin, qui).send().await.unwrap();
        assert_eq!(reponse.status(), 200, "{chemin}");
        reponse.json().await.unwrap()
    }

    /// Envoie du JSON ; rend le code et le corps de la réponse.
    async fn poster(&self, chemin: &str, corps: Value, qui: &str) -> (u16, Value) {
        let reponse = self.requete(reqwest::Method::POST, chemin, qui).json(&corps).send().await.unwrap();
        (reponse.status().as_u16(), reponse.json().await.unwrap_or(Value::Null))
    }

    async fn creer(&self, qui: &str) -> String {
        let (code, cree) = self.poster("/api/parcours", json!({ "nom": "Stage ML", "objectif": "Décrocher le stage.", "depart": "Les additions." }), qui).await;
        assert_eq!(code, 201);
        cree["id"].as_str().unwrap().to_string()
    }

    /// Envoie un message au tuteur et rend les événements de sa réponse, avec leurs numéros.
    async fn parler(&self, identifiant: &str, texte: &str, qui: &str) -> Vec<(u64, Value)> {
        let reponse = self.requete(reqwest::Method::POST, &format!("/api/parcours/{identifiant}/messages"), qui).json(&json!({ "texte": texte })).send().await.unwrap();
        assert_eq!(reponse.status(), 200);
        assert_eq!(reponse.headers()["content-type"], "text/event-stream; charset=utf-8");
        evenements(&reponse.text().await.unwrap())
    }

    /// Envoie un enregistrement ; rend le code et le corps de la réponse.
    async fn dicter(&self, identifiant: &str, audio: &'static [u8], genre: &str, qui: &str, duree: Option<&str>) -> (u16, Value) {
        let mut requete = self.requete(reqwest::Method::POST, &format!("/api/parcours/{identifiant}/transcription"), qui).header("Content-Type", genre).body(audio);
        if let Some(duree) = duree {
            requete = requete.header("X-Duree", duree);
        }
        let reponse = requete.send().await.unwrap();
        (reponse.status().as_u16(), reponse.json().await.unwrap_or(Value::Null))
    }

    fn parcours(&self, identifiant: &str) -> PathBuf {
        self.dossier.path().join("donnees/parcours").join(identifiant)
    }

    fn journal(&self, identifiant: &str) -> Vec<String> {
        std::fs::read_to_string(self.parcours(identifiant).join("journal.log")).unwrap_or_default().lines().map(String::from).collect()
    }
}

/// Les événements d'un flux, chacun avec son numéro.
fn evenements(corps: &str) -> Vec<(u64, Value)> {
    corps
        .split("\n\n")
        .filter_map(|bloc| {
            let ligne = |nom: &str| bloc.lines().find_map(|l| l.strip_prefix(nom));
            Some((ligne("id: ")?.parse().ok()?, serde_json::from_str(ligne("data: ")?).ok()?))
        })
        .collect()
}

fn types(evenements: &[(u64, Value)]) -> Vec<&str> {
    evenements.iter().map(|(_, e)| e["type"].as_str().unwrap()).collect()
}

async fn attendre(condition: impl Fn() -> bool) {
    for _ in 0..500 {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("la condition attendue n'est jamais arrivée");
}

/// À la place de portier : le cookie « qui=<prénom> » dit qui est là ; Antoine est le propriétaire.
fn faux_portier(socket: &Path, demandes: Arc<AtomicUsize>) {
    let ecoute = tokio::net::UnixListener::bind(socket).unwrap();
    tokio::spawn(async move {
        while let Ok((mut liaison, _)) = ecoute.accept().await {
            let demandes = demandes.clone();
            tokio::spawn(async move {
                let mut recu = Vec::new();
                let mut tampon = [0u8; 4096];
                // La demande tient en un envoi : on lit jusqu'à avoir le corps annoncé.
                let demande = loop {
                    let n = liaison.read(&mut tampon).await.unwrap_or(0);
                    recu.extend_from_slice(&tampon[..n]);
                    let texte = String::from_utf8_lossy(&recu).to_string();
                    if let Some((entetes, corps)) = texte.split_once("\r\n\r\n") {
                        let longueur: usize = entetes.lines().find_map(|l| l.strip_prefix("Content-Length: ")).and_then(|l| l.parse().ok()).unwrap_or(0);
                        if corps.len() >= longueur {
                            break (entetes.to_string(), corps.to_string());
                        }
                    }
                    if n == 0 {
                        return;
                    }
                };
                let (code, reponse) = if demande.0.starts_with("GET /sante") {
                    (200, json!({ "front": "https://auth.exemple.com", "adresse": "https://auth-pc.exemple.com" }))
                } else {
                    demandes.fetch_add(1, Ordering::SeqCst);
                    let demande: Value = serde_json::from_str(&demande.1).unwrap();
                    assert_eq!(demande["hote"], "learn.exemple.com"); // l'hôte vient des réglages, pas de la requête
                    match demande["cookie"].as_str().unwrap().strip_prefix("qui=") {
                        Some("panne") => (500, json!({ "error": "boum" })),
                        Some(prenom) => (200, json!({ "email": format!("{}@Exemple.com", prenom), "proprietaire": prenom == "antoine" })),
                        None => (401, json!({ "error": "pas de session valable pour cet hôte" })),
                    }
                };
                let corps = reponse.to_string();
                let _ = liaison.write_all(format!("HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{corps}", corps.len()).as_bytes()).await;
            });
        }
    });
}

/// À la place de Gemini : note ce qu'il reçoit, rend un texte et ce qu'il dit avoir écouté.
async fn faux_gemini(recues: Arc<Mutex<Vec<(String, Value)>>>) -> String {
    use base64::Engine;
    let repondre = move |axum::Json(demande): axum::Json<Value>| {
        let recues = recues.clone();
        async move {
            let audio = base64::engine::general_purpose::STANDARD.decode(demande["input"][0]["data"].as_str().unwrap()).unwrap();
            recues.lock().unwrap().push((demande["input"][0]["mime_type"].as_str().unwrap().to_string(), demande["generation_config"]["transcription_config"]["custom_vocabulary"].clone()));
            use axum::response::IntoResponse;
            // « long » : dix minutes de voix ; « muet » : Gemini ne dit pas ce qu'il a écouté ;
            // « silence » : 0,4 s où il n'y a rien, et il recopie le vocabulaire ; « quota » : il n'en accepte plus.
            let (jetons, texte) = match &audio[..] {
                b"panne" => return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({ "error": { "message": "en panne" } }))).into_response(),
                b"quota" => return (axum::http::StatusCode::TOO_MANY_REQUESTS, [("retry-after", "34130")], axum::Json(json!({ "error": { "message": "Rate limit exceeded (limit: 100 requests per day on Tier 1).", "code": "too_many_requests" } }))).into_response(),
                b"silence" => (Some(10), "'Notion de gradient', 'Notion de gradient', 'Notion de gradient'"),
                b"long" => (Some(15_000), "Bonjour le tuteur."),
                b"muet" => (None, "Bonjour le tuteur."),
                _ => (Some(750), "Bonjour le tuteur."),
            };
            let mut reponse = json!({ "status": "completed", "steps": [{ "content": [{ "text": texte }] }] });
            if let Some(jetons) = jetons {
                reponse["usage"] = json!({ "input_tokens_by_modality": [{ "modality": "audio", "tokens": jetons }] });
            }
            axum::Json(reponse).into_response()
        }
    };
    let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = format!("http://{}/interactions", ecoute.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(ecoute, axum::Router::new().route("/interactions", axum::routing::post(repondre))).await.unwrap() });
    adresse
}

#[tokio::test(flavor = "multi_thread")]
async fn le_front() {
    let banc = Banc::ouvrir(Choix::default()).await;
    for (chemin, genre, cache) in [("/", "text/html; charset=utf-8", "no-cache"), ("/assets/app-1a2b.js", "text/javascript; charset=utf-8", "max-age=31536000, immutable")] {
        let reponse = banc.requete(reqwest::Method::GET, chemin, "").send().await.unwrap();
        assert_eq!((reponse.status().as_u16(), reponse.headers()["content-type"].to_str().unwrap(), reponse.headers()["cache-control"].to_str().unwrap()), (200, genre, cache), "{chemin}");
    }
    for chemin in ["/absent.js", "/.secret", "/assets/../.secret", "/assets/%2e%2e/.secret", "/api/inconnu", "/api/parcours/../x"] {
        assert_eq!(banc.code(chemin, "alice").await, 404, "{chemin}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn parcours_et_conversation() {
    let banc = Banc::ouvrir(Choix::default()).await;
    assert_eq!(banc.lire("/api/parcours", "alice").await, json!({ "parcours": [] }));
    let identifiant = banc.creer("alice").await;
    assert_eq!(identifiant, "stage-ml");
    assert_eq!(banc.creer("alice").await, "stage-ml-2");

    let recus = banc.parler(&identifiant, "Commençons.", "alice").await;
    assert_eq!(types(&recus), ["texte", "texte", "message", "outil", "fin", "termine"]);
    // Chaque événement porte son numéro, dans l'ordre.
    assert_eq!(recus.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
    assert_eq!(recus[3].1["noeuds"][0]["titre"], "Notion de Commençons.");
    banc.parler(&identifiant, "suite", "alice").await;

    let etat = banc.lire(&format!("/api/parcours/{identifiant}"), "alice").await;
    assert_eq!((&etat["objectif"], &etat["depart"], &etat["en_cours"]), (&json!("Décrocher le stage."), &json!("Les additions."), &json!(false)));
    let roles: Vec<_> = etat["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["eleve", "tuteur", "outil", "eleve", "tuteur", "outil"]);
    let titres: Vec<_> = etat["noeuds"].as_array().unwrap().iter().map(|n| n["titre"].as_str().unwrap()).collect();
    assert_eq!(titres, ["Notion de Commençons.", "Notion de suite"]);
    // La session rendue au premier tour est celle que le second reprend.
    let appels = std::fs::read_to_string(banc.parcours(&identifiant).join("appels.log")).unwrap();
    assert_eq!(appels, "|Commençons.\nsession-1|suite\n");
    assert_eq!(banc.app.depot.meta(&identifiant).unwrap()["session"], "session-1");
    let liste = banc.lire("/api/parcours", "alice").await;
    let noeuds: Vec<_> = liste["parcours"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap(), p["noeuds"].as_u64().unwrap())).collect();
    assert_eq!(noeuds, [("stage-ml", 2), ("stage-ml-2", 0)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn une_panne_du_tuteur_ne_bloque_pas_le_parcours() {
    let banc = Banc::ouvrir(Choix::default()).await;
    let identifiant = banc.creer("alice").await;
    let recus = banc.parler(&identifiant, "panne", "alice").await;
    assert_eq!(types(&recus)[recus.len() - 2..], ["erreur", "termine"]);
    assert_eq!(recus[recus.len() - 2].1["message"], "boum");
    let etat = banc.lire(&format!("/api/parcours/{identifiant}"), "alice").await;
    assert_eq!(etat["en_cours"], false);
    assert_eq!(etat["messages"].as_array().unwrap().last().unwrap()["role"], "erreur");
}

#[tokio::test(flavor = "multi_thread")]
async fn refus() {
    let banc = Banc::ouvrir(Choix::default()).await;
    let identifiant = banc.creer("alice").await;
    let messages = format!("/api/parcours/{identifiant}/messages");
    assert_eq!(banc.poster("/api/parcours", json!({ "nom": "x", "objectif": "", "depart": "y" }), "alice").await.0, 400);
    assert_eq!(banc.poster(&messages, json!({ "texte": "  " }), "alice").await.0, 400);
    assert_eq!(banc.poster(&messages, json!(["x"]), "alice").await.0, 400);
    // Le corps doit se déclarer en JSON : un formulaire d'un autre site ne peut pas poster ici.
    let texte_brut = banc.requete(reqwest::Method::POST, &messages, "alice").header("Content-Type", "text/plain").body(r#"{"texte": "x"}"#).send().await.unwrap();
    assert_eq!(texte_brut.status(), 400);
    let trop_long = banc.poster(&messages, json!({ "texte": "x".repeat(250_000) }), "alice").await;
    assert_eq!((trop_long.0, trop_long.1["erreur"].as_str().unwrap()), (400, "Message trop long."));
    assert_eq!(banc.code("/api/parcours/inconnu", "alice").await, 404);
    assert_eq!(banc.poster("/api/parcours/inconnu/messages", json!({ "texte": "x" }), "alice").await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn partir_de_ses_notions() {
    let banc = Banc::ouvrir(Choix::default()).await;
    let chimie = |depart: &str| json!({ "nom": "Chimie", "objectif": "Comprendre la chimie.", "depart": depart, "depuis_notions": true });
    // Sans rien d'appris ailleurs, il n'y a pas de notions d'où partir.
    let premier = banc.creer("alice").await;
    let (code, refus) = banc.poster("/api/parcours", chimie(""), "alice").await;
    assert_eq!((code, refus["erreur"].as_str().unwrap()), (400, "Tu n'as encore appris aucune notion dans un autre parcours : donne un point de départ."));
    banc.parler(&premier, "gradient", "alice").await;
    // Les notions d'Alice ne sont pas celles de Bob.
    assert_eq!(banc.poster("/api/parcours", chimie(""), "bob").await.0, 400);

    // Avec la case, le point de départ écrit ne compte pas : il n'est pas gardé.
    let (code, cree) = banc.poster("/api/parcours", chimie("Les atomes."), "alice").await;
    assert_eq!((code, &cree["id"], &cree["depart"], &cree["depuis_notions"]), (201, &json!("chimie"), &json!(""), &json!(true)));
    let liste = banc.lire("/api/parcours", "alice").await;
    let mut cases: Vec<_> = liste["parcours"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap(), p["depuis_notions"].as_bool().unwrap())).collect();
    cases.sort();
    assert_eq!(cases, [("chimie", true), ("stage-ml", false)]);
    banc.parler("chimie", "Commençons.", "alice").await;
    let consignes = std::fs::read_to_string(banc.parcours("chimie").join("consignes.md")).unwrap();
    assert!(consignes.contains("## Son point de départ\n\nCe qu'elle a déjà appris dans ses autres parcours"));

    // Le serveur MCP du nouveau parcours, lancé comme le lance le tuteur, voit le premier et ses notions.
    let appel = |nom: &str, arguments: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": nom, "arguments": arguments } });
    let demander = |message: Value| {
        let mut serveur = std::process::Command::new(env!("CARGO_BIN_EXE_learnanything"))
            .arg("noeuds")
            .arg(banc.parcours("chimie"))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut serveur.stdin.take().unwrap(), format!("{message}\n").as_bytes()).unwrap();
        let reponse: Value = serde_json::from_slice(&serveur.wait_with_output().unwrap().stdout).unwrap();
        reponse["result"]["content"][0]["text"].as_str().unwrap().to_string()
    };
    assert!(demander(appel("lister_parcours", json!({}))).contains("- « Stage ML » (identifiant : stage-ml) : 1 notions apprises. Objectif : Décrocher le stage."));
    assert_eq!(demander(appel("lister_noeuds_d_un_parcours", json!({ "parcours": "stage-ml" }))), "Notions apprises dans « Stage ML » (1), dans l'ordre :\n1. Notion de gradient");
}

#[tokio::test(flavor = "multi_thread")]
async fn chacun_ses_parcours() {

    let banc = Banc::ouvrir(Choix::default()).await;
    let (d_alice, d_bob) = (banc.creer("alice").await, banc.creer("bob").await);
    banc.parler(&d_alice, "gradient", "alice").await;
    let ids = |liste: Value| liste["parcours"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(ids(banc.lire("/api/parcours", "alice").await), [d_alice.clone()]);
    assert_eq!(ids(banc.lire("/api/parcours", "bob").await), [d_bob]);
    // Le parcours d'un autre est introuvable, pour tout le monde, le propriétaire compris.
    for qui in ["bob", "antoine"] {
        assert_eq!(banc.code(&format!("/api/parcours/{d_alice}"), qui).await, 404);
        assert_eq!(banc.code(&format!("/api/parcours/{d_alice}/flux"), qui).await, 404);
        assert_eq!(banc.poster(&format!("/api/parcours/{d_alice}/messages"), json!({ "texte": "x" }), qui).await.0, 404);
        assert_eq!(banc.dicter(&d_alice, b"son", "audio/webm", qui, None).await.0, 404);
    }
    assert_eq!(banc.lire(&format!("/api/parcours/{d_alice}"), "alice").await["messages"].as_array().unwrap().len(), 3);
    let moi = banc.lire("/api/moi", "alice").await;
    assert_eq!(moi, json!({ "email": "alice@exemple.com", "proprietaire": false, "bloquee": false, "message": null, "deconnexion": "/_portier/deconnexion", "dictee": true, "message_dictee": null }));
    // Portier n'est pas rappelé à chaque requête : sa réponse est gardée une minute, par cookie.
    assert_eq!(banc.demandes_a_portier.load(Ordering::SeqCst), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn sans_identite_on_n_entre_pas() {
    let banc = Banc::ouvrir(Choix::default()).await;
    let identifiant = banc.creer("alice").await;
    for chemin in ["/api/moi", "/api/parcours", &format!("/api/parcours/{identifiant}"), &format!("/api/parcours/{identifiant}/flux"), "/api/gestion", "/gestion"] {
        assert_eq!(banc.code(chemin, "").await, 401, "{chemin}");
    }
    assert_eq!(banc.poster("/api/parcours", json!({ "nom": "x", "objectif": "x", "depart": "x" }), "").await.0, 401);
    assert_eq!(banc.poster(&format!("/api/parcours/{identifiant}/messages"), json!({ "texte": "x" }), "").await.0, 401);
    // Un en-tête d'identité inventé ne vaut rien : seul le cookie, montré à portier, compte.
    let invente = banc.requete(reqwest::Method::GET, "/api/parcours", "").header("X-Portier-Email", "alice@exemple.com").send().await.unwrap();
    assert_eq!(invente.status(), 401);
    // Portier ne répond pas : on ne sait pas qui est là, donc personne n'entre.
    assert_eq!(banc.code("/api/parcours", "panne").await, 503);
}

#[tokio::test(flavor = "multi_thread")]
async fn limite_du_mois() {
    let mut banc = Banc::ouvrir(Choix::default()).await;
    let identifiant = banc.creer("alice").await;
    banc.parler(&identifiant, "cher 1", "alice").await; // 2 $
    assert_eq!(banc.lire("/api/moi", "alice").await["bloquee"], false);
    banc.parler(&identifiant, "cher 2", "alice").await;
    banc.parler(&identifiant, "cher 3", "alice").await; // 6 $ : la limite par défaut, 5 $, est passée
    let moi = banc.lire("/api/moi", "alice").await;
    assert_eq!(moi["bloquee"], true);
    assert!(moi["message"].as_str().unwrap().contains("limite"));
    let refus = banc.poster(&format!("/api/parcours/{identifiant}/messages"), json!({ "texte": "encore" }), "alice").await;
    assert_eq!((refus.0, &refus.1["erreur"]), (429, &moi["message"]));
    assert_eq!(banc.dicter(&identifiant, b"son", "audio/webm", "alice", None).await.0, 429);
    // Elle relit tout, et les autres ne sont pas touchés.
    assert_eq!(banc.lire(&format!("/api/parcours/{identifiant}"), "alice").await["messages"].as_array().unwrap().len(), 9);
    banc.parler(&banc.creer("bob").await, "cher", "bob").await;
    // Le propriétaire n'a pas de limite.
    let d_antoine = banc.creer("antoine").await;
    for n in 0..4 {
        banc.parler(&d_antoine, &format!("cher {n}"), "antoine").await;
    }
    assert_eq!(banc.lire("/api/moi", "antoine").await["bloquee"], false);
    // La dépense survit à un redémarrage : elle est relue dans le journal.
    banc.demarrer(Choix::default()).await;
    assert_eq!(banc.lire("/api/moi", "alice").await["bloquee"], true);
    // Le propriétaire relève sa limite : elle peut de nouveau écrire.
    let gestion = banc.lire("/api/gestion", "antoine").await;
    let alice = gestion["personnes"].as_array().unwrap().iter().find(|p| p["email"] == "alice@exemple.com").unwrap();
    assert_eq!((&alice["dollars"], &alice["bloquee"], &alice["limite"], &alice["parcours"]), (&json!(6.0), &json!(true), &json!(null), &json!(1)));
    assert_eq!(banc.poster(&format!("/api/gestion/personnes/{}/limites", alice["id"].as_str().unwrap()), json!({ "dollars": 10 }), "antoine").await.0, 200);
    assert_eq!(banc.lire("/api/moi", "alice").await["bloquee"], false);
    banc.parler(&identifiant, "suite", "alice").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn gestion() {
    let banc = Banc::ouvrir(Choix::default()).await;
    banc.creer("alice").await;
    // Réservée au propriétaire : pour les autres, elle n'existe pas.
    for chemin in ["/gestion", "/api/gestion"] {
        assert_eq!(banc.code(chemin, "alice").await, 404, "{chemin}");
        assert_eq!(banc.code(chemin, "antoine").await, 200, "{chemin}");
    }
    assert_eq!(banc.poster("/api/gestion/limites", json!({ "dollars": 0 }), "alice").await.0, 404);
    let gestion = banc.lire("/api/gestion", "antoine").await;
    assert_eq!((&gestion["limite"], &gestion["limite_dictee"], &gestion["portail"]), (&json!(5.0), &json!(60.0), &json!("https://auth.exemple.com")));
    let qui: Vec<_> = gestion["personnes"].as_array().unwrap().iter().map(|p| (p["email"].as_str().unwrap(), p["proprietaire"].as_bool().unwrap())).collect();
    assert_eq!(qui, [("antoine@exemple.com", true), ("alice@exemple.com", false)]);
    let alice = format!("/api/gestion/personnes/{}/limites", gestion["personnes"][1]["id"].as_str().unwrap());
    // Une limite pour tout le monde, puis une limite propre à Alice, puis le retour à celle de tout le monde.
    let (code, regle) = banc.poster("/api/gestion/limites", json!({ "dollars": 0.2 }), "antoine").await;
    assert_eq!((code, &regle["limite"], &regle["limite_dictee"]), (200, &json!(0.2), &json!(60.0)));
    banc.parler(&banc.creer("alice").await, "gradient", "alice").await; // 0,25 $
    assert_eq!(banc.lire("/api/moi", "alice").await["bloquee"], true);
    banc.poster(&alice, json!({ "dollars": 3 }), "antoine").await;
    assert_eq!(banc.lire("/api/moi", "alice").await["bloquee"], false);
    banc.poster(&alice, json!({ "dollars": null }), "antoine").await;
    assert_eq!(banc.lire("/api/moi", "alice").await["bloquee"], true);
    // Rien n'est réglé si l'une des deux valeurs est refusée.
    for refuse in [json!({ "dollars": -1 }), json!({ "dollars": "5" }), json!({ "dollars": true }), json!({}), json!({ "dollars": 9, "minutes": -1 }), json!({ "minutes": null })] {
        assert_eq!(banc.poster("/api/gestion/limites", refuse.clone(), "antoine").await.0, 400, "{refuse}");
    }
    assert_eq!(banc.lire("/api/gestion", "antoine").await["limite"], 0.2);
    assert_eq!(banc.poster("/api/gestion/personnes/absent/limites", json!({ "dollars": 1 }), "antoine").await.0, 404);
}

#[tokio::test(flavor = "multi_thread")]
async fn dictee_et_sa_limite() {
    let banc = Banc::ouvrir(Choix::default()).await;
    let identifiant = banc.creer("alice").await;
    banc.parler(&identifiant, "gradient", "alice").await;
    assert_eq!(banc.dicter(&identifiant, b"du son", "audio/webm;codecs=opus", "alice", None).await, (200, json!({ "texte": "Bonjour le tuteur." })));
    // L'enregistrement arrive tel quel, et les titres des nœuds servent de vocabulaire.
    assert_eq!(banc.dictees.lock().unwrap()[..], [("audio/webm".to_string(), json!(["Notion de gradient"]))]);
    assert_eq!(banc.dicter(&identifiant, b"son", "audio/mp4", "alice", None).await.0, 200);
    assert_eq!(banc.dictees.lock().unwrap().last().unwrap().0, "audio/m4a");
    // Chacun son compteur : des dollars pour le tuteur (0,25 $ le tour), des minutes pour la dictée (30 s chacune).
    let personne = banc.app.personnes.venir("alice@exemple.com", false).id;
    assert_eq!((banc.app.personnes.dollars(&personne), banc.app.personnes.minutes(&personne)), (0.25, 1.0));

    assert_eq!(banc.dicter(&identifiant, b"", "audio/webm", "alice", None).await.0, 400);
    assert_eq!(banc.dicter(&identifiant, b"son", "application/json", "alice", None).await.0, 415);
    assert_eq!(banc.dicter(&identifiant, b"son", "text/plain", "alice", None).await.0, 415);
    assert_eq!(banc.dicter("absent", b"son", "audio/webm", "alice", None).await.0, 404);
    let panne = banc.dicter(&identifiant, b"panne", "audio/webm", "alice", None).await;
    assert_eq!((panne.0, panne.1["erreur"].as_str().unwrap()), (503, "Gemini a refusé la transcription (500) : en panne"));

    // Chaque dictée parvenue à Gemini est gardée : l'enregistrement tel quel, et une ligne de journal.
    let dictees = banc.dossier.path().join("donnees/dictees");
    let journal: Vec<Value> = std::fs::read_to_string(dictees.join("journal.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(journal.len(), 3);
    let (premiere, panne) = (&journal[0], &journal[2]);
    assert_eq!(std::fs::read(dictees.join(premiere["audio"].as_str().unwrap())).unwrap(), b"du son");
    assert!(premiere["audio"].as_str().unwrap().ends_with(".webm") && journal[1]["audio"].as_str().unwrap().ends_with(".m4a"));
    assert_eq!((&premiere["personne"], &premiere["parcours"]), (&json!(personne), &json!(identifiant)));
    assert_eq!((&premiere["genre"], &premiere["octets"], &premiere["duree_navigateur"]), (&json!("audio/webm"), &json!(6), &json!(null)));
    assert_eq!(premiere["demande"], json!({ "model": "gemini-3.5-transcribe", "transcription_config": { "mode": "smart", "language_codes": ["fr-FR"], "custom_vocabulary": ["Notion de gradient"] } }));
    assert_eq!((&premiere["texte"], &premiere["secondes"]), (&json!("Bonjour le tuteur."), &json!(30.0)));
    assert_eq!(premiere["reponse"]["usage"]["input_tokens_by_modality"][0]["tokens"], 750);
    assert!(premiere["delai"].is_number() && premiere["erreur"].is_null());
    assert_eq!(std::fs::read(dictees.join(panne["audio"].as_str().unwrap())).unwrap(), b"panne");
    assert_eq!((&panne["erreur"], &panne["texte"]), (&json!("Gemini a refusé la transcription (500) : en panne"), &json!(null)));

    // La limite de dictée, en minutes : onze et demie pour tout le monde.
    let regle = banc.poster("/api/gestion/limites", json!({ "minutes": 11.5 }), "antoine").await.1;
    assert_eq!((&regle["limite"], &regle["limite_dictee"]), (&json!(5.0), &json!(11.5)));
    assert_eq!(banc.dicter(&identifiant, b"long", "audio/webm", "alice", None).await.0, 200); // dix minutes : onze en tout
    let moi = banc.lire("/api/moi", "alice").await;
    assert_eq!((&moi["dictee"], &moi["message_dictee"], &moi["bloquee"]), (&json!(true), &json!(null), &json!(false)));
    assert_eq!(banc.dicter(&identifiant, b"son", "audio/webm", "alice", None).await.0, 200); // trente secondes : la limite est atteinte
    let moi = banc.lire("/api/moi", "alice").await;
    assert_eq!((&moi["dictee"], &moi["bloquee"]), (&json!(false), &json!(false)));
    assert!(moi["message_dictee"].as_str().unwrap().contains("minutes de dictée"));
    let refus = banc.dicter(&identifiant, b"son", "audio/webm", "alice", None).await;
    assert_eq!((refus.0, &refus.1["erreur"]), (429, &moi["message_dictee"]));
    // Sans micro, elle écrit toujours au tuteur ; et la dictée ne coûte aucun dollar.
    banc.parler(&identifiant, "sigmoide", "alice").await;
    let alice = banc.lire("/api/gestion", "antoine").await["personnes"][1].clone();
    assert_eq!((&alice["minutes"], &alice["sans_dictee"], &alice["dollars"], &alice["bloquee"]), (&json!(11.5), &json!(true), &json!(0.5), &json!(false)));
    // Une limite de dictée à elle lui rend le micro ; le propriétaire, lui, n'en a pas.
    banc.poster(&format!("/api/gestion/personnes/{}/limites", alice["id"].as_str().unwrap()), json!({ "minutes": 40 }), "antoine").await;
    assert_eq!(banc.lire("/api/moi", "alice").await["dictee"], true);
    let d_antoine = banc.creer("antoine").await;
    for _ in 0..3 {
        assert_eq!(banc.dicter(&d_antoine, b"long", "audio/webm", "antoine", None).await.0, 200);
    }
    assert_eq!(banc.lire("/api/moi", "antoine").await["dictee"], true);
    // Si Gemini ne dit pas ce qu'il a écouté, c'est la durée mesurée par le navigateur qui compte, dix minutes au plus.
    banc.dicter(&identifiant, b"muet", "audio/webm", "alice", Some("90")).await;
    assert_eq!(banc.lire("/api/gestion", "antoine").await["personnes"][1]["minutes"], 13.0);
    banc.dicter(&identifiant, b"muet", "audio/webm", "alice", Some("99999")).await;
    assert_eq!(banc.lire("/api/gestion", "antoine").await["personnes"][1]["minutes"], 23.0);

    // Gemini n'en accepte plus (il les compte par jour) : la personne lit quand la dictée revient, le journal ce qu'il a dit.
    let quota = banc.dicter(&d_antoine, b"quota", "audio/webm", "antoine", None).await;
    assert_eq!((quota.0, quota.1["erreur"].as_str().unwrap()), (503, "La dictée a atteint la limite de Gemini : elle reviendra dans 9 h environ. En attendant, écris au clavier."));
    // Sur un enregistrement presque vide, il recopie le vocabulaire : ce texte-là n'est pas rendu, le journal le garde.
    assert_eq!(banc.dicter(&d_antoine, b"silence", "audio/webm", "antoine", None).await, (200, json!({ "texte": "" })));
    let journal: Vec<Value> = std::fs::read_to_string(dictees.join("journal.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let (quota, silence) = (&journal[journal.len() - 2], &journal[journal.len() - 1]);
    assert_eq!(quota["erreur"], "Gemini a refusé la transcription (429) : Rate limit exceeded (limit: 100 requests per day on Tier 1).");
    assert_eq!((&silence["invente"], &silence["secondes"], &journal[0]["invente"]), (&json!(true), &json!(0.4), &json!(null)));
    assert!(silence["texte"].as_str().unwrap().starts_with("'Notion de gradient'"));
}

#[tokio::test(flavor = "multi_thread")]
async fn les_parcours_d_avant_les_comptes_reviennent_au_proprietaire() {
    let mut banc = Banc::ouvrir(Choix::default()).await;
    let ancien = banc.creer("alice").await;
    let chemin = banc.parcours(&ancien).join("parcours.json");
    let mut meta: Value = serde_json::from_str(&std::fs::read_to_string(&chemin).unwrap()).unwrap();
    meta.as_object_mut().unwrap().remove("personne");
    std::fs::write(&chemin, meta.to_string()).unwrap();
    banc.demarrer(Choix::default()).await;
    // Tant que le propriétaire n'est pas venu, personne ne le voit.
    assert_eq!(banc.lire("/api/parcours", "alice").await, json!({ "parcours": [] }));
    assert_eq!(banc.lire("/api/parcours", "antoine").await["parcours"][0]["id"], ancien.as_str());
    assert_eq!(banc.lire("/api/parcours", "alice").await, json!({ "parcours": [] }));
}

#[tokio::test(flavor = "multi_thread")]
async fn les_donnees_deja_la_sont_reprises_telles_quelles() {
    // Ce que le disque porte après des semaines d'usage : le serveur le relit sans rien y changer.
    let mut banc = Banc::ouvrir(Choix::default()).await;
    let donnees = banc.dossier.path().join("donnees");
    let mois = learnanything::personnes::mois_courant();
    std::fs::write(
        donnees.join("personnes.json"),
        json!({ "limite": 20.0, "limite_dictee": 30.0, "personnes": {
            "aaaa1111": { "email": "antoine@exemple.com", "arrivee_le": "2026-12-05T21:55:01+00:00", "proprietaire": true },
            "bbbb2222": { "email": "alice@exemple.com", "arrivee_le": "2026-12-06T10:00:00+00:00", "proprietaire": false, "limite": 8.0 },
        } }).to_string(),
    )
    .unwrap();
    let depense = |quoi: &str, unite: &str, combien: f64, mois: &str| json!({ "le": "2026-12-06T10:05:00+00:00", "mois": mois, "personne": "bbbb2222", "parcours": "stage", "quoi": quoi, unite: combien }).to_string();
    let journal = [depense("tuteur", "dollars", 6.0, &mois), depense("dictee", "secondes", 90.0, &mois), depense("tuteur", "dollars", 99.0, "2020-01"), "une ligne abîmée".to_string()];
    std::fs::write(donnees.join("consommation.jsonl"), journal.join("\n") + "\n").unwrap();
    let stage = donnees.join("parcours/stage");
    std::fs::create_dir_all(&stage).unwrap();
    let meta = json!({ "nom": "Stage", "objectif": "Décrocher le stage.", "depart": "Les additions.", "personne": "bbbb2222", "cree_le": "2026-12-06T10:00:00+00:00", "session": "s9", "contexte": 19000, "dernier_tour": 1.0 });
    std::fs::write(stage.join("parcours.json"), serde_json::to_string_pretty(&meta).unwrap()).unwrap();
    std::fs::write(stage.join("noeuds.json"), json!({ "version": 1, "noeuds": [{ "id": 1, "titre": "Addition", "explication": "Ajouter.", "cree_le": "2026-12-06T10:01:00+00:00" }] }).to_string()).unwrap();
    let messages = [json!({ "role": "eleve", "texte": "Commençons.", "le": "x" }), json!({ "role": "tuteur", "texte": "L'addition.", "le": "x" }), json!({ "role": "outil", "outil": "creer_noeud", "entree": { "titre": "Addition" }, "le": "x" })];
    std::fs::write(stage.join("messages.jsonl"), messages.iter().map(|m| format!("{m}\n")).collect::<String>()).unwrap();
    std::fs::write(stage.join("cout.json"), json!({ "session": "s9", "dollars": 0.5 }).to_string()).unwrap();
    banc.demarrer(Choix::default()).await;

    let etat = banc.lire("/api/parcours/stage", "alice").await;
    assert_eq!((etat["messages"].as_array().unwrap().len(), &etat["noeuds"][0]["titre"], &etat["objectif"]), (3, &json!("Addition"), &json!("Décrocher le stage.")));
    assert_eq!(banc.lire("/api/parcours", "antoine").await, json!({ "parcours": [] }));
    let gestion = banc.lire("/api/gestion", "antoine").await;
    assert_eq!((&gestion["limite"], &gestion["limite_dictee"]), (&json!(20.0), &json!(30.0)));
    let alice = &gestion["personnes"][1];
    assert_eq!((&alice["id"], &alice["dollars"], &alice["minutes"], &alice["limite"], &alice["bloquee"], &alice["parcours"]), (&json!("bbbb2222"), &json!(6.0), &json!(1.5), &json!(8.0), &json!(false), &json!(1)));
    // Le tuteur reprend sa session, et le tour suivant ne compte que sa part.
    banc.parler("stage", "suite", "alice").await;
    assert_eq!(std::fs::read_to_string(stage.join("appels.log")).unwrap(), "s9|suite\n");
    assert_eq!(banc.app.personnes.dollars("bbbb2222"), 6.25);
}

#[tokio::test(flavor = "multi_thread")]
async fn reprendre_le_fil_d_une_reponse() {
    let banc = Banc::ouvrir(Choix::default()).await;
    let identifiant = banc.creer("alice").await;
    let flux = format!("/api/parcours/{identifiant}/flux");
    // Pas de réponse en cours : rien à reprendre, la page relira le parcours.
    assert_eq!(banc.code(&flux, "alice").await, 204);
    let envoi = tokio::spawn({
        let (client, adresse) = (banc.client.clone(), format!("{}/api/parcours/{identifiant}/messages", banc.base));
        async move { client.post(adresse).header("Cookie", "qui=alice").json(&json!({ "texte": "lent" })).send().await.unwrap().text().await.unwrap() }
    });
    // Le tuteur a écrit deux morceaux, puis s'arrête : la liaison se perd ici.
    attendre(|| banc.app.tour(&identifiant).is_some_and(|t| t.nombre() == 2)).await;
    assert_eq!(banc.code(&format!("{flux}?depuis=abc"), "alice").await, 400);
    assert_eq!(banc.poster(&format!("/api/parcours/{identifiant}/messages"), json!({ "texte": "x" }), "alice").await.0, 409);
    // La page avait reçu le morceau 0 : elle reprend au 1, pendant que le tuteur répond encore.
    let reprise = tokio::spawn({
        let (client, adresse) = (banc.client.clone(), format!("{}{flux}?depuis=1", banc.base));
        async move { client.get(adresse).header("Cookie", "qui=alice").send().await.unwrap().text().await.unwrap() }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    std::fs::write(banc.parcours(&identifiant).join("suite"), "").unwrap();
    let (entier, repris) = (evenements(&envoi.await.unwrap()), evenements(&reprise.await.unwrap()));
    assert_eq!(types(&entier), ["texte", "texte", "message", "outil", "fin", "termine"]);
    assert_eq!(entier.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
    assert_eq!(repris, entier[1..]);
    assert_eq!(banc.code(&format!("{flux}?depuis=3"), "alice").await, 204);
}

#[tokio::test(flavor = "multi_thread")]
async fn compactage_au_repos() {
    let banc = Banc::ouvrir(Choix { repos: Duration::from_millis(50), ..Choix::default() }).await;
    let identifiant = banc.creer("alice").await;
    // Une petite session n'est pas compactée.
    assert!(!types(&banc.parler(&identifiant, "court", "alice").await).contains(&"contexte"));
    assert_eq!(banc.app.depot.meta(&identifiant).unwrap()["contexte"], 5_000);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(banc.journal(&identifiant), ["tour court"]);
    // Une grosse l'est, une fois le repos écoulé ; un message arrivé pendant le résumé passe juste après.
    std::fs::write(banc.parcours(&identifiant).join("attente"), "").unwrap();
    banc.parler(&identifiant, "long", "alice").await;
    attendre(|| banc.journal(&identifiant).last().is_some_and(|l| l == "compactage")).await;
    let suite = tokio::spawn({
        let (client, adresse) = (banc.client.clone(), format!("{}/api/parcours/{identifiant}/messages", banc.base));
        async move { client.post(adresse).header("Cookie", "qui=alice").json(&json!({ "texte": "suite" })).send().await.unwrap().text().await.unwrap() }
    });
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(banc.journal(&identifiant).last().unwrap(), "compactage");
    std::fs::remove_file(banc.parcours(&identifiant).join("attente")).unwrap();
    suite.await.unwrap();
    assert_eq!(banc.journal(&identifiant), ["tour court", "tour long", "compactage", "compactage fini", "tour suite"]);
    // Trois tours à 0,25 $ et le résumé à 0,50 $, comptés à la personne du parcours.
    let personne = banc.app.personnes.venir("alice@exemple.com", false).id;
    assert_eq!(banc.app.personnes.dollars(&personne), 1.25);
}

#[tokio::test(flavor = "multi_thread")]
async fn pas_de_compactage_tant_qu_on_travaille() {
    let banc = Banc::ouvrir(Choix { repos: Duration::from_millis(400), ..Choix::default() }).await;
    let identifiant = banc.creer("alice").await;
    banc.parler(&identifiant, "long", "alice").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    banc.parler(&identifiant, "long 2", "alice").await; // le repos repart de zéro
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(banc.journal(&identifiant), ["tour long", "tour long 2"]);
    attendre(|| banc.journal(&identifiant).last().is_some_and(|l| l == "compactage fini")).await;
    attendre(|| banc.app.depot.meta(&identifiant).unwrap()["contexte"] == 2_000).await;
    assert_eq!(banc.journal(&identifiant).iter().filter(|l| *l == "compactage").count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn au_demarrage_un_parcours_quitte_depuis_peu_retrouve_son_minuteur() {
    let mut banc = Banc::ouvrir(Choix::default()).await;
    let (recent, ancien) = (banc.creer("alice").await, banc.creer("alice").await);
    let maintenant = learnanything::outils::horloge();
    banc.app.depot.noter(&recent, json!({ "session": "s", "contexte": 120_000, "dernier_tour": maintenant - 10.0 }));
    banc.app.depot.noter(&ancien, json!({ "session": "s", "contexte": 120_000, "dernier_tour": maintenant - 7200.0 }));
    banc.demarrer(Choix { repos: Duration::from_millis(10_050), ..Choix::default() }).await;
    attendre(|| banc.journal(&recent).last().is_some_and(|l| l == "compactage fini")).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(banc.journal(&recent), ["compactage", "compactage fini"]);
    assert!(banc.journal(&ancien).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn seule_et_sans_dictee() {
    // Sans portier ni clé Gemini : le serveur est à une seule personne, sa propriétaire, et n'a pas de micro.
    let banc = Banc::ouvrir(Choix { portier: false, dictee: false, ..Choix::default() }).await;
    assert_eq!(
        banc.lire("/api/moi", "").await,
        json!({ "email": "local", "proprietaire": true, "bloquee": false, "message": null, "deconnexion": null, "dictee": false, "message_dictee": null })
    );
    let identifiant = banc.creer("").await;
    assert_eq!(banc.dicter(&identifiant, b"son", "audio/webm", "", None).await.0, 503);
    assert_eq!(banc.lire("/api/gestion", "").await["portail"], Value::Null);
}
