//! Le flux d'un parcours : un état à l'ouverture, puis ce qui arrive.

use learnanything::DATABASE;
use learnanything::api::Content;
use learnanything::store::Store;
use sandbox::claude_code::script::{Rule, Step};
use serde_json::json;

use crate::{added, now, told, world, written};

#[tokio::test]
async fn une_page_ouverte_pendant_une_reponse_la_prend_en_cours() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("La moitié du mes"), gate.step(), Step::say("sage.")])]);

    let mut first = lea.live(&course).await;
    lea.say(&course, "Oui.").await;
    first.hears("La moitié du mes").await;
    assert_eq!(lea.courses().await[0]["awaiting"], "tutor");

    let mut second = lea.live(&course).await;
    let opened = second.next().await.unwrap();
    assert_eq!((&opened["type"], &opened["follows"]), (&json!("opened"), &json!(false)), "toujours le premier");
    assert_eq!(told(opened["page"]["entries"].as_array().unwrap()), ["tutor : ## Notion 1", "learner : Oui."]);
    assert_eq!(opened["turn"]["text"], "La moitié du mes");
    assert!((now() - opened["turn"]["since"].as_i64().unwrap()).abs() < 60_000);

    gate.open();
    for page in [&mut first, &mut second] {
        let end = page.answered().await;
        assert_eq!(written(&end), "sage.", "la suite, sans rien répéter");
        assert_eq!(told(&added(&end)), ["tutor : La moitié du message."]);
    }
    assert_eq!(lea.courses().await[0]["awaiting"], "learner");
}

#[tokio::test]
async fn deux_ecrans_ouverts_voient_la_meme_chose() {
    let world = world().await;
    let (phone, computer) = (world.visitor("lea"), world.visitor("lea"));
    let course = phone.learns("Compter").await;
    world.claude.play([Rule::always([Step::say("C'est ça.\n\n> [!appris] Notion 1\n\nSuite.")])]);
    let (mut here, mut there) = (phone.live(&course).await, computer.live(&course).await);
    phone.say(&course, "Cinq.").await;
    here.next().await;
    there.next().await;
    let seen = here.answered().await;
    assert_eq!(told(&added(&seen)), ["learner : Cinq.", "tutor : C'est ça.", "learned : Notion 1", "tutor : Suite."]);
    assert_eq!(there.answered().await, seen);
}

#[tokio::test]
async fn une_page_qui_se_rebranche_ne_perd_ni_ne_repete_rien() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let mut page = lea.live(&course).await;
    let opened = page.next().await.unwrap();
    let mut had = opened["page"]["entries"].as_array().unwrap().clone();

    // La liaison tombe ; pendant ce temps, un échange entier, puis une réponse en cours.
    drop(page);
    lea.tells(&course, "Un.").await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::say("Fini."), Step::begin("En cou"), gate.step(), Step::say("rs.")])]);
    let mut elsewhere = lea.live(&course).await;
    lea.say(&course, "Deux.").await;
    elsewhere.hears("En cou").await;

    let last = had.last().unwrap()["id"].as_i64().unwrap();
    let mut back = lea.live_after(&course, last).await;
    let state = back.next().await.unwrap();
    assert_eq!((&state["type"], &state["turn"]["text"]), (&json!("opened"), &json!("En cou")));
    assert_eq!(state["follows"], true, "à la suite de ce qu'elle avait");
    had.extend(state["page"]["entries"].as_array().unwrap().clone());
    gate.open();
    had.extend(added(&back.answered().await));
    assert_eq!(had, lea.discussion(&course).await);
}

#[tokio::test]
async fn une_page_a_jour_qui_se_rebranche_ne_recoit_que_son_etat() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let last = lea.discussion(&course).await.last().unwrap()["id"].as_i64().unwrap();
    let state = lea.live_after(&course, last).await.next().await.unwrap();
    assert_eq!((&state["page"]["entries"], &state["follows"]), (&json!([]), &json!(true)));
    assert_eq!(state["turn"], json!(null));
}

#[tokio::test]
async fn fermer_la_page_n_arrete_pas_la_reponse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("Jusqu'au "), gate.step(), Step::say("bout.")])]);
    let mut page = lea.live(&course).await;
    lea.say(&course, "Oui.").await;
    page.hears("Jusqu'au ").await;
    drop(page);
    gate.open();
    lea.live(&course).await.answered().await;
    assert_eq!(told(&lea.discussion(&course).await).last().unwrap(), "tutor : Jusqu'au bout.");
}

#[tokio::test]
async fn les_echanges_anciens_se_chargent_en_remontant() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let store = Store::open(&world.config.data.join(DATABASE)).unwrap();
    for i in 1..=150 {
        store.add_entry(&course, Content::Tutor { text: format!("Message {i}.") }, now()).unwrap();
    }

    let opened = lea.live(&course).await.next().await.unwrap();
    let mut shown = opened["page"]["entries"].as_array().unwrap().clone();
    assert_eq!(opened["page"]["earlier"], true);
    assert!(shown.len() < 151, "une page ne reçoit pas des mois de discussion d'un coup");
    assert_eq!(told(&shown).last().unwrap(), "tutor : Message 150.");
    let mut earlier = true;
    while earlier {
        let before = shown[0]["id"].as_i64().unwrap();
        let page = lea.get(&format!("/api/courses/{course}/entries?before={before}")).await.ok();
        earlier = page["earlier"].as_bool().unwrap();
        shown.splice(0..0, page["entries"].as_array().unwrap().clone());
    }
    let expected: Vec<String> = std::iter::once("tutor : ## Notion 1".into())
        .chain((1..=150).map(|i| format!("tutor : Message {i}.")))
        .collect();
    assert_eq!(told(&shown), expected);
}

/// C'est à son silence que la page reconnaît une liaison morte : elle attend douze secondes.
#[tokio::test]
async fn un_flux_sans_nouvelles_donne_un_signe_de_vie() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let mut page = lea.live(&course).await;
    page.next().await;
    let pulse = tokio::time::timeout(std::time::Duration::from_secs(12), page.pulse());
    assert!(pulse.await.expect("douze secondes de silence"), "le flux s'est fermé");
}
