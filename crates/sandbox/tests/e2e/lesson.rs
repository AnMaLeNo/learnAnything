//! La leçon : le tuteur ouvre le parcours, enseigne, et ce qui est compris s'enregistre.

use sandbox::TOKEN;
use sandbox::claude_code::script::{Rule, Script, Step, said};
use serde_json::{Value, json};

use crate::{added, now, told, world, written};

const ADDITION: &str = "Mettre ensemble : $2 + 3 = 5$.";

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

#[tokio::test]
async fn une_notion_comprise_s_enregistre_a_sa_place_entre_le_retour_et_la_suite() {
    let world = world().await;
    let lea = world.visitor("lea");
    world.claude.play([Rule::always([Step::say(&format!("## Addition\n\n{ADDITION}\n\n> [!question]\n> 4 + 1 ?"))])]);
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::say("C'est ça.\n\n> [!appris] Addition\n\n## Soustraction\n\nEnlever.")])]);
    let events = lea.tells(&course, "Cinq.").await;

    let expected = ["learner : Cinq.", "tutor : C'est ça.", "learned : Addition", "tutor : ## Soustraction"];
    assert_eq!(told(&added(&events)), expected);
    let discussion = lea.discussion(&course).await;
    assert_eq!(discussion[1..], added(&events), "une page rouverte montre la même chose");
    assert_eq!(
        (&discussion[2]["text"], &discussion[4]["text"]),
        (&json!("C'est ça."), &json!("## Soustraction\n\nEnlever."))
    );

    // La notion elle-même : reçue par la page ouverte, rangée dans le parcours, et son explication se relit.
    let notion = &events.iter().find(|event| event["type"] == "notion").unwrap()["notion"];
    assert_eq!((&notion["course"], &notion["rank"], &notion["title"]), (&json!(course), &json!(1), &json!("Addition")));
    assert_eq!((&notion["id"], &notion["terms"]), (&discussion[3]["notion"], &json!(["Addition"])));
    assert!((now() - notion["learnedAt"].as_i64().unwrap()).abs() < 60_000);
    assert_eq!(lea.get("/api/notions").await.ok(), json!([notion]));
    let explanation = lea.get(&format!("/api/notions/{}", notion["id"])).await.ok();
    assert_eq!(explanation, json!({ "text": ADDITION, "correctedAt": null }));
    let listed = &lea.courses().await[0];
    assert_eq!((&listed["notions"], &listed["latest"]), (&json!(1), &json!("Addition")));
}

/// Elle s'adresse à l'appli : la personne ne doit pas la voir passer, où que le réseau coupe le texte.
#[tokio::test]
async fn la_ligne_qui_enregistre_une_notion_ne_se_montre_jamais() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    for (rank, pieces) in [vec![1], vec![2], vec![3, 5], vec![7], vec![13], vec![1000]].into_iter().enumerate() {
        world.claude.follow(&Script { pieces, ..Script::default() });
        let events = lea.tells(&course, "Oui.").await;
        // Ce qu'une page a sous les yeux après chaque évènement.
        let mut shown = String::new();
        for event in &events {
            match event["type"].as_str() {
                Some("text") => shown += event["text"].as_str().unwrap(),
                Some("entry") => shown.clear(),
                _ => {}
            }
            let line = shown.lines().last().unwrap_or_default();
            assert!(!line.contains("[!a"), "« {line} » s'est vu");
        }
        let entries = added(&events);
        let last = rank + 1;
        assert_eq!(
            told(&entries)[1..3],
            [format!("tutor : Juste pour la notion {last}."), format!("learned : Notion {last}")]
        );
        let kept: String = entries.iter().filter_map(|entry| entry["text"].as_str()).skip(1).collect();
        let tight = |text: &str| text.split_whitespace().collect::<String>();
        assert_eq!(tight(&written(&events)), tight(&kept), "tout le reste s'est écrit au fil de l'eau");
    }
}

#[tokio::test]
async fn une_page_ouverte_au_milieu_de_cette_ligne_n_en_voit_rien() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([
        Step::begin("C'est ça.\n\n> [!appris] Not"),
        gate.step(),
        Step::say("ion 1\n\nPassons."),
    ])]);
    let mut first = lea.live(&course).await;
    lea.say(&course, "Oui.").await;
    first.hears("C'est ça.").await;
    let mut second = lea.live(&course).await;
    let opened = second.next().await.unwrap();
    assert_eq!(opened["turn"]["text"].as_str().unwrap().trim(), "C'est ça.");
    gate.open();
    let end = second.answered().await;
    assert_eq!(told(&added(&end)), ["tutor : C'est ça.", "learned : Notion 1", "tutor : Passons."]);
}

/// Le tuteur n'a rien à recopier : la fiche est ce qu'il a écrit sous le titre.
#[tokio::test]
async fn la_fiche_reprend_l_explication_sans_le_retour_sur_la_reponse_ni_la_question() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    lea.tells(&course, "Un.").await;
    lea.tells(&course, "Deux.").await;
    // Le message qui enseignait la deuxième commençait par un retour sur « Un. », et finissait par une question.
    assert!(
        world.claude.written().contains(
            "Juste pour la notion 1.\n\n> [!appris] Notion 1\n\n## Notion 2\n\nExplication 2.\n\n> [!question]"
        )
    );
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

/// Un titre que personne n'a expliqué ne fait pas une fiche vide : le tuteur l'apprend au message suivant.
#[tokio::test]
async fn une_notion_jamais_expliquee_ne_s_enregistre_pas_et_le_tuteur_l_apprend_une_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::say("C'est ça.\n\n> [!appris] Dérivée\n\nContinuons.")])]);
    let events = lea.tells(&course, "Oui.").await;
    assert_eq!(told(&added(&events)), ["learner : Oui.", "tutor : C'est ça.", "tutor : Continuons."]);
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
async fn une_notion_que_la_personne_connaissait_s_enregistre_par_un_outil() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Comprendre les statistiques").await;
    world.claude.play([Rule::always([Step::create("Addition", ADDITION), Step::say("C'est noté.")])]);
    let events = lea.tells(&course, "Je sais additionner.").await;
    let expected = ["learner : Je sais additionner.", "learned : Addition", "tutor : C'est noté."];
    assert_eq!(told(&added(&events)), expected);
    let notion = &events.iter().find(|event| event["type"] == "notion").unwrap()["notion"];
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
    let notions: Vec<&Value> = events.iter().filter(|event| event["type"] == "notion").collect();
    assert_eq!(notions.len(), 1, "la page ouverte l'apprend");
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

    // Ses options, la doublure les a déjà vérifiées. Restent son environnement, son dossier et ses outils.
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
