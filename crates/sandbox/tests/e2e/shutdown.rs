//! L'arrêt du programme : mettre à jour ne coupe la parole à personne.

use sandbox::claude_code::script::{Rule, Step};
use serde_json::json;

use crate::{told, world};

#[tokio::test]
async fn a_l_arret_la_reponse_en_cours_va_au_bout_et_rien_d_autre_ne_commence() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    let (course, other) = (lea.learns("Compter").await, lea.learns("Lire").await);
    let gate = world.gate("suite");
    world.claude.play([Rule::on("Cinq", [Step::begin("Jusqu'au "), gate.step(), Step::say("bout.")])]);
    let mut page = lea.live(&course).await;
    lea.say(&course, "Cinq.").await;
    page.hears("Jusqu'au ").await;

    world.ask_to_stop();
    // L'ordre met un instant à arriver.
    let mut refused = lea.say(&other, "Bonjour.").await;
    while refused.status == 202 {
        lea.live(&other).await.answered().await;
        refused = lea.say(&other, "Bonjour.").await;
    }
    refused.refused(503, "unavailable");
    lea.post("/api/courses", json!({ "goal": "Écrire", "language": "fr" })).await.refused(503, "unavailable");
    assert_eq!(lea.courses().await.len(), 2, "le parcours refusé n'existe pas à moitié");
    assert_eq!(told(&lea.discussion(&course).await).last().unwrap(), "learner : Cinq.", "on relit encore");

    gate.open();
    let events = page.answered().await;
    assert_eq!(events.last().unwrap()["turn"], json!(null));
    assert_eq!(page.next().await, None, "puis le flux se ferme");
    world.stopped().await;

    world.start();
    assert_eq!(told(&lea.discussion(&course).await).last().unwrap(), "tutor : Jusqu'au bout.");
}

#[tokio::test]
async fn une_page_ouverte_ne_retient_pas_un_serveur_qui_s_arrete() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let mut page = lea.live(&course).await;
    page.next().await;
    world.stop().await;
    assert_eq!(page.next().await, None);
}

#[tokio::test]
async fn tout_se_retrouve_apres_un_redemarrage() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    let before = (lea.courses().await, lea.discussion(&course).await, lea.get("/api/notions").await.ok());
    world.restart().await;
    assert_eq!((lea.courses().await, lea.discussion(&course).await, lea.get("/api/notions").await.ok()), before);
    lea.tells(&course, "Deux.").await;
    assert!(world.claude.last_call().options.resume, "le tuteur reprend la même session");
}
