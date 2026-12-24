//! L'arrêt du programme : mettre à jour ne coupe la parole à personne.

use sandbox::Visitor;
use sandbox::claude_code::script::{Rule, Step};
use serde_json::json;

use crate::{once_free, told, world};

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

/// Léa attend son texte ; Noé a fermé sa page, et n'a plus que le serveur pour garder ce qu'il a dit.
#[tokio::test]
async fn a_l_arret_les_dictees_en_cours_vont_au_bout() {
    let mut world = world().await;
    let (lea, noe, ada) = (world.visitor("lea"), world.visitor("noe"), world.owner());
    let (course, other, hers) = (lea.learns("Compter").await, noe.learns("Lire").await, ada.learns("Écrire").await);
    let speaking = |person: &Visitor, course: &str| {
        let (person, course) = (person.clone(), course.to_owned());
        tokio::spawn(async move { person.dictate(&course, b"une voix", None).await })
    };
    world.gemini.hold(true);
    let waiting = speaking(&lea, &course);
    tokio::select! {
        _ = noe.dictate(&other, b"une voix", None) => panic!("Gemini se retient"),
        () = world.until("Gemini les écoute", || world.gemini.asked().len() == 2) => {}
    }

    world.ask_to_stop();
    once_free(async || lea.retry(&course).await).await.refused(503, "unavailable");
    let late = speaking(&ada, &hers);
    // Partie avant celle-ci, sa voix est arrivée au serveur quand celle-ci en revient.
    ada.get("/api/me").await.ok();
    world.gemini.hold(false);
    assert_eq!(waiting.await.unwrap().ok()["text"], "Bonjour le tuteur.");
    late.await.unwrap().refused(503, "dictation-failed");
    world.stopped().await;
    world.start();
    for person in [&lea, &noe] {
        assert_eq!(person.get("/api/me").await.ok()["dictation"]["minutes"], 0.5);
    }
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

/// Personne ne l'écoute plus, et il consommerait le compte pour rien.
#[tokio::test]
async fn un_arret_net_ne_laisse_tourner_aucun_claude() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    world.claude.play([Rule::always([Step::begin("Je com"), world.gate("jamais").step()])]);
    let opening = lea.post("/api/courses", json!({ "goal": "Compter", "language": "fr" })).await.ok();
    lea.live(opening["id"].as_str().unwrap()).await.hears("Je com").await;
    assert_eq!(world.claude.running(), 1);
    world.cut();
    world.until("Claude s'est arrêté", || world.claude.running() == 0).await;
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
