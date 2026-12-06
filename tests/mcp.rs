//! Le programme lancé comme le lance Claude Code : `learnanything noeuds <fichier>`, une ligne JSON par message.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn dialogue(fichier: &std::path::Path, messages: &[Value]) -> Vec<Value> {
    let mut serveur = Command::new(env!("CARGO_BIN_EXE_learnanything"))
        .args(["noeuds", &fichier.display().to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let entree: String = messages.iter().map(|m| format!("{m}\n")).collect();
    serveur.stdin.take().unwrap().write_all(format!("{entree}pas du json\n").as_bytes()).unwrap();
    let sortie = serveur.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&sortie.stderr), "");
    String::from_utf8(sortie.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn appel(id: u64, nom: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": nom, "arguments": arguments } })
}

#[test]
fn une_session_mcp() {
    let dossier = tempfile::tempdir().unwrap();
    let reponses = dialogue(
        &dossier.path().join("noeuds.json"),
        &[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            appel(3, "creer_noeud", json!({ "titre": "Addition", "explication": "Ajouter deux nombres." })),
            appel(4, "creer_noeud", json!({ "titre": "addition", "explication": "Encore." })),
            appel(5, "lister_noeuds", json!({ "avec_explications": true })),
            appel(6, "inconnu", json!({})),
            json!({ "jsonrpc": "2.0", "id": 7, "method": "autre/chose" }),
        ],
    );
    // Une notification n'attend pas de réponse ; une ligne illisible reçoit une erreur sans identifiant.
    assert_eq!(reponses.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), [json!(1), json!(2), json!(3), json!(4), json!(5), json!(6), json!(7), Value::Null]);
    assert_eq!(reponses[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(reponses[0]["result"]["serverInfo"]["name"], "noeuds");
    let outils: Vec<_> = reponses[1]["result"]["tools"].as_array().unwrap().iter().map(|o| o["name"].as_str().unwrap()).collect();
    assert_eq!(outils, ["lister_noeuds", "creer_noeud"]);
    assert_eq!(reponses[2]["result"]["isError"], false);
    assert!(reponses[2]["result"]["content"][0]["text"].as_str().unwrap().contains("« Addition » créé (1 notions apprises)"));
    // Un titre déjà pris, à la casse et aux accents près, est refusé : le modèle lit pourquoi.
    assert_eq!(reponses[3]["result"]["isError"], true);
    assert!(reponses[3]["result"]["content"][0]["text"].as_str().unwrap().contains("existe déjà"));
    assert!(reponses[4]["result"]["content"][0]["text"].as_str().unwrap().contains("1. Addition\n\nAjouter deux nombres."));
    assert_eq!(reponses[5]["result"]["isError"], true);
    assert_eq!(reponses[6]["error"]["code"], -32601);
    assert_eq!(reponses[7]["error"]["code"], -32700);
}

#[test]
fn la_consigne_de_resume() {
    let sortie = Command::new(env!("CARGO_BIN_EXE_learnanything")).arg("resume").output().unwrap();
    assert!(String::from_utf8(sortie.stdout).unwrap().contains("Ce résumé remplace le début d'un cours particulier"));
}
