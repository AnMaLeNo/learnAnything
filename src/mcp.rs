//! Le serveur MCP « noeuds » : le seul outil du tuteur.
//!
//! Claude Code le lance pour chaque tour (`learnanything noeuds <dossier du parcours>`) et lui parle
//! en JSON-RPC, une ligne par message, sur l'entrée et la sortie standard. Il écrit dans les nœuds de
//! ce parcours, et il lit ceux des autres parcours de la même personne, pour que le tuteur ne lui
//! réapprenne pas ce qu'elle a appris ailleurs. Le tuteur ne peut rien toucher d'autre : ni les
//! conversations, ni les parcours de quelqu'un d'autre.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{Value, json};

use crate::depot::Depot;
use crate::noeuds::{Refus, creer_noeud, lister_ailleurs, lister_noeuds};
use crate::outils::espaces_reduits;

const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// Ce qu'on montre d'un objectif, qui peut être une offre d'emploi entière.
const OBJECTIF: usize = 300;

fn outils() -> Value {
    json!([
        {
            "name": "lister_noeuds",
            "description": "Rend les titres des notions que la personne a apprises dans ce parcours, dans l'ordre. Avec avec_explications=true, rend aussi l'explication enregistrée pour chacune, pour reprendre les mêmes mots et la même notation.",
            "inputSchema": {
                "type": "object",
                "properties": { "avec_explications": { "type": "boolean" } },
                "additionalProperties": false
            }
        },
        {
            "name": "creer_noeud",
            "description": "Enregistre dans ce parcours une notion que la personne vient d'apprendre. Elle pourra rouvrir ce nœud plus tard pour relire l'explication si elle a oublié la notion.",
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
        },
        {
            "name": "lister_parcours",
            "description": "Rend les autres parcours de la personne : pour chacun son nom, son identifiant, son objectif et le nombre de notions qu'elle y a apprises.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "lister_noeuds_d_un_parcours",
            "description": "Rend les titres des notions que la personne a apprises dans un autre de ses parcours, dans l'ordre et numérotés. Avec numeros, rend à la place l'explication enregistrée pour ces notions-là, pour reprendre les mêmes mots et la même notation.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "parcours": {
                        "type": "string",
                        "description": "L'identifiant du parcours, tel que lister_parcours le donne."
                    },
                    "numeros": {
                        "type": "array",
                        "items": { "type": "integer", "minimum": 1 },
                        "description": "Les numéros des notions dont tu veux l'explication."
                    }
                },
                "required": ["parcours"],
                "additionalProperties": false
            }
        }
    ])
}

/// Les autres parcours de la personne à qui est celui de `dossier`, tels que le dépôt les résume.
/// Un parcours qui n'est à personne (ou un dossier qui n'en est pas un) n'en a pas d'autre.
fn ailleurs(dossier: &Path) -> Vec<Value> {
    let Some((depot, ici)) = Depot::autour(dossier) else { return Vec::new() };
    let Some(personne) = depot.meta(&ici).ok().and_then(|m| m["personne"].as_str().map(str::to_string)) else { return Vec::new() };
    depot.lister(Some(&personne)).into_iter().filter(|p| p["id"] != json!(ici)).collect()
}

fn lister_parcours(dossier: &Path) -> String {
    let autres = ailleurs(dossier);
    if autres.is_empty() {
        return "La personne n'a pas d'autre parcours : tout ce qu'elle a appris avec un tuteur est ici.".into();
    }
    let mut lignes = vec![format!("Ses autres parcours ({}) :", autres.len())];
    for p in &autres {
        let objectif = espaces_reduits(p["objectif"].as_str().unwrap_or(""));
        let debut: String = objectif.chars().take(OBJECTIF).collect();
        let suite = if debut.len() < objectif.len() { "…" } else { "" };
        lignes.push(format!(
            "- « {} » (identifiant : {}) : {} notions apprises. Objectif : {debut}{suite}",
            p["nom"].as_str().unwrap_or(""),
            p["id"].as_str().unwrap_or(""),
            p["noeuds"]
        ));
    }
    lignes.join("\n")
}

fn lister_noeuds_d_un_parcours(dossier: &Path, identifiant: &str, numeros: &Value) -> Result<String, Refus> {
    let autres = ailleurs(dossier);
    let Some(parcours) = autres.iter().find(|p| p["id"] == json!(identifiant)) else {
        return Err(Refus(format!("Pas d'autre parcours « {identifiant} » pour cette personne : lister_parcours donne leurs identifiants.")));
    };
    let numeros: Vec<u64> = numeros.as_array().into_iter().flatten().map(|n| n.as_u64().unwrap_or(0)).collect();
    let voisin = dossier.with_file_name(identifiant).join("noeuds.json");
    lister_ailleurs(&voisin, parcours["nom"].as_str().unwrap_or(identifiant), &numeros)
}

fn appeler(dossier: &Path, nom: &str, arguments: &Value) -> Result<String, Refus> {
    let chemin = dossier.join("noeuds.json");
    match nom {
        "lister_noeuds" => lister_noeuds(&chemin, arguments["avec_explications"] == json!(true)),
        "creer_noeud" => creer_noeud(
            &chemin,
            arguments["titre"].as_str().unwrap_or(""),
            arguments["explication"].as_str().unwrap_or(""),
        ),
        "lister_parcours" => Ok(lister_parcours(dossier)),
        "lister_noeuds_d_un_parcours" => lister_noeuds_d_un_parcours(dossier, arguments["parcours"].as_str().unwrap_or(""), &arguments["numeros"]),
        _ => Err(Refus(format!("Outil inconnu : {nom}"))),
    }
}

/// La réponse JSON-RPC à un message, ou `None` s'il n'en attend pas (une notification).
pub fn repondre(dossier: &Path, message: &Value) -> Option<Value> {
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
            let (texte, erreur) = match appeler(dossier, params["name"].as_str().unwrap_or(""), &params["arguments"]) {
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
pub fn servir(dossier: &Path) {
    let mut sortie = std::io::stdout().lock();
    for ligne in std::io::stdin().lock().lines().map_while(Result::ok) {
        let ligne = ligne.trim();
        if ligne.is_empty() {
            continue;
        }
        let reponse = match serde_json::from_str::<Value>(ligne) {
            Ok(message) if message.is_object() => repondre(dossier, &message),
            Ok(_) => None,
            Err(_) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "JSON invalide" } })),
        };
        if let Some(reponse) = reponse {
            let _ = writeln!(sortie, "{reponse}");
            let _ = sortie.flush();
        }
    }
}
