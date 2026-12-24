//! Le flux d'un parcours : un état à l'ouverture, puis ce qui arrive.

use learnanything::DATABASE;
use learnanything::api::Content;
use learnanything::store::Store;
use sandbox::claude_code::script::{Rule, Step};
use serde_json::{Value, json};

use crate::shown::Shown;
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
    let steps =
        [Step::say("C'est ça.\n\n> [!appris] Notion 1"), Step::create("Addition", "2 + 3"), Step::say("Suite.")];
    world.claude.play([Rule::always(steps)]);
    let (mut here, mut there) = (phone.live(&course).await, computer.live(&course).await);
    phone.say(&course, "Cinq.").await;
    here.next().await;
    there.next().await;
    let seen = here.answered().await;
    assert_eq!(told(&added(&seen)), ["learner : Cinq.", "tutor : C'est ça.", "learned : Addition", "tutor : Suite."]);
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

/// Une liaison coupée fait refaire sa demande à Claude Code : le texte arrive une deuxième fois, depuis le début.
#[tokio::test]
async fn un_message_recommence_ne_se_montre_ni_ne_se_garde_deux_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let gate = world.gate("suite");
    let whole = "C'est juste.\n\n> [!appris] Notion 1\n\n## Division\n\nPartager.";
    world.claude.play([Rule::always([
        Step::begin("C'est juste.\n\n> [!appris] Notion 1\n\n## Divi"),
        Step::Again,
        Step::begin("C'est juste.\n\n> [!app"),
        gate.step(),
        Step::say("ris] Notion 1\n\n## Division\n\nPartager."),
    ])]);
    let mut page = lea.live(&course).await;
    let mut events = vec![page.next().await.unwrap()];
    lea.say(&course, "Un.").await.ok();
    let cleared = |event: &Value| event["type"] == "turn" && event["turn"]["text"] == "";
    for what in ["le tour commence", "l'aperçu s'efface"] {
        events.extend(page.until(what, cleared).await);
    }
    events.extend(page.hears("[!app").await);
    let late = lea.live(&course).await.next().await.unwrap();
    assert_eq!(late["turn"]["text"], "C'est juste.\n\n> [!app", "une page qui arrive ne voit que le second");

    gate.open();
    let end = page.answered().await;
    let entry = end.iter().position(|event| event["type"] == "entry").unwrap();
    events.extend_from_slice(&end[..entry]);
    assert_eq!(Shown::after(&events).turn.as_deref(), Some(whole));
    assert_eq!(end[entry]["entry"]["text"], whole);
    let notions = lea.get("/api/notions").await.ok();
    assert_eq!(notions.as_array().unwrap().len(), 1, "déclarée deux fois, enregistrée une");
}

/// La demande peut aussi être refaite sans flux : le message arrive d'un bloc, et n'est pas la suite de ce qu'on voyait.
#[tokio::test]
async fn a_la_fin_c_est_le_message_entier_qui_fait_foi() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let whole = "Il en reste 32.\n\n> [!appris] Notion 1";
    world.claude.play([Rule::always([Step::begin("Presque : "), Step::Whole(whole.into())])]);
    let events = lea.tells(&course, "Trente-deux.").await;
    assert_eq!(added(&events)[1]["text"], whole);
    assert_eq!(lea.discussion(&course).await[2]["text"], whole);
    assert_eq!(lea.get("/api/notions").await.ok()[0]["title"], "Notion 1");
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

/// Un onglet oublié, une page qui se rebranche sans fin : personne n'occupe le serveur à lui seul.
#[tokio::test]
async fn au_dela_de_vingt_pages_ouvertes_la_plus_ancienne_se_debranche() {
    let world = world().await;
    let (lea, noe) = (world.visitor("lea"), world.visitor("noe"));
    let (course, other) = (lea.learns("Compter").await, noe.learns("Lire").await);
    let mut his = noe.live(&other).await;
    his.next().await;
    let mut pages = Vec::new();
    for _ in 0..21 {
        let mut page = lea.live(&course).await;
        page.next().await;
        pages.push(page);
    }
    assert_eq!(pages.remove(0).next().await, None);
    // Les vingt autres suivent toujours, et Noé a les siennes.
    lea.say(&course, "Un.").await.ok();
    noe.say(&other, "Un.").await.ok();
    for page in pages.iter_mut().chain([&mut his]) {
        page.answered().await;
    }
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
