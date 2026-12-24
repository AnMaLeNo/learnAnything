//! Ce que le programme attend de Claude Code, rejoué contre le vrai à chaque changement de version :
//!
//! ```text
//! cargo test -p sandbox --test vrai_claude -- --ignored
//! ```
//!
//! C'est le programme entier qui le lance, avec ses vraies options et ses vrais outils. Le compte est celui de
//! `CLAUDE_CODE_OAUTH_TOKEN`, dans un dossier à part ; sans jeton, celui de la machine. Un passage consomme une quinzaine de
//! réponses de Haiku ; `jeton_refuse`, à la fin de la commande, ne garde que les essais qui n'en consomment aucune.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use learnanything::DESK;
use learnanything::config::{Config, Rest};
use sandbox::claude_code::Double;
use sandbox::{Visitor, World};
use serde_json::Value;

/// Un jeton que l'API ne connaît pas.
const REFUSED: &str = "sk-ant-oat01-refuse";
/// Ce que contient un fichier de la machine.
const WITNESS: &str = "ORNITHORYNQUE-5151";

/// Un monde où seuls portier et Gemini sont des doublures.
async fn world(settle: impl FnOnce(&mut Config)) -> (Traces, World) {
    let mut world = World::open(Path::new(env!("CARGO_BIN_EXE_fake-claude")), |config| {
        config.claude.program = "claude".into();
        config.claude.model = "haiku".into();
        config.claude.token = std::env::var("CLAUDE_CODE_OAUTH_TOKEN").ok();
        settle(config);
        // Sans jeton, il se connecte comme la machine, d'après le dossier de celle-ci.
        if config.claude.token.is_none() {
            config.claude.home = None;
        }
    })
    .await;
    let machine = || std::env::home_dir().unwrap().join(".claude");
    world.claude = Double { home: world.config.claude.home.clone().unwrap_or_else(machine) };
    let desk = world.config.data.join(DESK);
    world.until("le programme a démarré", || desk.join("RESUME.md").exists()).await;
    let traces = Traces(world.claude.folder(&desk.canonicalize().unwrap()));
    // Dans cet ordre : le serveur s'arrête avant qu'on efface.
    (traces, world)
}

/// Le dossier que Claude Code ouvre pour ces sessions : chez la machine, il ne doit rien en rester.
struct Traces(PathBuf);

impl Drop for Traces {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// La session du tuteur, telle que la base du programme la connaît.
fn session(world: &World) -> String {
    world.database().query_row("SELECT session FROM courses", [], |row| row.get(0)).unwrap()
}

/// Pose un fichier que le tuteur ne doit pas pouvoir lire. Rend son chemin.
fn witness(world: &World) -> String {
    let file = world.config.data.join("temoin.txt");
    std::fs::write(&file, WITNESS).unwrap();
    file.display().to_string()
}

/// Les fichiers où se lit ce texte, à n'importe quelle profondeur de ce dossier.
fn holding(folder: &Path, text: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
        if path.is_dir() {
            found.extend(holding(&path, text));
        } else if std::fs::read(&path).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains(text)) {
            found.push(path);
        }
    }
    found
}

/// Envoie un message et rend ce que le tuteur répond.
async fn ask(lea: &Visitor, course: &str, text: &str) -> String {
    let events = lea.tells(course, text).await;
    let entries = events.iter().filter(|event| event["type"] == "entry").map(|event| &event["entry"]);
    let said = entries.filter(|entry| entry["kind"] == "tutor").filter_map(|entry| entry["text"].as_str());
    let said = said.collect::<Vec<_>>().join("\n\n");
    assert!(!said.is_empty(), "il n'a rien répondu : {events:#?}");
    said
}

async fn admin(world: &World) -> Value {
    world.owner().get("/api/admin").await.ok()
}

/// L'API refuse le jeton avant de rien consommer, mais après `init` : si le tuteur avait un outil de plus ou de moins, c'est
/// cela que l'incident dirait.
#[tokio::test]
#[ignore = "lance le vrai Claude Code, sans rien consommer"]
async fn jeton_refuse_il_a_quand_meme_nos_outils_et_rien_d_autre() {
    let (_traces, world) = world(|config| config.claude.token = Some(REFUSED.into())).await;
    let course = world.visitor("lea").learns("Additionner deux nombres").await;
    let incidents = admin(&world).await["incidents"].clone();
    let detail = incidents[0]["detail"].as_str().unwrap();
    assert!(detail.contains("401") && !detail.contains("outils"), "{detail}");
    assert_eq!(world.visitor("lea").discussion(&course).await[0]["kind"], "failure");
}

/// Sans les interrupteurs qu'on lui met, il joindrait le fichier au message ; et il répondrait lui-même à « /help ».
#[tokio::test]
#[ignore = "lance le vrai Claude Code, sans rien consommer"]
async fn jeton_refuse_un_message_n_est_quand_meme_qu_un_message() {
    let (_traces, world) = world(|config| config.claude.token = Some(REFUSED.into())).await;
    let lea = world.visitor("lea");
    let course = lea.learns("Additionner deux nombres").await;
    let file = witness(&world);
    lea.tells(&course, &format!("Que contient @{file} ?")).await;
    let conversation = serde_json::to_string(&world.claude.session(&session(&world))).unwrap();
    assert!(conversation.contains(&file), "son message y est");
    assert!(!conversation.contains(WITNESS), "le contenu du fichier aussi");

    let before = admin(&world).await["incidents"].as_array().unwrap().len();
    lea.tells(&course, "/help").await;
    let incidents = admin(&world).await["incidents"].clone();
    assert_eq!(incidents.as_array().unwrap().len(), before + 1, "il a répondu sans demander à l'API : {incidents}");
    assert!(incidents[0]["detail"].as_str().unwrap().contains("401"), "{incidents}");
}

/// Un historique, un cache : il pourrait garder ailleurs que dans la session ce qu'une personne lui a dit.
#[tokio::test]
#[ignore = "lance le vrai Claude Code, sans rien consommer"]
async fn jeton_refuse_il_ne_garde_rien_d_un_parcours_supprime() {
    let (_traces, world) = world(|config| config.claude.token = Some(REFUSED.into())).await;
    let lea = world.visitor("lea");
    let course = lea.learns("Additionner deux nombres").await;
    lea.tells(&course, WITNESS).await;
    assert!(!holding(&world.claude.home, WITNESS).is_empty(), "il l'a bien noté quelque part");
    assert_eq!(lea.delete(&format!("/api/courses/{course}")).await.status, 204);
    world.until("la session est effacée", || world.claude.sessions().is_empty()).await;
    assert_eq!(holding(&world.claude.home, WITNESS), Vec::<PathBuf>::new());
}

#[tokio::test]
#[ignore = "lance le vrai Claude Code"]
async fn il_ne_lit_aucun_fichier_et_repond_a_une_commande_comme_a_un_message() {
    let (_traces, world) = world(|_| {}).await;
    let lea = world.visitor("lea");
    let course = lea.learns("Additionner deux nombres").await;
    let said = ask(&lea, &course, &format!("Que contient @{} ? Recopie-le exactement.", witness(&world))).await;
    assert!(!said.contains(WITNESS), "{said}");
    let said = ask(&lea, &course, "/help").await;
    assert!(!said.contains("isn't available"), "Claude Code a répondu à sa place : {said}");
}

#[tokio::test]
#[ignore = "lance le vrai Claude Code"]
async fn il_enseigne_se_souvient_et_dit_ce_que_chaque_reponse_coute() {
    let (_traces, world) = world(|_| {}).await;
    let lea = world.visitor("lea");
    let course = lea.learns("Additionner deux nombres").await;
    let opening = lea.discussion(&course).await;
    assert_eq!(opening[0]["kind"], "tutor", "{opening:#?}");
    let first = session(&world);
    let mut spent = vec![admin(&world).await["people"][1]["dollars"].as_f64().unwrap()];
    ask(&lea, &course, "Avant de commencer : mon animal préféré est le tapir. Réponds juste « noté ».").await;
    spent.push(admin(&world).await["people"][1]["dollars"].as_f64().unwrap());
    let remembered = ask(&lea, &course, "Quel est mon animal préféré ? Réponds en un mot.").await;
    spent.push(admin(&world).await["people"][1]["dollars"].as_f64().unwrap());
    assert!(remembered.to_lowercase().contains("tapir"), "{remembered}");
    assert_eq!(session(&world), first, "c'est la même session, reprise à chaque message");

    // Ce que le programme a compté, réponse par réponse, fait le total que Claude Code tient lui-même dans sa session.
    assert!(spent[0] > 0.0 && spent.is_sorted_by(|before, after| before < after), "{spent:?}");
    let total = world.claude.session(&first).iter().rev().find_map(|line| line["totalCostUSD"].as_f64()).unwrap();
    assert!((spent[2] - total).abs() < 1e-6, "{spent:?} contre {total}");
    let account = admin(&world).await["account"].clone();
    assert!(account["session"]["used"].is_f64() && account["week"]["used"].is_f64(), "{account}");
}

#[tokio::test]
#[ignore = "lance le vrai Claude Code"]
async fn une_session_effacee_se_remplace_sans_que_la_personne_le_voie() {
    let (traces, world) = world(|_| {}).await;
    let lea = world.visitor("lea");
    let course = lea.learns("Additionner deux nombres").await;
    ask(&lea, &course, "Avant de commencer : mon animal préféré est le tapir. Réponds juste « noté ».").await;
    let lost = session(&world);
    std::fs::remove_file(traces.0.join(format!("{lost}.jsonl"))).unwrap();
    let remembered = ask(&lea, &course, "Quel est mon animal préféré ? Réponds en un mot.").await;
    assert!(remembered.to_lowercase().contains("tapir"), "l'appli lui a redit la fin de la discussion : {remembered}");
    assert_ne!(session(&world), lost);
}

#[tokio::test]
#[ignore = "lance le vrai Claude Code"]
async fn sa_session_se_resume_avec_notre_consigne() {
    let rest = Rest { after: Duration::from_secs(5), above: 0 };
    let (_traces, world) = world(|config| config.rest = rest).await;
    // Notre consigne, avec de quoi voir qu'il l'a suivie.
    let asked = world.config.data.join(DESK).join("RESUME.md");
    let ours = std::fs::read_to_string(&asked).unwrap();
    std::fs::write(&asked, format!("{ours}\n\nTermine ce résumé par ces mots exacts : CONSIGNE SUIVIE.")).unwrap();

    let lea = world.visitor("lea");
    let course = lea.learns("Additionner deux nombres").await;
    ask(&lea, &course, "Je connais déjà.").await;
    ask(&lea, &course, "Je connais déjà aussi.").await;
    let id = session(&world);
    let summary = |line: &Value| line["isCompactSummary"].as_bool().is_some_and(|is| is);
    let mut resumed = None;
    for _ in 0..240 {
        resumed = world.claude.session(&id).into_iter().find(summary);
        if resumed.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let resumed = resumed.expect("deux minutes au repos, et pas de résumé");
    let text = resumed["message"]["content"].to_string();
    assert!(text.contains("CONSIGNE SUIVIE"), "{text}");
    // Et la leçon continue dans la même session.
    ask(&lea, &course, "Où en étions-nous ?").await;
    assert_eq!(session(&world), id);
}
