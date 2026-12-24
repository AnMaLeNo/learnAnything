//! Un message envoyé deux fois n'est gardé qu'une : la page renvoie quand elle n'a pas reçu l'accusé.

use sandbox::claude_code::script::{Rule, Step};
use serde_json::json;

use crate::{told, world};

#[tokio::test]
async fn le_meme_message_envoye_deux_fois_n_est_garde_et_donne_qu_une() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("Ju"), gate.step(), Step::say("ste.")])]);
    let messages = format!("/api/courses/{course}/messages");
    let message = json!({ "text": "Cinq.", "key": "a1b2" });
    let mut page = lea.live(&course).await;
    page.next().await;
    assert_eq!(lea.post(&messages, message.clone()).await.status, 202);
    page.hears("Ju").await;
    // Pendant la réponse, puis après : un accusé, jamais un refus.
    assert_eq!(lea.post(&messages, message.clone()).await.status, 202);
    gate.open();
    page.answered().await;
    assert_eq!(lea.post(&messages, message).await.status, 202);

    let discussion = lea.discussion(&course).await;
    assert_eq!(told(&discussion), ["tutor : ## Notion 1", "learner : Cinq.", "tutor : Juste."]);
    assert_eq!(discussion[1]["key"], "a1b2", "la page y reconnaît le sien");
    assert_eq!(world.claude.calls().len(), 2);
    assert_eq!(lea.courses().await[0]["awaiting"], "learner");
}

/// Une page impatiente, ou deux écrans : tout arrive en même temps.
#[tokio::test]
async fn dix_envois_simultanes_du_meme_message_n_en_font_qu_un() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let path = format!("/api/courses/{course}/messages");
    let sends: Vec<_> = (0..10)
        .map(|_| {
            let (lea, path) = (lea.clone(), path.clone());
            tokio::spawn(async move { lea.post(&path, json!({ "text": "Cinq.", "key": "a1b2" })).await.status })
        })
        .collect();
    for send in sends {
        assert_eq!(send.await.unwrap(), 202);
    }
    lea.live(&course).await.answered().await;
    let expected = ["tutor : ## Notion 1", "learner : Cinq.", "tutor : Juste pour la notion 1."];
    assert_eq!(told(&lea.discussion(&course).await), expected);
    assert_eq!(world.claude.calls().len(), 2);
}

#[tokio::test]
async fn de_deux_messages_envoyes_ensemble_un_seul_passe() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let (one, two) = tokio::join!(lea.say(&course, "Un."), lea.say(&course, "Deux."));
    let mut statuses = [one.status, two.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [202, 409]);
    lea.live(&course).await.answered().await;
    assert_eq!(lea.discussion(&course).await.len(), 3, "celui qui est refusé n'est pas gardé");
}

/// Le tour qui vient de finir a pu épuiser son mois : ce message-là est quand même passé.
#[tokio::test]
async fn un_message_deja_garde_ne_se_refuse_pas_meme_a_la_limite_du_mois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.owner().put("/api/admin/limits", json!({ "tutor": 1, "dictation": 60 })).await.ok();
    world.claude.play([Rule::always([Step::say("Juste.")]).costing(2.0)]);
    let messages = format!("/api/courses/{course}/messages");
    let message = json!({ "text": "Cinq.", "key": "a1b2" });
    let mut page = lea.live(&course).await;
    page.next().await;
    lea.post(&messages, message.clone()).await.ok();
    page.answered().await;
    assert_eq!(lea.get("/api/me").await.ok()["tutor"]["exhausted"], true);
    assert_eq!(lea.post(&messages, message).await.status, 202);
}

#[tokio::test]
async fn le_tuteur_ne_repond_qu_a_un_message_a_la_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let (course, other) = (lea.learns("Compter").await, lea.learns("Lire").await);
    let gate = world.gate("suite");
    world.claude.play([Rule::on("Un", [Step::begin("Je réflé"), gate.step(), Step::say("chis.")])]);
    let mut page = lea.live(&course).await;
    lea.say(&course, "Un.").await;
    page.hears("Je réflé").await;
    lea.say(&course, "Deux.").await.refused(409, "busy");
    lea.retry(&course).await.refused(409, "busy");
    // Dans un autre parcours, un autre tuteur.
    lea.tells(&other, "Bonjour.").await;
    gate.open();
    page.answered().await;
    let expected = ["tutor : ## Notion 1", "learner : Un.", "tutor : Je réfléchis."];
    assert_eq!(told(&lea.discussion(&course).await), expected, "le message refusé n'est pas gardé");
}

#[tokio::test]
async fn un_message_vide_ou_sans_cle_est_refuse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let messages = format!("/api/courses/{course}/messages");
    for wrong in [
        json!({ "text": " \n", "key": "a" }),
        json!({ "text": "Oui.", "key": "" }),
        json!({ "text": "Oui." }),
        json!({ "text": "Oui.", "key": "a", "autre": 1 }),
        json!("Oui."),
    ] {
        lea.post(&messages, wrong).await.refused(400, "invalid");
    }
    lea.post(&messages, json!({ "text": "x".repeat(2_000_000), "key": "a" })).await.refused(413, "invalid");
    assert_eq!(told(&lea.discussion(&course).await), ["tutor : ## Notion 1"]);
}
