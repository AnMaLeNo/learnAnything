//! Le résumé d'une session : au repos, ou d'elle-même quand elle devient trop grosse. Toujours avec notre consigne.

use std::time::Duration;

use learnanything::config::Rest;
use sandbox::World;
use sandbox::claude_code::script::{Rule, Step};
use serde_json::Value;

use crate::{told, world_where};

const OURS: &str = include_str!("../../../../tuteur/RESUME.md");

/// Un monde où l'on se repose vite.
async fn hasty_world() -> World {
    let rest = Rest { after: Duration::from_millis(100), above: 100_000 };
    world_where(|config| config.rest = rest).await
}

/// Combien de fois on a voulu résumer cette session.
fn summaries(world: &World, session: &str) -> usize {
    world.claude.calls().iter().filter(|call| call.message == "/compact" && call.options.session == session).count()
}

/// Ce qu'un résumé a laissé dans la session : la consigne qu'il a suivie, et ce qui l'a déclenché.
fn summary(world: &World, session: &str) -> Option<(String, String)> {
    let boundary = world.claude.session(session).into_iter().find(|line| line["subtype"] == "compact_boundary")?;
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    Some((text(&boundary["instructions"]), text(&boundary["compactMetadata"]["trigger"])))
}

#[tokio::test]
async fn une_grosse_session_au_repos_est_resumee_une_fois_avec_notre_consigne() {
    let world = hasty_world().await;
    let lea = world.visitor("lea");
    world.claude.play([
        Rule::on("/compact", []).costing(0.5),
        Rule::always([Step::say("Petite.")]).about("Lire").filling(90_000).costing(0.25),
        Rule::always([Step::say("Grosse.")]).filling(120_000).costing(0.25),
    ]);
    lea.learns("Lire").await;
    let small = world.claude.last_call().options.session;
    let course = lea.learns("Compter").await;
    let session = world.claude.last_call().options.session;
    world.until("la grosse session est résumée", || summary(&world, &session).is_some()).await;
    assert_eq!(summary(&world, &session), Some((OURS.into(), "manual".into())));

    // Résumée, elle n'est plus grosse : le tour suivant la reprend.
    world.claude.play([
        Rule::on("/compact", []).costing(0.5),
        Rule::always([Step::say("Suite.")]).about("Compter").costing(0.25),
        Rule::always([Step::say("Grosse.")]).filling(120_000).costing(0.25),
    ]);
    lea.tells(&course, "Oui.").await;
    assert_eq!(world.claude.last_call().options.session, session);
    let dollars = world.owner().get("/api/admin").await.ok()["people"][1]["dollars"].as_f64().unwrap();
    assert!((dollars - 1.25).abs() < 1e-9, "trois réponses et un résumé : {dollars}");

    // Une autre grosse session sert d'horloge : quand elle est résumée, les deux premières se reposent depuis plus longtemps.
    lea.learns("Écrire").await;
    let clock = world.claude.last_call().options.session;
    world.until("l'autre est résumée aussi", || summary(&world, &clock).is_some()).await;
    assert_eq!((summaries(&world, &small), summaries(&world, &session)), (0, 1));
}

#[tokio::test]
async fn un_message_envoye_pendant_un_resume_passe_juste_apres() {
    let world = hasty_world().await;
    let lea = world.visitor("lea");
    let gate = world.gate("resume");
    world.claude.play([
        Rule::on("/compact", [gate.step()]),
        Rule::on("Oui", [Step::say("Me voilà.")]),
        Rule::always([Step::say("Grosse.")]).filling(120_000),
    ]);
    let course = lea.learns("Compter").await;
    let session = world.claude.last_call().options.session;
    world.until("le résumé a commencé", || summaries(&world, &session) == 1).await;
    let mut page = lea.live(&course).await;
    page.next().await;
    assert_eq!(lea.say(&course, "Oui.").await.status, 202, "pas un refus : une attente");
    assert_eq!(lea.courses().await[0]["awaiting"], "tutor");
    assert_eq!(world.claude.last_call().message, "/compact", "le tour attend son tour");
    gate.open();
    page.answered().await;
    let last = world.claude.last_call();
    assert_eq!((last.message.as_str(), last.options.resume), ("Oui.", true));
    assert_eq!(told(&lea.discussion(&course).await), ["tutor : Grosse.", "learner : Oui.", "tutor : Me voilà."]);
}

/// La liste des sessions à résumer vieillit pendant qu'on les résume, une par une.
#[tokio::test]
async fn un_parcours_ou_l_on_revient_pendant_le_resume_d_un_autre_n_est_pas_resume() {
    let rest = Rest { after: Duration::from_secs(5), above: 100_000 };
    let world = world_where(|config| config.rest = rest).await;
    let lea = world.visitor("lea");
    let gate = world.gate("resume");
    world.claude.play([Rule::on("/compact", [gate.step()]), Rule::always([Step::say("Grosse.")]).filling(120_000)]);
    let laid_down = |courses: &str| {
        world
            .database()
            .execute(&format!("UPDATE courses SET active_at = active_at - 60000 WHERE {courses}"), [])
            .unwrap();
    };
    lea.learns("Compter").await;
    lea.learns("Lire").await;
    laid_down("true");
    let compacting = || world.claude.calls().into_iter().find(|call| call.message == "/compact");
    world.until("un premier résumé a commencé", || compacting().is_some()).await;
    let first = compacting().unwrap().options.session;
    let (other, session): (String, String) = world
        .database()
        .query_row("SELECT id, session FROM courses WHERE session <> ?", [&first], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap();
    lea.tells(&other, "Me revoilà.").await;
    gate.open();

    // Un troisième sert d'horloge : quand vient son tour, celui de l'autre est passé.
    let third = lea.learns("Écrire").await;
    let clock = world.claude.last_call().options.session;
    laid_down(&format!("id = '{third}'"));
    world.until("le troisième est résumé", || summaries(&world, &clock) == 1).await;
    assert_eq!((summaries(&world, &first), summaries(&world, &session)), (1, 0));
}

/// Il finit sans personne, pour que ce qu'il coûte soit compté, puis la session s'efface avec ce qu'il a mis de côté.
#[tokio::test]
async fn supprimer_un_parcours_n_attend_pas_la_fin_de_son_resume() {
    let world = hasty_world().await;
    let lea = world.visitor("lea");
    let gate = world.gate("resume");
    world.claude.play([
        Rule::on("/compact", [gate.step()]).costing(0.5),
        Rule::always([Step::say("Grosse.")]).filling(120_000).costing(0.25),
    ]);
    let course = lea.learns("Compter").await;
    let session = world.claude.last_call().options.session;
    world.until("le résumé a commencé", || summaries(&world, &session) == 1).await;
    assert_eq!(lea.delete(&format!("/api/courses/{course}")).await.status, 204);
    assert_eq!(world.claude.running(), 1, "il court toujours");
    gate.open();
    world.until("sa session est effacée", || world.claude.sessions().is_empty()).await;
    assert_eq!(world.owner().get("/api/admin").await.ok()["people"][1]["dollars"], 0.75);
}

#[tokio::test]
async fn un_resume_qui_echoue_ne_gene_que_la_proprietaire() {
    let world = hasty_world().await;
    let lea = world.visitor("lea");
    world.claude.play([
        Rule::on("/compact", [Step::crash("plus de mémoire")]),
        Rule::always([Step::say("Grosse.")]).filling(120_000),
    ]);
    let course = lea.learns("Compter").await;
    let session = world.claude.last_call().options.session;
    world.until("le résumé a été essayé", || summaries(&world, &session) == 1).await;
    lea.tells(&course, "Oui.").await;
    let discussion = told(&lea.discussion(&course).await);
    assert_eq!(discussion, ["tutor : Grosse.", "learner : Oui.", "tutor : Grosse."]);
    let incidents = world.owner().get("/api/admin").await.ok()["incidents"].clone();
    assert!(incidents[0]["detail"].as_str().unwrap().contains("plus de mémoire"), "{incidents}");
}

/// À 150 000 jetons, Claude Code n'attend pas le repos.
#[tokio::test]
async fn une_session_trop_grosse_se_resume_d_elle_meme_avec_la_meme_consigne() {
    let world = crate::world().await;
    let lea = world.visitor("lea");
    let course = {
        world.claude.play([Rule::always([Step::say("Énorme.")]).filling(149_000)]);
        lea.learns("Compter").await
    };
    let session = world.claude.last_call().options.session;
    world.claude.play([Rule::always([Step::say("Encore plus.")]).filling(151_000)]);
    lea.tells(&course, "Un.").await;
    assert_eq!(summary(&world, &session), None, "pas encore");
    world.claude.play([]);
    let events = lea.tells(&course, "Deux.").await;
    assert_eq!(summary(&world, &session), Some((OURS.into(), "auto".into())));
    assert_eq!(told(&crate::added(&events)).len(), 2, "la personne n'en voit rien");
}
