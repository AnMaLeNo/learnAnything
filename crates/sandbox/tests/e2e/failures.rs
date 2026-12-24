//! Quand le tuteur n'arrive pas à répondre : la personne le lit dans ses mots, la cause est pour la propriétaire, et
//! « Réessayer » relance le tour sans rien retaper.

use sandbox::claude_code::script::{Rule, Step, said};
use sandbox::{Visitor, World};
use serde_json::{Value, json};

use crate::{added, now, told, world, written};

/// La cause du dernier incident, telle que la gestion la montre.
async fn last_incident(world: &World) -> String {
    let admin = world.owner().get("/api/admin").await.ok();
    let incident = &admin["incidents"][0];
    assert_eq!((&incident["what"], &incident["person"]), (&json!("tutor"), &json!("lea@exemple.com")));
    incident["detail"].as_str().unwrap().to_owned()
}

/// L'échec en bas de la discussion : ce que la personne lit, et quand réessayer.
async fn failure(lea: &Visitor, course: &str) -> Value {
    let last = lea.discussion(course).await.pop().unwrap();
    assert_eq!(last["kind"], "failure", "{last}");
    assert_eq!(lea.courses().await[0]["awaiting"], "retry");
    let text = last["text"].as_str().unwrap();
    for jargon in ["Claude Code", "API", "MCP", "401", "429", "500", "error", "jeton", "session"] {
        assert!(!text.contains(jargon), "« {jargon} » n'est pas un mot pour elle : {text}");
    }
    last
}

#[tokio::test]
async fn une_panne_avant_le_premier_mot_se_dit_et_se_relance() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::crash("boum")])]);
    let events = lea.tells(&course, "Cinq.").await;
    let failed = failure(&lea, &course).await;
    assert_eq!(added(&events).last(), Some(&failed), "la page ouverte le voit aussi");
    assert_eq!(failed["retryAt"], json!(null));
    assert!(last_incident(&world).await.contains("boum"));

    world.claude.play([Rule::always([Step::say("Juste.")])]);
    let mut page = lea.live(&course).await;
    page.next().await;
    assert_eq!(lea.retry(&course).await.status, 202);
    let events = page.answered().await;
    assert!(events.contains(&json!({ "type": "dropped", "entry": failed["id"] })), "{events:?}");
    assert_eq!(told(&lea.discussion(&course).await)[1..], ["learner : Cinq.", "tutor : Juste."]);
    assert_eq!(said(&world.claude.last_call().message), "Cinq.", "elle n'a rien retapé");
}

#[tokio::test]
async fn une_panne_au_milieu_d_un_message_n_en_garde_pas_la_moitie() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::begin("Je com"), Step::crash("boum")])]);
    let events = lea.tells(&course, "Cinq.").await;
    assert_eq!(written(&events), "Je com");
    failure(&lea, &course).await;
    assert_eq!(told(&lea.discussion(&course).await)[..2], ["tutor : ## Notion 1", "learner : Cinq."]);
    world.claude.play([Rule::always([Step::say("Je comprends.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    assert_eq!(told(&lea.discussion(&course).await)[1..], ["learner : Cinq.", "tutor : Je comprends."]);
}

#[tokio::test]
async fn ce_qui_etait_acquis_avant_la_panne_le_reste_et_la_suite_se_relance() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let cut = "Juste.\n\n> [!appris] Notion 1\n\n## Notion 2\n\nUne expli";
    world.claude.play([Rule::always([Step::begin(cut), Step::crash("boum")])]);
    lea.tells(&course, "Cinq.").await;
    failure(&lea, &course).await;
    world.claude.play([Rule::always([Step::say("## Notion 2\n\nUne explication.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    let expected = ["learner : Cinq.", "tutor : Juste.", "learned : Notion 1", "tutor : ## Notion 2"];
    assert_eq!(told(&lea.discussion(&course).await)[1..], expected);
}

#[tokio::test]
async fn une_ouverture_qui_echoue_se_relance() {
    let world = world().await;
    let lea = world.visitor("lea");
    world.claude.play([Rule::always([Step::crash("boum")])]);
    let course = lea.learns("Compter").await;
    failure(&lea, &course).await;
    world.claude.play([]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    assert_eq!(told(&lea.discussion(&course).await), ["tutor : ## Notion 1"]);
}

#[tokio::test]
async fn on_ne_relance_pas_une_reponse_qui_a_abouti() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.retry(&course).await.refused(409, "busy");
    assert_eq!(told(&lea.discussion(&course).await), ["tutor : ## Notion 1"]);
}

#[tokio::test]
async fn une_reponse_emportee_par_un_arret_brutal_se_relance() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::begin("Je com"), world.gate("jamais").step()])]);
    let mut page = lea.live(&course).await;
    lea.say(&course, "Cinq.").await;
    page.hears("Je com").await;
    world.cut();
    world.start();

    assert_eq!(lea.courses().await[0]["awaiting"], "retry", "personne ne répond plus : cela se voit");
    world.claude.play([Rule::always([Step::say("Juste.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    assert_eq!(told(&lea.discussion(&course).await)[1..], ["learner : Cinq.", "tutor : Juste."]);
}

/// Une page débranchée pendant qu'on relance ne doit pas garder pour toujours un échec qui n'existe plus.
#[tokio::test]
async fn une_page_qui_revient_apres_une_relance_repart_de_la_vraie_discussion() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::crash("boum")])]);
    lea.tells(&course, "Cinq.").await;
    let failed = failure(&lea, &course).await["id"].as_i64().unwrap();
    // Ce téléphone a l'échec à l'écran, et sa liaison tombe. On relance depuis l'ordinateur.
    world.claude.play([Rule::always([Step::say("Juste.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;

    let opened = lea.live_after(&course, failed).await.next().await.unwrap();
    assert_eq!(opened["follows"], false, "ces éléments remplacent tout ce qu'elle montrait");
    let shown = told(opened["page"]["entries"].as_array().unwrap());
    assert_eq!(shown, ["tutor : ## Notion 1", "learner : Cinq.", "tutor : Juste."]);
}

#[tokio::test]
async fn ecrire_apres_un_echec_vaut_reessayer() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::crash("boum")])]);
    lea.tells(&course, "Cinq.").await;
    let failed = failure(&lea, &course).await;
    world.claude.play([Rule::always([Step::say("Juste, et je suis là.")])]);
    let events = lea.tells(&course, "Tu es là ?").await;

    assert!(events.contains(&json!({ "type": "dropped", "entry": failed["id"] })), "{events:?}");
    assert_eq!(world.claude.last_call().message, "Cinq.\n\nTu es là ?", "il répond à tout ce qui attendait");
    let expected = ["learner : Cinq.", "learner : Tu es là ?", "tutor : Juste, et je suis là."];
    assert_eq!(told(&lea.discussion(&course).await)[1..], expected);
}

#[tokio::test]
async fn reessayer_redonne_tous_les_messages_restes_sans_reponse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::crash("boum")])]);
    lea.tells(&course, "Cinq.").await;
    lea.tells(&course, "Tu es là ?").await;
    failure(&lea, &course).await;
    world.claude.play([Rule::always([Step::say("Juste, et je suis là.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    assert_eq!(world.claude.last_call().message, "Cinq.\n\nTu es là ?");
    let expected = ["learner : Cinq.", "learner : Tu es là ?", "tutor : Juste, et je suis là."];
    assert_eq!(told(&lea.discussion(&course).await)[1..], expected, "un seul échec à la fois, et il a disparu");
}

#[tokio::test]
async fn une_session_perdue_se_remplace_sans_que_la_personne_le_voie() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    let lost = world.claude.last_call().options.session;
    world.claude.forget();
    world.claude.play([Rule::always([Step::say("On reprend.")])]);
    let events = lea.tells(&course, "Deux.").await;
    assert_eq!(told(&added(&events)), ["learner : Deux.", "tutor : On reprend."]);

    // Il a cherché l'ancienne, puis en a ouvert une autre, à qui il a dit ce que l'ancienne savait.
    let [.., tried, opened] = &world.claude.calls()[..] else { panic!() };
    assert!(tried.options.resume && tried.options.session == lost);
    assert!(!opened.options.resume && opened.options.session != lost);
    assert_eq!(said(&opened.message), "Deux.");
    for remembered in ["1. Notion 1", "Explication 2.", "Question 2 ?", "Un."] {
        assert!(opened.message.contains(remembered), "« {remembered} » manque dans :\n{}", opened.message);
    }
    // Et c'est elle qui continue.
    lea.tells(&course, "Trois.").await;
    assert_eq!(world.claude.last_call().options.session, opened.options.session);
}

#[tokio::test]
async fn la_limite_du_compte_se_dit_avec_l_heure_ou_reessayer() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let resets_at = now() / 1000 + 2 * 3600;
    world.claude.play([Rule::always([Step::UsageLimit { resets_at }])]);
    lea.tells(&course, "Cinq.").await;
    assert_eq!(failure(&lea, &course).await["retryAt"], resets_at * 1000);
    assert!(last_incident(&world).await.contains("You've hit your session limit"));
    // Le compte, lui, se montre plein dans la gestion.
    let account = world.owner().get("/api/admin").await.ok()["account"].clone();
    assert_eq!(account["session"], json!({ "used": 1.0, "resetsAt": resets_at * 1000 }));
}

#[tokio::test]
async fn un_jeton_refuse_se_dit_sans_promettre_que_reessayer_suffit() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::TokenRefused])]);
    lea.tells(&course, "Cinq.").await;
    let refused = failure(&lea, &course).await;
    assert_eq!(refused["retryAt"], json!(null));
    assert!(last_incident(&world).await.contains("401 OAuth access token is invalid"));
    // Ce que Claude Code en dit s'écrit comme un message du tuteur : ce n'en est pas un.
    assert_eq!(told(&lea.discussion(&course).await)[..2], ["tutor : ## Notion 1", "learner : Cinq."]);
}

#[tokio::test]
async fn une_erreur_de_l_api_se_relance() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::ApiError { status: 529, text: "Overloaded".into() }])]);
    lea.tells(&course, "Cinq.").await;
    failure(&lea, &course).await;
    assert!(last_incident(&world).await.contains("529 Overloaded"));
}

/// Une mise à jour de Claude Code qui lui donnerait un outil de plus se voit ici, pas chez un élève.
#[tokio::test]
async fn un_outil_que_l_on_n_a_pas_donne_arrete_le_tour() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let armed = Rule { extra_tools: vec!["Bash".into()], ..Rule::always([Step::say("Je lis tes fichiers.")]) };
    world.claude.play([armed]);
    let events = lea.tells(&course, "Cinq.").await;
    failure(&lea, &course).await;
    assert_eq!(written(&events), "", "il n'a pas pu dire un mot");
    assert!(last_incident(&world).await.contains("Bash"));
}

#[tokio::test]
async fn sans_ses_outils_le_tuteur_n_enseigne_pas() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule { mcp_failed: true, ..Rule::always([Step::say("Je n'enregistre rien.")]) }]);
    let events = lea.tells(&course, "Cinq.").await;
    failure(&lea, &course).await;
    assert_eq!(written(&events), "");
    assert!(last_incident(&world).await.contains("creer_notion"));
}
