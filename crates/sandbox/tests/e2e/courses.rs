//! Les parcours : en créer, en modifier, en supprimer.

use std::path::PathBuf;

use sandbox::World;
use sandbox::claude_code::script::{Rule, Step};
use serde_json::json;

use crate::{told, world};

#[tokio::test]
async fn un_parcours_a_un_objectif_une_langue_et_un_nom_tire_de_l_objectif() {
    let world = world().await;
    let lea = world.visitor("lea");
    let form = json!({ "goal": "Comprendre les statistiques.\n\nPour lire un sondage.", "language": "ru",
        "start": "  ", "name": null });
    let answer = lea.post("/api/courses", form).await;
    assert_eq!(answer.status, 201);
    let course = answer.ok();
    assert_eq!(course["name"], "Comprendre les statistiques");
    assert_eq!(course["goal"], "Comprendre les statistiques.\n\nPour lire un sondage.");
    assert_eq!((&course["start"], &course["language"]), (&json!(null), &json!("ru")), "vide : le tuteur choisit");
    assert_eq!((&course["notions"], &course["latest"]), (&json!(0), &json!(null)));
    assert_eq!(course["awaiting"], "tutor", "il commence aussitôt");
}

#[tokio::test]
async fn un_parcours_sans_objectif_ou_mal_rempli_est_refuse() {
    let world = world().await;
    let lea = world.visitor("lea");
    for wrong in [
        json!({ "goal": " \n", "language": "fr" }),
        json!({ "goal": "Compter" }),
        json!({ "goal": "Compter", "language": "klingon" }),
        json!({ "goal": "Compter", "language": "fr", "autre": 1 }),
    ] {
        lea.post("/api/courses", wrong).await.refused(400, "invalid");
    }
    let endless = json!({ "goal": "x".repeat(2_000_000), "language": "fr" });
    lea.post("/api/courses", endless).await.refused(413, "invalid");
    assert!(lea.courses().await.is_empty() && world.claude.calls().is_empty());
}

#[tokio::test]
async fn le_tuteur_recoit_l_objectif_le_depart_et_la_langue() {
    let world = world().await;
    let lea = world.visitor("lea");
    lea.starts(json!({ "goal": "Lire un sondage", "start": "Les additions", "language": "ru" })).await;
    let prompt = world.claude.last_call().system_prompt;
    for told in ["Lire un sondage", "Les additions", "russe"] {
        assert!(prompt.contains(told), "« {told} » manque");
    }
}

#[tokio::test]
async fn un_parcours_modifie_l_est_pour_le_tuteur_des_le_message_suivant() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.starts(json!({ "goal": "Compter", "start": "Zéro", "name": "Un", "language": "fr" })).await;
    let form = json!({ "goal": "Compter vite", "start": null, "name": "Deux", "language": "en" });
    let edited = lea.put(&format!("/api/courses/{course}"), form).await.ok();
    assert_eq!(
        (&edited["id"], &edited["goal"], &edited["start"], &edited["name"], &edited["language"]),
        (&json!(course), &json!("Compter vite"), &json!(null), &json!("Deux"), &json!("en"))
    );
    assert_eq!(lea.courses().await, [edited]);
    lea.tells(&course, "Oui.").await;
    let call = world.claude.last_call();
    assert!(call.options.resume, "la leçon continue");
    assert!(call.system_prompt.contains("Compter vite") && call.system_prompt.contains("anglais"));
    assert!(!call.system_prompt.contains("Zéro"));
}

#[tokio::test]
async fn le_dernier_parcours_ou_il_s_est_passe_quelque_chose_est_en_tete() {
    let world = world().await;
    let lea = world.visitor("lea");
    let (first, second) = (lea.learns("Compter").await, lea.learns("Lire").await);
    let order = async || -> Vec<String> {
        lea.courses().await.iter().map(|course| course["id"].as_str().unwrap().to_owned()).collect()
    };
    assert_eq!(order().await, [second.clone(), first.clone()]);
    lea.tells(&first, "Oui.").await;
    assert_eq!(order().await, [first, second]);
}

#[tokio::test]
async fn supprimer_un_parcours_efface_tout_sauf_ce_qu_il_a_coute() {
    let world = world().await;
    let lea = world.visitor("lea");
    let (course, kept) = (lea.learns("Compter").await, lea.learns("Lire").await);
    for course in [&course, &kept] {
        lea.tells(course, "Un.").await;
        lea.dictate(course, b"une voix", None).await.ok();
    }
    let consumed = async || {
        let admin = world.owner().get("/api/admin").await.ok();
        let row = admin["people"].as_array().unwrap().iter().find(|row| row["email"] == "lea@exemple.com").cloned();
        let row = row.unwrap();
        (row["dollars"].as_f64().unwrap(), row["minutes"].as_f64().unwrap())
    };
    let before = consumed().await;
    assert!(before.0 > 0.0 && before.1 > 0.0);
    assert_eq!((world.recordings().len(), world.claude.sessions().len()), (2, 2));
    // À côté d'une conversation, Claude Code range sous le même nom d'autres copies de ce qui s'y est dit.
    let session: String =
        world.database().query_row("SELECT session FROM courses WHERE id = ?", [&course], |row| row.get(0)).unwrap();
    let beside = world.claude.folder(&world.claude.last_call().folder).join(&session);
    std::fs::create_dir_all(beside.join("tool-results")).unwrap();
    std::fs::write(beside.join("tool-results/message.txt"), "Un.").unwrap();
    for ending in ["jsonl.superseded-1798140000000", "orphaned-1798140000000-a1.jsonl"] {
        std::fs::write(beside.with_extension(ending), "Un.").unwrap();
    }
    let notion = lea.get("/api/notions").await.ok()[0]["id"].clone();
    let mut page = lea.live(&course).await;
    page.next().await;

    assert_eq!(lea.delete(&format!("/api/courses/{course}")).await.status, 204);
    assert_eq!(page.next().await, None, "la page qui le montrait se débranche");
    let left = lea.courses().await;
    assert_eq!((left.len(), &left[0]["id"]), (1, &json!(kept)));
    lea.get(&format!("/api/courses/{course}/live")).await.refused(404, "not-found");
    lea.get(&format!("/api/notions/{notion}")).await.refused(404, "not-found");
    let notions = lea.get("/api/notions").await.ok();
    assert!(notions.as_array().unwrap().iter().all(|notion| notion["course"] == kept));
    // Ni voix, ni session : seulement celles de l'autre parcours.
    assert_eq!(world.recordings().len(), 1);
    world.until("sa session est effacée", || world.claude.sessions().len() == 1).await;
    assert_eq!(consumed().await, before);
    lea.tells(&kept, "Et ici ?").await;
}

/// Une base garde ses pages effacées, et son journal les dernières écrites : ce qu'elle a confié au tuteur s'y lirait encore.
#[tokio::test]
async fn d_un_parcours_supprime_plus_un_mot_ne_se_lit_dans_les_fichiers() {
    let mut world = world().await;
    let lea = world.visitor("lea");
    let (course, kept) = (lea.learns("Compter").await, lea.learns("Lire").await);
    let secret = "N'en parle à personne.";
    lea.tells(&course, secret).await;
    let files = |world: &World| {
        let files = std::fs::read_dir(&world.config.data).unwrap().flatten().map(|file| file.path());
        let holds = |file: &PathBuf| {
            std::fs::read(file).is_ok_and(|bytes| bytes.windows(secret.len()).any(|part| part == secret.as_bytes()))
        };
        files.filter(holds).collect::<Vec<_>>()
    };
    assert!(!files(&world).is_empty());
    assert_eq!(lea.delete(&format!("/api/courses/{course}")).await.status, 204);
    assert_eq!(files(&world), Vec::<PathBuf>::new());
    lea.tells(&kept, "Et ici ?").await;
    world.stop().await;
    assert_eq!(files(&world), Vec::<PathBuf>::new());
}

/// La réponse finit sans personne, pour que son coût soit compté : la supprimer ne la rend pas gratuite.
#[tokio::test]
async fn un_parcours_supprime_pendant_une_reponse_ne_laisse_que_ce_qu_elle_a_coute() {
    let world = world().await;
    let lea = world.visitor("lea");
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("Je com"), gate.step(), Step::say("prends.")]).costing(0.5)]);
    let opening = lea.post("/api/courses", json!({ "goal": "Compter", "language": "fr" })).await.ok();
    let course = opening["id"].as_str().unwrap();
    let mut page = lea.live(course).await;
    page.hears("Je com").await;
    assert_eq!(world.claude.sessions().len(), 1);

    // Tout de suite : ni la personne ni la page n'attendent la fin.
    assert_eq!(lea.delete(&format!("/api/courses/{course}")).await.status, 204);
    assert_eq!(page.next().await, None);
    assert!(lea.courses().await.is_empty());
    let dollars = async || world.owner().get("/api/admin").await.ok()["people"][1]["dollars"].clone();
    assert_eq!((world.claude.running(), dollars().await), (1, json!(0.0)));
    gate.open();
    world.until("sa session est effacée", || world.claude.sessions().is_empty()).await;
    assert_eq!(dollars().await, 0.5);
}

#[tokio::test]
async fn un_parcours_inconnu_est_introuvable() {
    let world = world().await;
    let lea = world.visitor("lea");
    lea.get("/api/courses/rien/live").await.refused(404, "not-found");
    lea.say("rien", "Oui.").await.refused(404, "not-found");
    lea.retry("rien").await.refused(404, "not-found");
    lea.delete("/api/courses/rien").await.refused(404, "not-found");
    lea.get("/api/notions/12").await.refused(404, "not-found");
    let course = lea.learns("Compter").await;
    assert_eq!(told(&lea.discussion(&course).await).len(), 1);
}
