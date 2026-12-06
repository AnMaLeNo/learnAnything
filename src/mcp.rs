//! Le serveur MCP « noeuds » : le seul outil du tuteur.
//!
//! Claude Code le lance pour chaque tour (`learnanything noeuds <fichier des nœuds>`) et lui parle
//! en JSON-RPC, une ligne par message, sur l'entrée et la sortie standard. Il ne connaît que le
//! fichier des nœuds d'un parcours : le tuteur ne peut rien toucher d'autre.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};

use crate::noeuds::{Refus, creer_noeud, lister_noeuds};

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

fn outils() -> Value {
    json!([
        {
            "name": "lister_noeuds",
            "description": "Rend les titres des notions que la personne a apprises, dans l'ordre. C'est la référence de ce qu'elle sait. Avec avec_explications=true, rend aussi l'explication enregistrée pour chacune, pour reprendre les mêmes mots et la même notation.",
            "inputSchema": {
                "type": "object",
                "properties": { "avec_explications": { "type": "boolean" } },
                "additionalProperties": false
            }
        },
        {
            "name": "creer_noeud",
            "description": "Enregistre une notion que la personne vient d'apprendre. Elle pourra rouvrir ce nœud plus tard pour relire l'explication si elle a oublié la notion.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "titre": {
                        "type": "string",
                        "description": "Le nom court de la notion : « Multiplication », « Symbole Σ », « Moyenne arithmétique »."
                    },
                    "explication": {
                        "type": "string",
                        "description": "L'explication telle que tu l'as donnée à la personne et qu'elle a comprise, exemple compris, en Markdown. Elle doit se suffire à elle-même : quelqu'un qui la relit seule doit retrouver la notion."
                    }
                },
                "required": ["titre", "explication"],
                "additionalProperties": false
            }
        }
    ])
}

fn appeler(chemin: &Path, nom: &str, arguments: &Value) -> Result<String, Refus> {
    match nom {
        "lister_noeuds" => lister_noeuds(chemin, arguments["avec_explications"] == json!(true)),
        "creer_noeud" => creer_noeud(
            chemin,
            arguments["titre"].as_str().unwrap_or(""),
            arguments["explication"].as_str().unwrap_or(""),
        ),
        _ => Err(Refus(format!("Outil inconnu : {nom}"))),
    }
}

/// La réponse JSON-RPC à un message, ou `None` s'il n'en attend pas (une notification).
pub fn repondre(chemin: &Path, message: &Value) -> Option<Value> {
    let identifiant = message.get("id").filter(|i| !i.is_null())?.clone();
    let resultat = |r: Value| Some(json!({ "jsonrpc": "2.0", "id": identifiant, "result": r }));
    match message["method"].as_str().unwrap_or("") {
        "initialize" => {
            let demandee = message["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = if VERSIONS.contains(&demandee) { demandee } else { VERSIONS[0] };
            resultat(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "noeuds", "version": "1.0.0" }
            }))
        }
        "ping" => resultat(json!({})),
        "tools/list" => resultat(json!({ "tools": outils() })),
        "tools/call" => {
            let params = &message["params"];
            let (texte, erreur) = match appeler(chemin, params["name"].as_str().unwrap_or(""), &params["arguments"]) {
                Ok(texte) => (texte, false),
                Err(Refus(texte)) => (texte, true),
            };
            resultat(json!({ "content": [{ "type": "text", "text": texte }], "isError": erreur }))
        }
        methode => Some(json!({
            "jsonrpc": "2.0",
            "id": identifiant,
            "error": { "code": -32601, "message": format!("Méthode inconnue : {methode}") }
        })),
    }
}

/// Sert le protocole sur l'entrée et la sortie standard, jusqu'à la fin de l'entrée.
pub fn servir(chemin: &Path) {
    let mut sortie = std::io::stdout().lock();
    for ligne in std::io::stdin().lock().lines().map_while(Result::ok) {
        let ligne = ligne.trim();
        if ligne.is_empty() {
            continue;
        }
        let reponse = match serde_json::from_str::<Value>(ligne) {
            Ok(message) if message.is_object() => repondre(chemin, &message),
            Ok(_) => None,
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "JSON invalide" } })),
        };
        if let Some(reponse) = reponse {
            let _ = writeln!(sortie, "{reponse}");
            let _ = sortie.flush();
        }
    }
}
