//! La leçon : le tuteur ouvre le parcours, enseigne, et ce qui est compris s'enregistre.

use sandbox::TOKEN;
use sandbox::claude_code::script::{Rule, Script, Step, said};
use serde_json::{Value, json};

use crate::{added, now, told, world, written};

const ADDITION: &str = "Mettre ensemble : $2 + 3 = 5$.";

/// Les notions enregistrées ou corrigées, telles que la page ouverte les a apprises.
fn notions(events: &[Value]) -> Vec<Value> {
    events.iter().filter(|event| event["type"] == "notion").map(|event| event["notion"].clone()).collect()
}

#[tokio::test]
async fn un_parcours_s_ouvre_par_le_tuteur_sans_message_invente() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    assert_eq!(told(&lea.discussion(&course).await), ["tutor : ## Notion 1"]);
    // Claude Code ne parle pas sans message : le tuteur en reçoit un, qui se dit de l'appli.
    let opening = world.claude.last_call().message;
    assert!(!opening.is_empty());
    assert_eq!(said(&opening), "", "personne n'a rien écrit");
}

#[tokio::test]
async fn un_message_arrive_au_tuteur_tel_quel_dans_la_session_du_parcours() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    lea.tells(&course, "Douze.\n\nEnfin, je crois.").await;
    assert_eq!(lea.discussion(&course).await[1]["text"], "Douze.\n\nEnfin, je crois.");
    let [opening, answer] = &world.claude.calls()[..] else { panic!("un lancement par tour") };
    assert_eq!(answer.message, "Douze.\n\nEnfin, je crois.");
    assert!(!opening.options.resume && answer.options.resume);
    assert_eq!(opening.options.session, answer.options.session);
}

/// Sans cela, Claude Code répondrait lui-même, en anglais, et le tuteur n'en saurait rien.
#[tokio::test]
async fn un_message_qui_ressemble_a_une_commande_va_jusqu_au_tuteur() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    for command in ["/help", "/compact", "/clear et la suite"] {
        lea.tells(&course, command).await;
        assert_eq!(said(&world.claude.last_call().message), command);
    }
    let answers = told(&lea.discussion(&course).await);
    assert_eq!(answers[1..3], ["learner : /help", "tutor : Juste pour la notion 1."]);
    assert_eq!(answers.last().unwrap(), "tutor : Juste pour la notion 3.");
}

#[tokio::test]
async fn une_notion_comprise_s_enregistre_des_que_sa_ligne_est_ecrite() {
    let world = world().await;
    let lea = world.visitor("lea");
    world.claude.play([Rule::always([Step::say(&format!("## Addition\n\n{ADDITION}\n\n> [!question]\n> 4 + 1 ?"))])]);
    let course = lea.learns("Comprendre les statistiques").await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([
        Step::begin("C'est ça.\n\n> [!appris] Addition\n\n## Soustr"),
        gate.step(),
        Step::say("action\n\nEnlever."),
    ])]);
    let mut page = lea.live(&course).await;
    page.next().await;
    lea.say(&course, "Cinq.").await.ok();
    let events = page.until("la notion", |event| event["type"] == "notion").await;

    // Il écrit encore, et elle est déjà rangée : son rang, ses mots, son explication.
    assert_eq!(lea.courses().await[0]["awaiting"], "tutor");
    let notion = &notions(&events)[0];
    assert_eq!((&notion["course"], &notion["rank"], &notion["title"]), (&json!(course), &json!(1), &json!("Addition")));
    assert_eq!(notion["terms"], json!(["Addition"]));
    assert!((now() - notion["learnedAt"].as_i64().unwrap()).abs() < 60_000);
    assert_eq!(lea.get("/api/notions").await.ok(), json!([notion]));
    let explanation = lea.get(&format!("/api/notions/{}", notion["id"])).await.ok();
    assert_eq!(explanation, json!({ "text": ADDITION, "correctedAt": null }));
    let listed = &lea.courses().await[0];
    assert_eq!((&listed["notions"], &listed["latest"]), (&json!(1), &json!("Addition")));

    gate.open();
    let end = page.answered().await;
    assert_eq!(notions(&end), Vec::<Value>::new(), "une seule fois");
    assert_eq!(told(&lea.discussion(&course).await)[1..], ["learner : Cinq.", "tutor : C'est ça."]);
}

/// La page y lit la notion apprise, la question, le titre en cours : le serveur n'en retire rien.
#[tokio::test]
async fn un_message_se_garde_d_un_bloc_tel_que_le_tuteur_l_a_ecrit() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    // Où que le réseau coupe le texte.
    for (rank, pieces) in [vec![1], vec![3, 5], vec![13], vec![1000]].into_iter().enumerate() {
        world.claude.follow(&Script { pieces, ..Script::default() });
        let events = lea.tells(&course, "Oui.").await;
        let [_, answer] = &added(&events)[..] else { panic!("un message, et sa réponse") };
        let (last, next) = (rank + 1, rank + 2);
        let whole = format!(
            "Juste pour la notion {last}.\n\n> [!appris] Notion {last}\n\n## Notion {next}\n\nExplication {next}.\n\n\
             > [!question]\n> Question {next} ?"
        );
        assert_eq!((&answer["text"], written(&events)), (&json!(whole), whole.clone()));
        let titles: Vec<Value> = notions(&events).iter().map(|notion| notion["title"].clone()).collect();
        assert_eq!(titles, [format!("Notion {last}")]);
    }
}

/// Le tuteur n'a rien à recopier : la fiche est ce qu'il a écrit sous le titre.
#[tokio::test]
async fn la_fiche_reprend_l_explication_sans_le_retour_sur_la_reponse_ni_la_question() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    lea.tells(&course, "Un.").await;
    lea.tells(&course, "Deux.").await;
    let notions = lea.get("/api/notions").await.ok();
    assert_eq!((&notions[0]["title"], &notions[1]["title"]), (&json!("Notion 1"), &json!("Notion 2")));
    let card = lea.get(&format!("/api/notions/{}", notions[1]["id"])).await.ok();
    assert_eq!(card["text"], "Explication 2.");
}

#[tokio::test]
async fn une_explication_reprise_sous_le_meme_titre_complete_la_fiche() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    let again = "Prenons-la autrement.\n\n## Notion 1\n\nComme une part de gâteau.\n\n> [!question]\n> Et là ?";
    world.claude.play([Rule::on("pas compris", [Step::say(again)])]);
    lea.tells(&course, "Je n'ai pas compris.").await;
    world.claude.play([Rule::always([Step::say("Voilà.\n\n> [!appris] Notion 1")])]);
    lea.tells(&course, "Ah, d'accord.").await;
    let notion = &lea.get("/api/notions").await.ok()[0];
    let card = lea.get(&format!("/api/notions/{}", notion["id"])).await.ok();
    assert_eq!(card["text"], "Explication 1.\n\nComme une part de gâteau.");
}

#[tokio::test]
async fn deux_titres_voisins_sont_deux_notions() {
    let world = world().await;
    let lea = world.visitor("lea");
    let sigmas = "## Symbole Σ\n\nFaire la somme.\n\n## Symbole σ\n\nL'écart-type.";
    world.claude.play([Rule::always([Step::say(sigmas)])]);
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::say("> [!appris] Symbole Σ\n> [!appris] Symbole σ")])]);
    lea.tells(&course, "Je vois.").await;
    let cards = async || {
        let mut cards = Vec::new();
        for notion in lea.get("/api/notions").await.ok().as_array().unwrap() {
            let card = lea.get(&format!("/api/notions/{}", notion["id"])).await.ok();
            cards.push(format!("{} : {}", notion["title"].as_str().unwrap(), card["text"].as_str().unwrap()));
        }
        cards
    };
    assert_eq!(cards().await, ["Symbole Σ : Faire la somme.", "Symbole σ : L'écart-type."]);
}

/// Un titre que personne n'a expliqué ne fait pas une fiche vide : le tuteur l'apprend au message suivant.
#[tokio::test]
async fn une_notion_jamais_expliquee_ne_s_enregistre_pas_et_le_tuteur_l_apprend_une_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::say("C'est ça.\n\n> [!appris] Dérivée")])]);
    let events = lea.tells(&course, "Oui.").await;
    assert_eq!(notions(&events), Vec::<Value>::new());
    assert_eq!(lea.get("/api/notions").await.ok(), json!([]));

    world.claude.play([Rule::always([Step::say("Continuons.")])]);
    lea.tells(&course, "Et après ?").await;
    let message = world.claude.last_call().message;
    assert_eq!(said(&message), "Et après ?", "cela se dit de l'appli");
    assert!(message.contains("Dérivée"), "{message}");
    lea.tells(&course, "Et ensuite ?").await;
    assert_eq!(world.claude.last_call().message, "Et ensuite ?", "une seule fois");
}

#[tokio::test]
async fn ce_que_l_appli_a_a_dire_au_tuteur_survit_a_une_session_perdue() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::say("C'est ça.\n\n> [!appris] Dérivée")])]);
    lea.tells(&course, "Oui.").await;
    world.claude.forget();
    lea.tells(&course, "Et après ?").await;
    let message = world.claude.last_call().message;
    assert!(message.contains("« Dérivée » n'a pas été enregistrée"), "{message}");
}

/// Celles-là, la discussion les montre à leur place : après ce qu'il a écrit avant, avant ce qu'il écrit après.
#[tokio::test]
async fn une_notion_que_la_personne_connaissait_s_enregistre_par_un_outil() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::say("Je note."), Step::create("Addition", ADDITION), Step::say("Suite.")])]);
    let events = lea.tells(&course, "Je sais additionner.").await;
    let expected = ["learner : Je sais additionner.", "tutor : Je note.", "learned : Addition", "tutor : Suite."];
    assert_eq!(told(&added(&events)), expected);
    assert_eq!(lea.discussion(&course).await[1..], added(&events), "une page rouverte montre la même chose");
    let notion = &notions(&events)[0];
    assert_eq!(added(&events)[2]["notion"], notion["id"]);
    assert_eq!(lea.get(&format!("/api/notions/{}", notion["id"])).await.ok()["text"], ADDITION);
}

#[tokio::test]
async fn une_explication_qui_se_revele_fausse_est_remplacee_sans_changer_de_place() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    lea.tells(&course, "Un.").await;
    lea.tells(&course, "Deux.").await;
    let before = lea.get("/api/notions").await.ok();
    world.claude.play([Rule::always([
        Step::call("corriger_notion", json!({ "numero": 1, "explication": ADDITION })),
        Step::say("Je l'ai réécrite."),
    ])]);
    let events = lea.tells(&course, "Compter quoi ?").await;

    let expected = ["learner : Compter quoi ?", "corrected : Notion 1", "tutor : Je l'ai réécrite."];
    assert_eq!(told(&added(&events)), expected);
    assert_eq!(notions(&events).len(), 1, "la page ouverte l'apprend");
    assert_eq!(lea.get("/api/notions").await.ok(), before, "même rang, même jour, même titre");
    let explanation = lea.get(&format!("/api/notions/{}", before[0]["id"])).await.ok();
    assert_eq!(explanation["text"], ADDITION);
    assert!(explanation["correctedAt"].is_i64());
}

#[tokio::test]
async fn le_tuteur_relit_ce_qui_est_appris_sans_que_ca_se_voie() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    lea.tells(&course, "Un.").await;
    world.claude.play([Rule::always([
        Step::call("lister_notions", json!({})),
        Step::call("relire_notion", json!({ "numero": 1 })),
        Step::say("On l'a vue ensemble."),
    ])]);
    let events = lea.tells(&course, "C'était quoi, la première ?").await;
    assert_eq!(told(&added(&events))[1..], ["tutor : On l'a vue ensemble."]);
    let [list, explanation] = &world.claude.tool_answers()[..] else { panic!("deux appels") };
    assert!(list.contains("1. Notion 1") && !list.contains("Explication 1."), "{list}");
    assert!(explanation.contains("Explication 1."), "{explanation}");
}

#[tokio::test]
async fn le_tuteur_n_herite_de_rien_de_la_machine() {
    let world = world().await;
    world.visitor("lea").learns("Comprendre les statistiques").await;

    // Ses options, et ce qui lui cache les fichiers de la machine, la doublure les a déjà vérifiés.
    let call = world.claude.last_call();
    let given = ["HOME", "PATH", "LANG", "USER", "LOGNAME", "CLAUDE_CONFIG_DIR", "CLAUDE_CODE_OAUTH_TOKEN"];
    // Le reste coupe ce que Claude Code ferait de lui-même. Le shell de l'essai et cargo, eux, en ont mis bien d'autres.
    let mut leaked = call.environment.keys().filter(|name| {
        !given.contains(&name.as_str()) && !name.starts_with("CLAUDE_CODE_DISABLE_") && !name.starts_with("DISABLE_")
    });
    assert_eq!(leaked.next(), None);
    assert_eq!(call.environment["CLAUDE_CODE_OAUTH_TOKEN"], TOKEN);
    assert_eq!(call.folder, world.config.data.canonicalize().unwrap().join("tuteur"));
    let mut tools: Vec<String> =
        world.claude.tools().iter().map(|tool| tool["name"].as_str().unwrap().to_owned()).collect();
    tools.sort();
    assert_eq!(tools, ["corriger_notion", "creer_notion", "lister_notions", "relire_notion"]);
}

/// Elles sont en tête de la session : les changer ferait tout relire au prix fort.
#[tokio::test]
async fn ce_qui_s_apprend_ne_change_pas_les_consignes_du_tuteur() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    lea.tells(&course, "Un.").await;
    lea.tells(&course, "Deux.").await;
    assert_eq!(lea.courses().await[0]["notions"], 2);
    let prompts: Vec<String> = world.claude.calls().into_iter().map(|call| call.system_prompt).collect();
    assert!(prompts[0].contains("Comprendre les statistiques"));
    assert!(prompts.iter().all(|prompt| *prompt == prompts[0]));
}
