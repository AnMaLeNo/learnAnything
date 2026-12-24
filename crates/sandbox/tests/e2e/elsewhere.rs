//! Une notion apprise dans un parcours l'est pour tous les autres : le tuteur l'apprend de l'appli.

use sandbox::claude_code::script::{Rule, Step, said};
use serde_json::json;

use crate::world;

#[tokio::test]
async fn a_l_ouverture_le_tuteur_sait_ce_qui_a_ete_appris_ailleurs() {
    let world = world().await;
    let (lea, noe) = (world.visitor("lea"), world.visitor("noe"));
    world.claude.play([Rule::always([Step::create("Moyenne", "Partager en parts égales."), Step::say("Voilà.")])]);
    lea.starts(json!({ "goal": "Lire un sondage", "name": "Statistiques", "language": "fr" })).await;
    world.claude.play([Rule::always([Step::create("Secret de Noé", "Chut."), Step::say("Voilà.")])]);
    noe.learns("Garder un secret").await;

    lea.learns("Comprendre la chimie").await;
    let opening = world.claude.last_call().message;
    assert_eq!(said(&opening), "", "cela se dit de l'appli, pas de la personne");
    assert!(opening.contains("Statistiques") && opening.contains("Moyenne"), "{opening}");
    assert!(!opening.contains("Partager"), "les titres suffisent : {opening}");
    assert!(!opening.contains("Secret"), "les notions d'une autre personne ne le regardent pas : {opening}");
}

#[tokio::test]
async fn ce_qui_s_apprend_ailleurs_entre_temps_accompagne_le_message_suivant_une_seule_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let statistics = lea.starts(json!({ "goal": "Lire un sondage", "name": "Statistiques", "language": "fr" })).await;
    let chemistry = lea.learns("Comprendre la chimie").await;
    world.claude.play([Rule::on("Fini", [Step::create("Médiane", "Au milieu."), Step::say("Voilà.")])]);
    lea.tells(&statistics, "Fini.").await;

    lea.tells(&chemistry, "Un atome.").await;
    let message = world.claude.last_call().message;
    assert_eq!(said(&message), "Un atome.");
    assert!(message.contains("Statistiques") && message.contains("Médiane"), "{message}");
    lea.tells(&chemistry, "Une molécule.").await;
    assert_eq!(world.claude.last_call().message, "Une molécule.", "il le sait déjà");
}

#[tokio::test]
async fn la_liste_des_notions_montre_aussi_celles_des_autres_parcours() {
    let world = world().await;
    let lea = world.visitor("lea");
    world.claude.play([Rule::always([Step::create("Moyenne", "Partager en parts égales."), Step::say("Voilà.")])]);
    lea.starts(json!({ "goal": "Lire un sondage", "name": "Statistiques", "language": "fr" })).await;
    world.claude.play([Rule::always([Step::call("lister_notions", json!({})), Step::say("Voilà.")])]);
    lea.learns("Comprendre la chimie").await;
    let answers = world.claude.tool_answers();
    let list = answers.iter().find(|answer| answer.contains("Statistiques")).expect("l'autre parcours y est");
    assert!(list.contains("Moyenne") && !list.contains("Partager"), "{list}");
}
