//! Le programme lancé comme le lance Claude Code : `learnanything noeuds <dossier du parcours>`, une ligne JSON par message.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

fn dialogue(parcours: &std::path::Path, messages: &[Value]) -> Vec<Value> {
    let mut serveur = Command::new(env!("CARGO_BIN_EXE_learnanything"))
        .args(["noeuds", &parcours.display().to_string()])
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
        &dossier.path().join("seul"),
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
    assert_eq!(outils, ["lister_noeuds", "creer_noeud", "lister_parcours", "lister_noeuds_d_un_parcours"]);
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

/// Pose un parcours sur le disque, avec ses nœuds.
fn poser(racine: &std::path::Path, identifiant: &str, nom: &str, personne: Option<&str>, noeuds: &[(&str, &str)]) {
    let dossier = racine.join(identifiant);
    std::fs::create_dir_all(&dossier).unwrap();
    let meta = json!({ "nom": nom, "objectif": format!("Objectif de {nom}. {}", "Très long. ".repeat(40)), "depart": "Zéro.", "personne": personne, "cree_le": identifiant });
    std::fs::write(dossier.join("parcours.json"), meta.to_string()).unwrap();
    let noeuds: Vec<Value> = noeuds.iter().enumerate().map(|(i, (titre, explication))| json!({ "id": i + 1, "titre": titre, "explication": explication })).collect();
    if !noeuds.is_empty() {
        std::fs::write(dossier.join("noeuds.json"), json!({ "version": 1, "noeuds": noeuds }).to_string()).unwrap();
    }
}

#[test]
fn le_tuteur_lit_les_autres_parcours_de_la_personne_et_d_elle_seule() {
    let racine = tempfile::tempdir().unwrap();
    poser(racine.path(), "chimie", "Chimie", Some("p-ana"), &[]);
    poser(racine.path(), "maths", "Maths", Some("p-ana"), &[("Addition", "Ajouter deux nombres."), ("Multiplication", "Additionner plusieurs fois.")]);
    poser(racine.path(), "piano", "Piano", Some("p-ana"), &[]);
    poser(racine.path(), "secret", "Secret", Some("p-bob"), &[("Recette", "Celle de Bob.")]);
    poser(racine.path(), "ancien", "Ancien", None, &[("Vieille notion", "D'avant les comptes.")]);
    let texte = |r: &Value| r["result"]["content"][0]["text"].as_str().unwrap().to_string();

    let reponses = dialogue(
        &racine.path().join("chimie"),
        &[
            appel(1, "lister_parcours", json!({})),
            appel(2, "lister_noeuds_d_un_parcours", json!({ "parcours": "maths" })),
            appel(3, "lister_noeuds_d_un_parcours", json!({ "parcours": "maths", "numeros": [2] })),
            appel(4, "lister_noeuds_d_un_parcours", json!({ "parcours": "piano" })),
            appel(5, "lister_noeuds_d_un_parcours", json!({ "parcours": "secret" })),
            appel(6, "lister_noeuds_d_un_parcours", json!({ "parcours": "ancien" })),
            appel(7, "lister_noeuds_d_un_parcours", json!({ "parcours": "chimie" })),
            appel(8, "lister_noeuds_d_un_parcours", json!({ "parcours": "../maths" })),
            appel(9, "lister_noeuds_d_un_parcours", json!({ "parcours": "maths", "numeros": [5] })),
            appel(10, "creer_noeud", json!({ "titre": "Addition", "explication": "Revue ici." })),
        ],
    );
    // Ses autres parcours, et eux seuls : ni celui-ci, ni ceux de Bob, ni ceux qui ne sont à personne.
    let parcours = texte(&reponses[0]);
    assert!(parcours.starts_with("Ses autres parcours (2) :\n- « Maths » (identifiant : maths) : 2 notions apprises. Objectif : Objectif de Maths."), "{parcours}");
    assert!(parcours.contains("- « Piano » (identifiant : piano) : 0 notions apprises."));
    assert!(parcours.lines().all(|l| l.chars().count() < 400) && parcours.contains("…"));
    assert!(!parcours.contains("Secret") && !parcours.contains("Ancien") && !parcours.contains("Chimie"));
    // Les titres d'abord ; l'explication seulement pour les notions demandées.
    assert_eq!(texte(&reponses[1]), "Notions apprises dans « Maths » (2), dans l'ordre :\n1. Addition\n2. Multiplication");
    assert!(texte(&reponses[2]).contains("2. Multiplication\n\nAdditionner plusieurs fois.") && !texte(&reponses[2]).contains("Ajouter deux nombres"));
    assert!(texte(&reponses[3]).contains("aucune notion dans « Piano »"));
    for refusee in &reponses[4..9] {
        assert_eq!(refusee["result"]["isError"], true, "{refusee}");
    }
    assert!(!reponses[4..8].iter().any(|r| texte(r).contains("Bob") || texte(r).contains("Vieille") || texte(r).contains("Addition")));
    // Une notion apprise ailleurs peut être reprise ici : les titres ne se comparent que dans un parcours.
    assert_eq!(reponses[9]["result"]["isError"], false);
    assert!(std::fs::read_to_string(racine.path().join("maths/noeuds.json")).unwrap().contains("Ajouter deux nombres."));

    // Un parcours qui n'est à personne ne voit rien d'autre, pas même les autres parcours sans personne.
    let seul = dialogue(&racine.path().join("ancien"), &[appel(1, "lister_parcours", json!({}))]);
    assert!(texte(&seul[0]).contains("pas d'autre parcours"));
}

#[test]
fn la_consigne_de_resume() {

    let sortie = Command::new(env!("CARGO_BIN_EXE_learnanything")).arg("resume").output().unwrap();
    assert!(String::from_utf8(sortie.stdout).unwrap().contains("Ce résumé remplace le début d'un cours particulier"));
}
