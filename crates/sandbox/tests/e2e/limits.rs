//! Ce que chacun peut dépenser par mois : des dollars de tuteur, des minutes de dictée.

use sandbox::World;
use sandbox::claude_code::script::{Rule, Step};
use serde_json::{Value, json};

use crate::{told, world};

/// Règle les limites de tout le monde.
async fn limit(world: &World, tutor: f64, dictation: f64) {
    world.owner().put("/api/admin/limits", json!({ "tutor": tutor, "dictation": dictation })).await.ok();
}

/// La ligne d'une personne dans la gestion.
async fn row(world: &World, email: &str) -> Value {
    let admin = world.owner().get("/api/admin").await.ok();
    admin["people"].as_array().unwrap().iter().find(|row| row["email"] == email).unwrap().clone()
}

#[tokio::test]
async fn a_sa_limite_de_tuteur_on_relit_tout_mais_on_n_ecrit_plus() {
    let world = world().await;
    let lea = world.visitor("lea");
    limit(&world, 1.0, 60.0).await;
    world.claude.play([Rule::always([Step::create("Addition", "2 + 3"), Step::say("Voilà.")]).costing(0.4)]);
    let course = lea.learns("Compter").await;
    let me = lea.get("/api/me").await.ok();
    assert_eq!(me["tutor"], json!({ "used": 0.4, "exhausted": false }));

    // La réponse qui dépasse va au bout.
    world.claude.play([Rule::always([Step::say("Un long message, jusqu'à la fin.")]).costing(0.9)]);
    lea.tells(&course, "Oui.").await;
    assert_eq!(told(&lea.discussion(&course).await).last().unwrap(), "tutor : Un long message, jusqu'à la fin.");
    assert_eq!(lea.get("/api/me").await.ok()["tutor"], json!({ "used": 1.0, "exhausted": true }));

    lea.say(&course, "Encore.").await.refused(429, "tutor-limit");
    lea.post("/api/courses", json!({ "goal": "Lire", "language": "fr" })).await.refused(429, "tutor-limit");
    assert_eq!(told(&lea.discussion(&course).await).len(), 4, "le message refusé n'est pas gardé");
    assert_eq!(lea.get("/api/notions").await.ok()[0]["title"], "Addition");
    let form = json!({ "goal": "Compter mieux", "language": "fr" });
    lea.put(&format!("/api/courses/{course}"), form).await.ok();
    assert_eq!(world.claude.calls().len(), 2);
}

#[tokio::test]
async fn chacun_a_sa_limite_et_la_proprietaire_n_en_a_pas() {
    let world = world().await;
    let (lea, noe, ada) = (world.visitor("lea"), world.visitor("noe"), world.owner());
    limit(&world, 1.0, 60.0).await;
    world.claude.play([Rule::always([Step::say("Voilà.")]).costing(3.0)]);
    for person in [&lea, &noe, &ada] {
        person.learns("Compter").await;
    }
    assert_eq!(ada.get("/api/me").await.ok()["tutor"], json!({ "used": null, "exhausted": false }));
    ada.learns("Lire").await;

    // Une limite à elle remplace celle de tous ; la retirer y revient.
    let limits = format!("/api/admin/people/{}/limits", row(&world, "lea@exemple.com").await["id"]);
    ada.put(&limits, json!({ "tutor": 10, "dictation": null })).await.ok();
    assert_eq!(lea.get("/api/me").await.ok()["tutor"], json!({ "used": 0.3, "exhausted": false }));
    assert_eq!(noe.get("/api/me").await.ok()["tutor"]["exhausted"], true);
    assert_eq!(row(&world, "lea@exemple.com").await["limits"], json!({ "tutor": 10.0, "dictation": null }));
    ada.put(&limits, json!({ "tutor": null, "dictation": null })).await.ok();
    assert_eq!(lea.get("/api/me").await.ok()["tutor"]["exhausted"], true);
}

/// Ce que coûte une réponse ne se sait qu'à la fin : cent parcours créés d'un coup passeraient tous sous la limite du mois.
#[tokio::test]
async fn une_personne_n_a_que_deux_reponses_a_la_fois() {
    let world = world().await;
    let lea = world.visitor("lea");
    let (first, second, third) = (lea.learns("Compter").await, lea.learns("Lire").await, lea.learns("Écrire").await);
    let gate = world.gate("suite");
    world.claude.play([
        Rule::on("panne", [Step::crash("boum")]),
        Rule::on("j'attends", [Step::begin("Je réflé"), gate.step(), Step::say("chis.")]),
    ]);
    lea.tells(&third, "panne").await;
    let before = (lea.courses().await.len(), lea.discussion(&third).await);
    let (mut one, mut two) = (lea.live(&first).await, lea.live(&second).await);
    lea.say(&first, "J'attends.").await.ok();
    lea.say(&second, "J'attends aussi.").await.ok();
    one.hears("Je réflé").await;
    two.hears("Je réflé").await;

    // La troisième n'a pas lieu, et rien n'en reste : ni message, ni parcours, ni échec effacé.
    lea.say(&third, "Et moi ?").await.refused(409, "busy");
    lea.retry(&third).await.refused(409, "busy");
    lea.post("/api/courses", json!({ "goal": "Chanter", "language": "fr" })).await.refused(409, "busy");
    assert_eq!((lea.courses().await.len(), lea.discussion(&third).await), before);
    // Quelqu'un d'autre n'attend pas.
    world.visitor("noe").learns("Danser").await;

    gate.open();
    one.answered().await;
    two.answered().await;
    lea.tells(&third, "Et moi ?").await;
    assert_eq!(told(&lea.discussion(&third).await)[1..3], ["learner : panne", "learner : Et moi ?"]);
}

/// Claude Code donne aussi le coût de toute la session : le compter à chaque message ferait payer plusieurs fois.
#[tokio::test]
async fn un_tour_ne_coute_que_ce_qu_il_a_coute() {
    let world = world().await;
    let lea = world.visitor("lea");
    world.claude.play([Rule::always([Step::say("Voilà.")]).costing(0.25)]);
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    lea.tells(&course, "Deux.").await;
    assert_eq!(row(&world, "lea@exemple.com").await["dollars"], 0.75);
}

#[tokio::test]
async fn a_sa_limite_de_dictee_on_ecrit_au_clavier() {
    let world = world().await;
    let lea = world.visitor("lea");
    limit(&world, 5.0, 1.0).await;
    let course = lea.learns("Compter").await;
    assert_eq!(lea.get("/api/me").await.ok()["dictation"]["state"], "ready");
    world.gemini.hears("Soixante-quinze secondes de voix.", 75.0);
    // Celle qui dépasse est rendue.
    let transcript = lea.dictate(&course, b"une voix", None).await.ok();
    assert_eq!(transcript["text"], "Soixante-quinze secondes de voix.");
    let dictation = lea.get("/api/me").await.ok()["dictation"].clone();
    assert_eq!(dictation, json!({ "state": "exhausted", "backAt": null, "minutes": 1.25, "limit": 1.0 }));
    lea.dictate(&course, b"une voix", None).await.refused(429, "dictation-limit");
    assert_eq!(world.gemini.asked().len(), 1, "la voix refusée n'est pas partie chez Gemini");
    lea.tells(&course, "Au clavier.").await;
}

#[tokio::test]
async fn les_limites_repartent_le_premier_du_mois_suivant() {
    let world = world().await;
    let me = world.visitor("lea").get("/api/me").await.ok();
    let next = jiff::ZonedDateTime::now().date().first_of_month().saturating_add(jiff::Span::new().months(1));
    assert_eq!(me["renewsOn"], next.to_string());
}
