//! Le tuteur : un Claude isolé, lancé pour chaque message de l'élève.
//!
//! C'est Claude Code sans écran (`claude -p`). On ne lui injecte que deux choses : les consignes du
//! tuteur (les règles, l'objectif et le point de départ du parcours), qui remplacent son prompt
//! système, et le serveur MCP `noeuds`, branché sur le parcours : il y écrit les nœuds, et il lit
//! ceux des autres parcours de la même personne. Il n'hérite de rien
//! d'autre de la machine où il tourne : ni réglages, ni CLAUDE.md, ni compétences, ni serveurs MCP,
//! ni outils intégrés (fichiers, commandes, web), ni variables d'environnement.
//!
//! La conversation d'un parcours tient dans une seule session, reprise à chaque message
//! (`--resume`). Tant qu'on y revient dans l'heure, Claude la relit depuis son cache, presque pour
//! rien ; passé une heure, tout est réécrit au prix fort. Pour qu'elle ne grossisse pas sans fin,
//! elle est compactée (résumée, les derniers messages gardés tels quels) de deux façons :
//!
//! - par Claude Code lui-même, quand elle atteint `COMPACTAGE` jetons ;
//! - par le back (`compacter`), quand la personne s'est arrêtée et que la session dépasse
//!   `COMPACTAGE_AU_REPOS` jetons : voir `application.rs`.
//!
//! Les consignes ne sont jamais résumées (c'est le prompt système, renvoyé entier), et le résumé
//! suit `tuteur/RESUME.md`. Les nœuds, eux, ne s'oublient pas.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

/// Les règles du tuteur : le début de son prompt système.
pub const REGLES: &str = include_str!("../tuteur/REGLES.md");
/// Le point de départ d'une personne qui part de ce qu'elle a appris dans ses autres parcours.
pub const DEPUIS_NOTIONS: &str = include_str!("../tuteur/DEPUIS_NOTIONS.md");
/// La consigne suivie quand sa session est résumée.
pub const RESUME: &str = include_str!("../tuteur/RESUME.md");
const PREFIXE_OUTILS: &str = "mcp__noeuds__";

/// Taille de la session (en jetons) à laquelle Claude Code la compacte de lui-même.
pub const COMPACTAGE: u64 = 150_000;
/// Claude Code se règle par une « fenêtre », et compacte 33 000 jetons avant qu'elle soit pleine
/// (mesuré : entre 65 000 et 77 000 pour une fenêtre de 100 000 ; sa documentation dit 367 000 pour 400 000).
const MARGE_DE_CLAUDE: u64 = 33_000;
/// Taille au-delà de laquelle le back compacte une session laissée au repos.
pub const COMPACTAGE_AU_REPOS: u64 = 100_000;
/// Le temps laissé à un compactage demandé par le back.
const DELAI_COMPACTAGE: Duration = Duration::from_secs(600);

/// Ce que le tuteur reçoit de l'environnement du back : de quoi tourner, et ce qui règle Claude Code
/// lui-même (son jeton de connexion, le dossier où il garde ses sessions, pas de mise à jour de lui-même).
const ENVIRONNEMENT: [&str; 8] =
    ["HOME", "PATH", "LANG", "USER", "LOGNAME", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDE_CONFIG_DIR", "DISABLE_AUTOUPDATER"];

/// Comment lancer le tuteur.
#[derive(Clone)]
pub struct Tuteur {
    /// Le binaire de Claude Code.
    pub claude: String,
    pub modele: String,
    /// Le niveau de raisonnement (low, medium, high…), s'il est réglé.
    pub effort: Option<String>,
}

/// Ce qui se passe pendant un tour, au fil de l'eau.
#[derive(Debug, PartialEq)]
pub enum Evenement {
    /// La session à reprendre au prochain message.
    Session(String),
    /// Un morceau de la réponse en cours d'écriture.
    Texte(String),
    /// Un message du tuteur, complet.
    Message(String),
    /// Un outil des nœuds a réussi.
    Outil { outil: String, entree: Value },
    /// La taille de la session après ce tour, en jetons.
    Contexte(u64),
    /// Ce que ce tour a coûté, au prix de l'API, d'après Claude Code.
    Cout(f64),
    /// Le tour est fini.
    Fin,
    /// Le tour a échoué ; le message est fait pour être montré.
    Erreur(String),
}

/// Comment un lancement de Claude s'est terminé.
enum Issue {
    Finie,
    /// La session à reprendre n'existe plus ; `recu` : des événements étaient déjà partis.
    SessionPerdue { recu: bool },
}

/// Le prompt système du tuteur pour un parcours : les règles, puis l'objectif et le point de départ.
pub fn consignes(meta: &Value) -> String {
    let depart = if meta["depuis_notions"] == json!(true) { DEPUIS_NOTIONS } else { meta["depart"].as_str().unwrap_or("") }.trim();
    format!(
        "{}\n\n## L'objectif de la personne\n\n{}\n\n## Son point de départ\n\n{depart}\n",
        REGLES.trim_end(),
        meta["objectif"].as_str().unwrap_or("").trim(),
    )
}

/// L'environnement du tuteur : le strict nécessaire, pour qu'aucun autre réglage du back ne passe par là.
pub fn environnement() -> HashMap<String, String> {
    ENVIRONNEMENT.iter().filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v))).collect()
}

/// Les jetons lus par une requête : ce qui vient du cache, ce qui y entre et le reste.
fn lu(usage: &Value) -> u64 {
    ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"].iter().filter_map(|k| usage[k].as_u64()).sum()
}

/// Ce qu'un lancement de Claude Code a coûté, en dollars, au prix de l'API, d'après son événement final.
///
/// Claude Code y donne le coût de toute la session depuis son premier message (`total_cost_usd`),
/// pas celui du lancement : on retient donc, dans `cout.json`, le total déjà vu pour cette session,
/// et on rend la différence. Une session neuve repart de zéro. Une session reprise (`reprise`)
/// dont on n'a encore rien retenu a un passé qu'on ne connaît pas : ce lancement-là n'est pas
/// compté, pour ne pas faire payer d'un coup tout ce qui s'est dit avant.
pub fn cout(dossier: &Path, resultat: &Value, reprise: bool) -> f64 {
    let Some(total) = resultat["total_cost_usd"].as_f64().filter(|t| *t > 0.0) else { return 0.0 };
    let session = &resultat["session_id"];
    let chemin = dossier.join("cout.json");
    let vu = crate::outils::lire_json(&chemin).unwrap_or(Value::Null);
    let connue = !session.is_null() && vu["session"] == *session;
    let deja = if connue { vu["dollars"].as_f64().unwrap_or(0.0) } else { 0.0 };
    if let Err(e) = std::fs::write(&chemin, json!({ "session": session, "dollars": total }).to_string()) {
        eprintln!("impossible d'écrire {} : {e}", chemin.display());
    }
    if reprise && !connue {
        return 0.0;
    }
    // Un total plus petit que le précédent : Claude Code a recompté à partir de zéro, tout est à compter.
    if total >= deja { total - deja } else { total }
}

impl Tuteur {
    /// La ligne de commande qui lance le tuteur pour un tour de conversation.
    ///
    /// `compacter` : pour lui envoyer `/compact`, que Claude Code refuse quand ses commandes sont coupées.
    pub fn commande(&self, dossier: &Path, session: Option<&str>, compacter: bool) -> Vec<String> {
        // Ce programme-ci sert aussi les nœuds au tuteur (`noeuds`) et lui donne la consigne de résumé (`resume`).
        let moi = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "learnanything".into());
        let mcp = json!({ "mcpServers": { "noeuds": { "command": moi, "args": ["noeuds", dossier] } } });
        // La consigne de résumé, donnée à chaque compactage (le sien comme le nôtre) par un crochet.
        let crochet = format!("'{}' resume", moi.replace('\'', "'\\''"));
        let reglages = json!({ "hooks": { "PreCompact": [{ "hooks": [{ "type": "command", "command": crochet }] }] } });
        let mut commande: Vec<String> = [
            self.claude.as_str(),
            "--print",
            "--output-format", "stream-json",
            "--verbose",
            "--include-partial-messages",
            // Les consignes du tuteur remplacent le prompt système de Claude Code.
            "--system-prompt-file", &dossier.join("consignes.md").display().to_string(),
            // Sans cette option, Claude Code garde les consignes du premier message d'une session
            // jusqu'à son prochain compactage : un parcours commencé ne suivrait pas les règles.
            "--system-prompt-snapshot", "off",
            // Rien de la machine : aucun réglage ni CLAUDE.md, aucune compétence, pas de navigateur.
            "--setting-sources", "",
            "--settings", &reglages.to_string(),
            "--autocompact", &(COMPACTAGE + MARGE_DE_CLAUDE).to_string(),
            "--no-chrome",
            // Aucun outil intégré, et aucun serveur MCP autre que les nœuds du parcours.
            "--tools", "",
            "--strict-mcp-config",
            "--mcp-config", &mcp.to_string(),
            "--allowedTools", "mcp__noeuds",
            "--model", &self.modele,
        ]
        .map(String::from)
        .to_vec();
        if let Some(effort) = &self.effort {
            commande.extend(["--effort".to_string(), effort.clone()]);
        }
        if !compacter {
            commande.push("--disable-slash-commands".into());
        }
        if let Some(session) = session {
            commande.extend(["--resume".to_string(), session.to_string()]);
        }
        commande
    }

    fn lancer(&self, dossier: &Path, session: Option<&str>, compacter: bool) -> std::io::Result<tokio::process::Child> {
        let commande = self.commande(dossier, session, compacter);
        Command::new(&commande[0])
            .args(&commande[1..])
            .current_dir(dossier)
            .env_clear()
            .envs(environnement())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
    }

    /// Envoie le message de l'élève au tuteur et rend ce qui se passe, au fil de l'eau.
    ///
    /// `meta` est le contenu de `parcours.json` (objectif, depart, session).
    pub async fn repondre(&self, dossier: &Path, meta: &Value, texte: &str, sortie: &UnboundedSender<Evenement>) {
        // Réécrites à chaque tour : un parcours suit ainsi l'évolution des règles.
        ecrire_consignes(dossier, meta);
        let Issue::SessionPerdue { recu } = self.un_essai(dossier, meta["session"].as_str(), texte, sortie).await else { return };
        if recu {
            let _ = sortie.send(Evenement::Erreur("La session du tuteur s'est interrompue.".into()));
            return;
        }
        // La session n'existe plus (historique de Claude effacé, par exemple) : on en ouvre une
        // neuve. Le tuteur retrouve ce qui a été appris dans les nœuds.
        if let Issue::SessionPerdue { .. } = self.un_essai(dossier, None, texte, sortie).await {
            let _ = sortie.send(Evenement::Erreur("Le tuteur n'a pas pu démarrer.".into()));
        }
    }

    async fn un_essai(&self, dossier: &Path, session: Option<&str>, texte: &str, sortie: &UnboundedSender<Evenement>) -> Issue {
        let mut recu = false;
        let mut rendre = |e: Evenement| {
            recu = true;
            let _ = sortie.send(e);
        };
        let mut enfant = match self.lancer(dossier, session, false) {
            Ok(enfant) => enfant,
            Err(e) => {
                rendre(Evenement::Erreur(format!("Impossible de lancer Claude : {e}")));
                return Issue::Finie;
            }
        };
        // La sortie d'erreur est lue à part, pour qu'elle ne bloque jamais le processus.
        let mut erreurs = enfant.stderr.take().expect("sortie d'erreur");
        let erreurs = tokio::spawn(async move {
            let mut texte = String::new();
            let _ = erreurs.read_to_string(&mut texte).await;
            texte
        });
        if let Some(mut entree) = enfant.stdin.take() {
            let _ = entree.write_all(texte.as_bytes()).await;
        }

        let mut appels: HashMap<String, Value> = HashMap::new(); // outils demandés, en attente de leur résultat
        let mut contexte = 0; // ce que Claude a lu à sa dernière requête : la taille de la session
        let mut fini = false;
        let mut lignes = BufReader::new(enfant.stdout.take().expect("sortie")).lines();
        while let Ok(Some(ligne)) = lignes.next_line().await {
            let Ok(e) = serde_json::from_str::<Value>(&ligne) else { continue };
            match e["type"].as_str().unwrap_or("") {
                "system" if e["subtype"] == "init" => {
                    rendre(Evenement::Session(e["session_id"].as_str().unwrap_or("").to_string()));
                }
                "stream_event" => {
                    let delta = &e["event"]["delta"];
                    if let Some(morceau) = delta["text"].as_str().filter(|t| delta["type"] == "text_delta" && !t.is_empty()) {
                        rendre(Evenement::Texte(morceau.to_string()));
                    }
                }
                "assistant" => {
                    contexte = Some(lu(&e["message"]["usage"])).filter(|n| *n > 0).unwrap_or(contexte);
                    let blocs = e["message"]["content"].as_array().cloned().unwrap_or_default();
                    let ecrit: String = blocs.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
                    if !ecrit.trim().is_empty() {
                        rendre(Evenement::Message(ecrit.trim().to_string()));
                    }
                    for bloc in blocs.into_iter().filter(|b| b["type"] == "tool_use") {
                        appels.insert(bloc["id"].as_str().unwrap_or("").to_string(), bloc);
                    }
                }
                "user" => {
                    for bloc in e["message"]["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "tool_result") {
                        let Some(appel) = appels.remove(bloc["tool_use_id"].as_str().unwrap_or("")) else { continue };
                        if let Some(outil) = appel["name"].as_str().and_then(|n| n.strip_prefix(PREFIXE_OUTILS))
                            && bloc["is_error"] != json!(true)
                        {
                            let entree = if appel["input"].is_object() { appel["input"].clone() } else { json!({}) };
                            rendre(Evenement::Outil { outil: outil.to_string(), entree });
                        }
                    }
                }
                "result" => {
                    fini = true;
                    if contexte > 0 {
                        rendre(Evenement::Contexte(contexte));
                    }
                    let dollars = cout(dossier, &e, session.is_some());
                    if dollars > 0.0 {
                        rendre(Evenement::Cout(dollars));
                    }
                    if e["is_error"] == json!(true) {
                        let message = e["result"].as_str().or(e["subtype"].as_str()).unwrap_or("erreur inconnue");
                        rendre(Evenement::Erreur(message.to_string()));
                    } else {
                        rendre(Evenement::Fin);
                    }
                }
                _ => {}
            }
        }
        let code = enfant.wait().await.ok().and_then(|s| s.code());
        if fini {
            return Issue::Finie;
        }
        let erreurs = erreurs.await.unwrap_or_default();
        let erreurs = erreurs.trim();
        if session.is_some() && erreurs.contains("No conversation found") {
            return Issue::SessionPerdue { recu };
        }
        let fin: String = erreurs.chars().rev().take(600).collect::<Vec<_>>().into_iter().rev().collect();
        rendre(Evenement::Erreur(if fin.is_empty() { format!("Claude s'est arrêté (code {}).", code.map_or("?".into(), |c| c.to_string())) } else { fin }));
        Issue::Finie
    }

    /// Fait résumer la session d'un parcours par Claude Code (`/compact`).
    ///
    /// Rend la taille de la session après coup, en jetons (`None` si rien n'a été compacté), et ce
    /// que le résumé a coûté, en dollars.
    pub async fn compacter(&self, dossier: &Path, meta: &Value) -> (Option<u64>, f64) {
        let Some(session) = meta["session"].as_str() else { return (None, 0.0) };
        ecrire_consignes(dossier, meta);
        let Ok(mut enfant) = self.lancer(dossier, Some(session), true) else { return (None, 0.0) };
        let echange = async {
            if let Some(mut entree) = enfant.stdin.take() {
                let _ = entree.write_all(b"/compact").await;
            }
            enfant.wait_with_output().await
        };
        let Ok(Ok(sortie)) = tokio::time::timeout(DELAI_COMPACTAGE, echange).await else { return (None, 0.0) };
        let (mut jetons, mut dollars) = (None, 0.0);
        for ligne in String::from_utf8_lossy(&sortie.stdout).lines() {
            let Ok(e) = serde_json::from_str::<Value>(ligne) else { continue };
            if e["type"] == "system" && e["subtype"] == "compact_boundary" {
                jetons = Some(e["compact_metadata"]["post_tokens"].as_u64().unwrap_or(0));
            } else if e["type"] == "result" {
                dollars = cout(dossier, &e, true);
            }
        }
        (jetons, dollars)
    }
}

fn ecrire_consignes(dossier: &Path, meta: &Value) {
    if let Err(e) = std::fs::write(dossier.join("consignes.md"), consignes(meta)) {
        eprintln!("impossible d'écrire les consignes dans {} : {e}", dossier.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuteur() -> Tuteur {
        Tuteur { claude: "claude".into(), modele: "opus".into(), effort: None }
    }

    fn option<'a>(commande: &'a [String], nom: &str) -> &'a str {
        &commande[commande.iter().position(|a| a == nom).unwrap() + 1]
    }

    #[test]
    fn les_consignes_portent_les_regles_l_objectif_et_le_depart() {
        let texte = consignes(&json!({ "objectif": "Décrocher le stage.", "depart": "Les additions." }));
        assert!(texte.starts_with("# Tuteur"));
        assert!(texte.contains("## L'objectif de la personne\n\nDécrocher le stage."));
        assert!(texte.ends_with("## Son point de départ\n\nLes additions.\n"));
        // Partir de ses notions : le tuteur lit où les trouver.
        let texte = consignes(&json!({ "objectif": "La chimie.", "depart": "", "depuis_notions": true }));
        assert!(texte.contains("## Son point de départ\n\nCe qu'elle a déjà appris dans ses autres parcours") && texte.contains("lister_noeuds_d_un_parcours"));
        assert!(texte.ends_with("pas une notion qu'elle a apprise là-bas.\n"));
    }

    #[test]
    fn le_tuteur_est_lance_sans_rien_de_la_machine() {
        let commande = tuteur().commande(Path::new("/donnees/parcours/x"), Some("abc"), false);
        for nom in ["--setting-sources", "--strict-mcp-config", "--disable-slash-commands", "--no-chrome", "--tools"] {
            assert!(commande.iter().any(|a| a == nom), "{nom}");
        }
        assert_eq!(option(&commande, "--tools"), "");
        assert_eq!(option(&commande, "--resume"), "abc");
        assert!(!tuteur().commande(Path::new("/donnees/parcours/x"), None, false).iter().any(|a| a == "--resume"));
        // Son seul serveur MCP : ce programme, branché sur le parcours.
        let mcp: Value = serde_json::from_str(option(&commande, "--mcp-config")).unwrap();
        assert_eq!(mcp["mcpServers"]["noeuds"]["args"], json!(["noeuds", "/donnees/parcours/x"]));
        // La clé de Gemini reste au back : le tuteur ne la reçoit pas. Le jeton de Claude, lui, est pour lui.
        assert!(!ENVIRONNEMENT.contains(&"APPRENDRE_GEMINI_CLE"));
        assert!(ENVIRONNEMENT.contains(&"CLAUDE_CODE_OAUTH_TOKEN"));
    }

    #[test]
    fn la_session_se_compacte_sans_resumer_les_consignes() {
        let commande = tuteur().commande(Path::new("/donnees/parcours/x"), Some("abc"), false);
        // Claude Code compacte de lui-même à 150 000 jetons, soit une fenêtre réglée 33 000 plus haut.
        assert_eq!(option(&commande, "--autocompact"), "183000");
        // Les consignes sont relues à chaque message, et la consigne de résumé est donnée à chaque compactage.
        assert_eq!(option(&commande, "--system-prompt-snapshot"), "off");
        let reglages: Value = serde_json::from_str(option(&commande, "--settings")).unwrap();
        assert!(reglages["hooks"]["PreCompact"][0]["hooks"][0]["command"].as_str().unwrap().ends_with(" resume"));
        assert!(RESUME.contains("lister_noeuds"));
        // `/compact` n'est accepté que si les commandes de Claude Code ne sont pas coupées.
        assert!(commande.iter().any(|a| a == "--disable-slash-commands"));
        assert!(!tuteur().commande(Path::new("/donnees/parcours/x"), Some("abc"), true).iter().any(|a| a == "--disable-slash-commands"));
    }

    #[test]
    fn le_cout_d_un_tour_est_ce_qui_s_ajoute_au_total_de_la_session() {
        let dossier = tempfile::tempdir().unwrap();
        let un = |session: &str, total: f64, reprise: bool| {
            let dollars = cout(dossier.path(), &json!({ "session_id": session, "total_cost_usd": total }), reprise);
            (dollars * 1e6).round() / 1e6
        };
        // Claude Code donne le coût de toute la session : chaque tour ne compte que sa part.
        assert_eq!([un("s1", 0.04, false), un("s1", 0.05, true), un("s1", 0.12, true)], [0.04, 0.01, 0.07]);
        // Une session neuve repart de zéro ; un total qui recule aussi.
        assert_eq!([un("s2", 0.03, false), un("s2", 0.01, true)], [0.03, 0.01]);
        assert_eq!(cout(dossier.path(), &json!({ "session_id": "s2" }), true), 0.0);
        // Une session reprise dont on ne sait rien (un parcours venu d'une autre machine) : son passé
        // n'est pas compté, seulement ce qui suit.
        assert_eq!([un("s3", 0.53, true), un("s3", 0.60, true)], [0.0, 0.07]);
    }
}
