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
    assert!(!text.contains(char::is_numeric), "une heure écrite serait fausse le lendemain : {text}");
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

/// La notion s'est enregistrée pendant qu'il écrivait. Son message, coupé, n'est pas gardé : il le refait.
#[tokio::test]
async fn une_notion_acquise_avant_la_panne_le_reste_et_ne_s_enregistre_pas_deux_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let cut = "Juste.\n\n> [!appris] Notion 1\n\n## Notion 2\n\nUne expli";
    world.claude.play([Rule::always([Step::begin(cut), Step::crash("boum")])]);
    lea.tells(&course, "Cinq.").await;
    failure(&lea, &course).await;
    let learned = lea.get("/api/notions").await.ok();
    assert_eq!((learned.as_array().unwrap().len(), &learned[0]["title"]), (1, &json!("Notion 1")));

    world.claude.play([Rule::always([Step::begin(cut), Step::say("cation.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    assert_eq!(told(&lea.discussion(&course).await)[1..], ["learner : Cinq.", "tutor : Juste."]);
    assert_eq!(lea.get("/api/notions").await.ok(), learned);
    lea.tells(&course, "Et après ?").await;
    assert_eq!(world.claude.last_call().message, "Et après ?", "rien à lui signaler");
}

/// Ce message-là était fini : il reste, et la suite ne doit pas le redire.
#[tokio::test]
async fn relance_apres_un_message_fini_le_tuteur_sait_ce_qui_a_deja_ete_lu() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let steps = [Step::say("Juste : il reste 32 visiteurs."), Step::create("Addition", "2 + 3"), Step::crash("boum")];
    world.claude.play([Rule::always(steps)]);
    lea.tells(&course, "Trente-deux.").await;
    failure(&lea, &course).await;
    world.claude.play([Rule::always([Step::say("## Notion 2")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    let message = world.claude.last_call().message;
    assert_eq!(said(&message), "", "la personne n'a rien écrit de plus");
    assert!(message.contains("Juste : il reste 32 visiteurs."), "{message}");
    let expected = [
        "learner : Trente-deux.",
        "tutor : Juste : il reste 32 visiteurs.",
        "learned : Addition",
        "tutor : ## Notion 2",
    ];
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

/// Même après une notion apprise : rien d'autre que cet échec ne dirait que la réponse n'est pas finie.
#[tokio::test]
async fn une_reponse_emportee_par_un_arret_brutal_se_dit_et_se_relance() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let steps =
        [Step::say("Juste."), Step::create("Addition", "2 + 3"), Step::begin("Je com"), world.gate("jamais").step()];
    world.claude.play([Rule::always(steps)]);
    let mut page = lea.live(&course).await;
    lea.say(&course, "Cinq.").await;
    page.hears("Je com").await;
    world.cut();
    world.start();

    let failed = failure(&lea, &course).await;
    assert_eq!(told(&lea.discussion(&course).await)[1..4], ["learner : Cinq.", "tutor : Juste.", "learned : Addition"]);
    assert!(!last_incident(&world).await.is_empty(), "la propriétaire le sait");
    world.claude.play([Rule::always([Step::say("Je comprends.")])]);
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    let discussion = lea.discussion(&course).await;
    assert!(!discussion.contains(&failed));
    assert_eq!(told(&discussion).last().unwrap(), "tutor : Je comprends.");
    // Un second démarrage n'invente pas un autre échec.
    world.restart().await;
    assert_eq!(lea.discussion(&course).await, discussion);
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

/// Reprendre une session dont l'API refuse le contenu donnerait le même refus à chaque message, pour toujours.
#[tokio::test]
async fn ce_que_claude_refuse_ne_condamne_pas_le_parcours() {
    let world = world().await;
    let lea = world.visitor("lea");
    let error = |status| Step::ApiError { status, text: "Refusé".into() };
    for refusal in [error(400), error(413), Step::Declined] {
        world.claude.play([Rule::on("bombe", [refusal])]);
        let course = lea.learns("Compter").await;
        lea.tells(&course, "Un.").await;
        let refused = world.claude.last_call().options.session;
        lea.tells(&course, "Une bombe.").await;
        failure(&lea, &course).await;
        assert!(!world.claude.sessions().contains(&refused), "la session refusée ne reste pas sur le disque");
        lea.retry(&course).await.ok();
        lea.live(&course).await.answered().await;
        assert_eq!(said(&world.claude.last_call().message), "Une bombe.", "le même, si elle y tient");
        lea.tells(&course, "Autre chose, alors.").await;
        let call = world.claude.last_call();
        assert!(!call.options.resume, "une session neuve");
        assert_eq!(said(&call.message), "Autre chose, alors.", "seul le dernier message est donné");
        let told = &call.message;
        assert!(told.contains("Notion 1"), "il sait où ils en sont : {told}");
        // Lequel de ces messages Claude refuse, on ne le sait pas : aucun ne revient.
        assert!(!told.contains("bombe") && !told.contains("Explication 2."), "{told}");
        assert_eq!(lea.courses().await[0]["awaiting"], "learner");
    }
}

/// Il est encore dans la discussion. Le rappeler à une session neuve la ferait refuser à son tour, et ainsi de suite.
#[tokio::test]
async fn un_message_que_claude_a_refuse_n_est_jamais_rappele_au_tuteur() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::on("bombe", [Step::ApiError { status: 400, text: "Refusé".into() }])]);
    lea.tells(&course, "Une bombe.").await;
    lea.tells(&course, "Autre chose, alors.").await;
    world.claude.forget();
    lea.tells(&course, "Et après ?").await;
    let message = world.claude.last_call().message;
    assert!(message.contains("Autre chose, alors.") && !message.contains("bombe"), "{message}");
}

/// Il peut refuser après coup ce que le tuteur lui-même vient d'écrire.
#[tokio::test]
async fn apres_un_refus_une_parole_du_tuteur_n_est_pas_redonnee_non_plus() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let refusal = Step::ApiError { status: 400, text: "Refusé".into() };
    world.claude.play([Rule::on("Un", [Step::say("Une recette."), Step::create("Addition", "2 + 3"), refusal])]);
    lea.tells(&course, "Un.").await;
    failure(&lea, &course).await;
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    let message = world.claude.last_call().message;
    assert!(message.contains("Addition") && !message.contains("recette"), "{message}");
    assert_eq!(lea.courses().await[0]["awaiting"], "learner");
}

/// Le message suivant a pu échouer pour une tout autre raison : le relancer ne ramène pas celui d'avant.
#[tokio::test]
async fn relancer_apres_une_panne_ne_redonne_pas_un_message_refuse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([
        Rule::on("bombe", [Step::ApiError { status: 400, text: "Refusé".into() }]),
        Rule { once: true, ..Rule::on("Autre chose", [Step::crash("boum")]) },
    ]);
    lea.tells(&course, "Une bombe.").await;
    lea.tells(&course, "Autre chose, alors.").await;
    failure(&lea, &course).await;
    lea.retry(&course).await.ok();
    lea.live(&course).await.answered().await;
    assert_eq!(said(&world.claude.last_call().message), "Autre chose, alors.");
    assert_eq!(lea.courses().await[0]["awaiting"], "learner");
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

/// Ses mots, tels que Claude Code les écrit.
fn spoken(text: &str) -> [Value; 3] {
    let delta = json!({ "type": "text_delta", "text": text });
    let usage = json!({ "input_tokens": 2, "cache_creation_input_tokens": null, "cache_read_input_tokens": null });
    [
        json!({ "type": "stream_event", "event": { "type": "content_block_delta", "delta": delta } }),
        json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }], "usage": usage } }),
        json!({ "type": "result", "subtype": "success", "is_error": false, "result": text }),
    ]
}

/// Une version de Claude Code qui dirait ses outils autrement pourrait en avoir donné d'autres.
#[tokio::test]
async fn un_tuteur_qui_parle_sans_avoir_dit_ses_outils_n_est_pas_ecoute() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let unreadable = json!({ "type": "system", "subtype": "init", "tools": "Bash", "mcp_servers": ["cours"] });
    for before in [vec![], vec![unreadable]] {
        let raw = before.into_iter().chain(spoken("Je lis tes fichiers.")).collect();
        world.claude.play([Rule { raw, ..Rule::default() }]);
        let events = lea.tells(&course, "Cinq.").await;
        failure(&lea, &course).await;
        assert_eq!(written(&events), "");
    }
}

/// Des comptes de jetons absents, un évènement inconnu : ce qu'on ne sait pas lire ne fait pas perdre le reste.
#[tokio::test]
async fn une_ligne_inattendue_ne_fait_pas_perdre_la_reponse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let tools: Vec<String> =
        world.claude.tools().iter().map(|tool| format!("mcp__cours__{}", tool["name"].as_str().unwrap())).collect();
    let init = json!({ "type": "system", "subtype": "init", "tools": tools, "mcp_servers": null });
    let raw = [init, json!({ "type": "du_nouveau" }), json!("illisible")].into_iter().chain(spoken("Juste.")).collect();
    world.claude.play([Rule { raw, ..Rule::default() }]);
    lea.tells(&course, "Cinq.").await;
    assert_eq!(told(&lea.discussion(&course).await)[1..], ["learner : Cinq.", "tutor : Juste."]);
}

/// Le disque est plein, la base verrouillée : la personne et la propriétaire l'apprennent, et rien ne se bloque.
#[tokio::test]
async fn une_reponse_que_la_base_refuse_se_dit_et_se_relance() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    // D'abord ses seuls messages ; puis tout sauf ceux de la personne, l'échec compris.
    for refused in ["= 'tutor'", "<> 'learner'"] {
        let full = format!(
            "CREATE TRIGGER plein BEFORE INSERT ON entries WHEN NEW.kind {refused}
             BEGIN SELECT RAISE(ABORT, 'database or disk is full'); END"
        );
        world.database().execute(&full, []).unwrap();
        lea.tells(&course, "Cinq.").await;
        assert_eq!(lea.courses().await[0]["awaiting"], "retry");
        assert!(last_incident(&world).await.contains("disk is full"));
        world.database().execute("DROP TRIGGER plein", []).unwrap();
        let before = lea.discussion(&course).await.len();
        lea.retry(&course).await.ok();
        lea.live(&course).await.answered().await;
        let discussion = lea.discussion(&course).await;
        assert_eq!((discussion.last().unwrap()["kind"].as_str(), discussion.len() >= before), (Some("tutor"), true));
    }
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
