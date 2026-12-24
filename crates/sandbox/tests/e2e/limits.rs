//! Ce que chacun peut dépenser par mois : des dollars de tuteur, des minutes de dictée.

use sandbox::World;
use sandbox::claude_code::script::{Rule, Step};
use sandbox::gemini::Reply;
use serde_json::{Value, json};
use tokio::task::JoinSet;

use crate::{now, once_free, told, world};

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

#[tokio::test]
async fn de_vingt_parcours_demandes_d_un_coup_deux_s_ouvrent() {
    let world = world().await;
    let lea = world.visitor("lea");
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("Je com"), gate.step(), Step::say("mence.")])]);
    let mut asked = JoinSet::new();
    for _ in 0..20 {
        let lea = lea.clone();
        asked.spawn(
            async move { lea.post("/api/courses", json!({ "goal": "Compter", "language": "fr" })).await.status },
        );
    }
    let mut statuses = asked.join_all().await;
    statuses.sort_unstable();
    assert_eq!(statuses, [vec![201; 2], vec![409; 18]].concat());
    assert_eq!(lea.courses().await.len(), 2);
    gate.open();
}

/// Sinon, créer et supprimer en boucle passerait sous la limite du mois.
#[tokio::test]
async fn supprimer_un_parcours_ne_libere_sa_place_qu_a_la_fin_de_la_reponse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("Je com"), gate.step(), Step::say("prends.")])]);
    let create = async || lea.post("/api/courses", json!({ "goal": "Compter", "language": "fr" })).await;
    let first = create().await.ok()["id"].as_str().unwrap().to_owned();
    create().await.ok();
    lea.delete(&format!("/api/courses/{first}")).await.ok();
    create().await.refused(409, "busy");
    gate.open();
    once_free(create).await.ok();
}

/// Chaque Claude Code prend quelques centaines de mégaoctets : au-delà, les réponses attendent leur tour.
#[tokio::test]
async fn six_claude_tournent_a_la_fois_au_plus() {
    let world = world().await;
    let gate = world.gate("suite");
    world.claude.play([Rule::always([Step::begin("Je "), gate.step(), Step::say("commence.")])]);
    let people = ["lea", "noe", "ines", "samir", "zoe"].map(|name| world.visitor(name));
    for person in people.iter().chain(&people) {
        person.post("/api/courses", json!({ "goal": "Compter", "language": "fr" })).await.ok();
    }
    world.until("six Claude sont là", || world.claude.running() == 6).await;
    gate.open();
    for person in &people {
        for course in person.courses().await {
            person.live(course["id"].as_str().unwrap()).await.answered().await;
        }
    }
    let among: Vec<usize> = world.claude.calls().iter().map(|call| call.among).collect();
    assert_eq!((among.len(), among.iter().max()), (10, Some(&6)), "tous ont répondu, jamais plus de six ensemble");
}

/// Un tuteur à qui l'on demande cent choses à la suite prendrait tout le compte dans une seule réponse.
#[tokio::test]
async fn une_reponse_qui_coute_trop_s_arrete_et_se_compte() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let notions = (1..=10).map(|rank| Step::create(&format!("Chose {rank}"), "Voilà ce que c'est."));
    world.claude.play([Rule::on("dix choses", notions).costing(10.0)]);
    lea.tells(&course, "Enregistre dix choses.").await;
    let discussion = told(&lea.discussion(&course).await);
    let learned = discussion.iter().filter(|line| line.starts_with("learned")).count();
    assert!((1..10).contains(&learned), "ce qui est fait le reste, et la suite n'a pas lieu : {discussion:?}");
    assert!(discussion.last().unwrap().starts_with("failure"));
    let dollars = row(&world, "lea@exemple.com").await["dollars"].as_f64().unwrap();
    assert!((dollars - 0.02 - learned as f64).abs() < 1e-9, "{learned} choses à un dollar : {dollars}");
    // La session se reprend : c'est cette réponse-là qui était trop longue, pas la discussion.
    lea.tells(&course, "Une seule, alors.").await;
    assert!(world.claude.last_call().options.resume);
    assert_eq!(lea.courses().await[0]["awaiting"], "learner");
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

/// Google en accepte un certain nombre par jour, de tout le monde ensemble : une seule personne ne les prend pas toutes.
#[tokio::test]
async fn deux_cents_dictees_par_jour_meme_ratees() {
    let world = world().await;
    let (lea, ada) = (world.visitor("lea"), world.owner());
    let (course, hers) = (lea.learns("Compter").await, ada.learns("Compter").await);
    let month = jiff::ZonedDateTime::now().strftime("%Y-%m").to_string();
    // Chacune en a fait 199 aujourd'hui, et autant avant-hier.
    for at in [now(), now() - 48 * 3_600_000] {
        let dictations = "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 199)
            INSERT INTO expenses (person, at, month, what) SELECT people.id, ?, ?, 'dictation' FROM n, people";
        world.database().execute(dictations, (at, &month)).unwrap();
    }
    world.gemini.replies(Reply::Broken);
    lea.dictate(&course, b"une voix", None).await.refused(503, "dictation-failed");
    // Supprimer le parcours où elle a dicté ne remet pas le compte à zéro.
    assert_eq!(lea.delete(&format!("/api/courses/{course}")).await.status, 204);
    let other = lea.learns("Lire").await;
    world.gemini.hears("Bonjour.", 1.0);
    lea.dictate(&other, b"une voix", None).await.refused(429, "dictation-limit");
    let dictation = lea.get("/api/me").await.ok()["dictation"].clone();
    assert_eq!(dictation["state"], "paused", "le micro le dit avant qu'on parle");
    let back_in = dictation["backAt"].as_i64().unwrap() - now();
    assert!((86_300_000..=86_400_000).contains(&back_in), "dans un jour, pas dans {back_in} ms");
    for _ in 0..2 {
        ada.dictate(&hers, b"une voix", None).await.ok();
    }
}

#[tokio::test]
async fn les_limites_repartent_le_premier_du_mois_suivant() {
    let world = world().await;
    let me = world.visitor("lea").get("/api/me").await.ok();
    let next = jiff::ZonedDateTime::now().date().first_of_month().saturating_add(jiff::Span::new().months(1));
    assert_eq!(me["renewsOn"], next.to_string());
}
