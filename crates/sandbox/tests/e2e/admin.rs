//! La gestion : elle n'existe que pour la propriétaire.

use learnanything::DATABASE;
use learnanything::store::{Expense, Store};
use sandbox::claude_code::script::{Rule, Step};
use sandbox::gemini::Reply;
use sandbox::portier::FRONT;
use serde_json::{Value, json};

use crate::{now, world};

#[tokio::test]
async fn la_gestion_n_existe_que_pour_la_proprietaire() {
    let world = world().await;
    let lea = world.visitor("lea");
    lea.get("/api/admin").await.refused(404, "not-found");
    lea.put("/api/admin/limits", json!({ "tutor": 100, "dictation": 100 })).await.refused(404, "not-found");
    lea.put("/api/admin/people/1/limits", json!({ "tutor": 100, "dictation": 100 })).await.refused(404, "not-found");
    let limits = world.owner().get("/api/admin").await.ok()["limits"].clone();
    assert_ne!(limits["tutor"], 100.0);
}

#[tokio::test]
async fn la_gestion_montre_ce_que_chacun_a_consomme() {
    let world = world().await;
    let (lea, ada) = (world.visitor("lea"), world.owner());
    world.claude.play([Rule::always([Step::create("Addition", "2 + 3"), Step::say("Voilà.")]).costing(0.5)]);
    let course = lea.learns("Compter").await;
    world.gemini.hears("Bonjour.", 90.0);
    lea.dictate(&course, b"une voix", None).await.ok();

    let admin = ada.get("/api/admin").await.ok();
    let row = |email: &str| -> Value {
        admin["people"].as_array().unwrap().iter().find(|row| row["email"] == email).unwrap().clone()
    };
    let mut hers = row("lea@exemple.com");
    for instant in ["arrivedAt", "seenAt"] {
        assert!((now() - hers[instant].as_i64().unwrap()).abs() < 60_000);
        hers.as_object_mut().unwrap().remove(instant);
    }
    let expected = json!({ "id": hers["id"], "email": "lea@exemple.com", "owner": false, "courses": 1, "notions": 1,
        "dollars": 0.5, "minutes": 1.5, "limits": { "tutor": null, "dictation": null } });
    assert_eq!(hers, expected);
    let owner = row("ada@exemple.com");
    assert_eq!((&owner["owner"], &owner["dollars"], &owner["courses"]), (&json!(true), &json!(0.0), &json!(0)));
    assert_eq!(admin["portal"], FRONT, "où inviter quelqu'un");
}

#[tokio::test]
async fn ce_qui_n_a_pas_marche_se_lit_dans_la_gestion_le_plus_recent_d_abord() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.claude.play([Rule::always([Step::crash("boum")])]);
    lea.tells(&course, "Un.").await;
    world.gemini.replies(Reply::Broken);
    lea.dictate(&course, b"une voix", None).await.refused(503, "dictation-failed");

    let admin = world.owner().get("/api/admin").await.ok();
    let incidents: Vec<(&str, &str)> = admin["incidents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|incident| {
            assert_eq!(incident["person"], "lea@exemple.com");
            (incident["what"].as_str().unwrap(), incident["detail"].as_str().unwrap())
        })
        .collect();
    let [(first, dictation), (second, tutor)] = incidents[..] else { panic!("{incidents:?}") };
    assert_eq!((first, second), ("dictation", "tutor"));
    assert!(dictation.contains("500") && tutor.contains("boum"), "{incidents:?}");
    assert_eq!(admin["dictation"], json!({ "state": "ready", "backAt": null, "today": 1, "failed": 1 }));
}

#[tokio::test]
async fn le_compte_claude_se_montre_apres_le_premier_tour() {
    let world = world().await;
    let ada = world.owner();
    assert_eq!(ada.get("/api/admin").await.ok()["account"], json!(null));
    world.visitor("lea").learns("Compter").await;
    let account = ada.get("/api/admin").await.ok()["account"].clone();
    assert!((now() - account["at"].as_i64().unwrap()).abs() < 60_000);
    assert_eq!((&account["session"]["used"], &account["week"]["used"]), (&json!(0.04), &json!(0.4)));
    for window in ["session", "week"] {
        assert!(account[window]["resetsAt"].as_i64().unwrap() > now(), "{account}");
    }
}

#[tokio::test]
async fn les_mois_passes_se_relisent_un_par_un() {
    let world = world().await;
    let (lea, ada) = (world.visitor("lea"), world.owner());
    lea.learns("Compter").await;
    let hers = ada.get("/api/admin").await.ok()["people"][1].clone();
    let person = hers["id"].as_i64().unwrap();
    let store = Store::open(&world.config.data.join(DATABASE)).unwrap();
    store.spend(person, Expense::Lesson(2.5), "2026-10", 1_792_000_000_000).unwrap();

    let current = jiff::ZonedDateTime::now().strftime("%Y-%m").to_string();
    let admin = ada.get("/api/admin").await.ok();
    assert_eq!((&admin["month"], &admin["months"]), (&json!(current), &json!([current, "2026-10"])));
    let october = ada.get("/api/admin?month=2026-10").await.ok();
    assert_eq!(october["month"], "2026-10");
    let row = october["people"].as_array().unwrap().iter().find(|row| row["owner"] == false).unwrap();
    assert_eq!((&row["dollars"], &row["minutes"]), (&json!(2.5), &json!(0.0)));
    assert_eq!(october["incidents"], json!([]));
    ada.get("/api/admin?month=hier").await.refused(400, "invalid");
}

#[tokio::test]
async fn une_limite_est_un_nombre_positif() {
    let world = world().await;
    let ada = world.owner();
    let before = ada.get("/api/admin").await.ok()["limits"].clone();
    ada.put("/api/admin/limits", json!({ "tutor": -1, "dictation": 60 })).await.refused(400, "invalid");
    ada.put("/api/admin/limits", json!({ "tutor": 5 })).await.refused(400, "invalid");
    ada.put("/api/admin/people/99/limits", json!({ "tutor": 5, "dictation": null })).await.refused(404, "not-found");
    assert_eq!(ada.get("/api/admin").await.ok()["limits"], before);
}
