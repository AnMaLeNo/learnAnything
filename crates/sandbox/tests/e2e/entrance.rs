//! Qui entre : ce que portier dit, et seulement depuis notre page.

use reqwest::Method;
use sandbox::Visitor;
use serde_json::{Value, json};

use crate::{told, world, world_where};

/// Tout ce qui touche à ce parcours et à cette notion.
fn doors(course: &str, notion: &Value) -> [(Method, String, Option<Value>); 7] {
    let message = json!({ "text": "Oui.", "key": "a" });
    let form = json!({ "goal": "À moi", "language": "fr" });
    [
        (Method::GET, format!("/api/courses/{course}/live"), None),
        (Method::GET, format!("/api/courses/{course}/entries?before=99"), None),
        (Method::POST, format!("/api/courses/{course}/messages"), Some(message)),
        (Method::POST, format!("/api/courses/{course}/retry"), Some(json!({}))),
        (Method::PUT, format!("/api/courses/{course}"), Some(form)),
        (Method::DELETE, format!("/api/courses/{course}"), None),
        (Method::GET, format!("/api/notions/{notion}"), None),
    ]
}

fn knock(visitor: &Visitor, (method, path, body): (Method, String, Option<Value>)) -> reqwest::RequestBuilder {
    let request = visitor.request(method, &path);
    if let Some(body) = body { request.json(&body) } else { request }
}

#[tokio::test]
async fn le_parcours_d_un_autre_est_introuvable_meme_pour_la_proprietaire() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    let notion = lea.get("/api/notions").await.ok()[0]["id"].clone();
    let before = lea.discussion(&course).await;
    for other in [world.visitor("noe"), world.owner()] {
        for door in doors(&course, &notion) {
            let request = knock(&other, door).header("Sec-Fetch-Site", "same-origin");
            other.send(request).await.refused(404, "not-found");
        }
        other.dictate(&course, b"une voix", None).await.refused(404, "not-found");
        assert_eq!((other.courses().await.len(), other.get("/api/notions").await.ok()), (0, json!([])));
    }
    assert_eq!(lea.discussion(&course).await, before);
    assert_eq!(world.gemini.asked().len(), 0);
}

#[tokio::test]
async fn sans_identite_on_n_entre_pas() {
    let world = world().await;
    let course = world.visitor("lea").learns("Compter").await;
    let stranger = world.stranger();
    for door in doors(&course, &json!(1)) {
        let request = knock(&stranger, door).header("Sec-Fetch-Site", "same-origin");
        stranger.send(request).await.refused(401, "signed-out");
    }
    for path in ["/api/me", "/api/courses", "/api/notions", "/api/admin"] {
        stranger.get(path).await.refused(401, "signed-out");
    }
    // Un en-tête s'invente : on n'en croit aucun.
    let claimed = stranger.request(Method::GET, "/api/me").header("X-Portier-Email", "ada@exemple.com");
    stranger.send(claimed).await.refused(401, "signed-out");
    let people = world.owner().get("/api/admin").await.ok()["people"].clone();
    assert_eq!(people.as_array().unwrap().len(), 2, "personne n'a été inscrit par défaut : {people}");
}

/// Une page fait beaucoup de demandes : portier est derrière chaque clic, pas derrière chacune d'elles.
#[tokio::test]
async fn portier_n_est_pas_rappele_a_chaque_demande() {
    let world = world().await;
    let (lea, noe) = (world.visitor("lea"), world.visitor("noe"));
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    lea.get("/api/notions").await.ok();
    assert_eq!(world.portier.asked(), 1);
    assert_eq!(noe.get("/api/me").await.ok()["email"], "noe@exemple.com");
    assert_eq!(world.portier.asked(), 2, "une réponse ne vaut que pour son cookie");
}

/// Ce n'est pas la même chose que de n'être pas connecté : se reconnecter n'y ferait rien.
#[tokio::test]
async fn quand_portier_ne_repond_pas_personne_n_entre() {
    let world = world().await;
    world.portier.break_down(true);
    world.visitor("lea").get("/api/me").await.refused(503, "unavailable");
    world.owner().get("/api/courses").await.refused(503, "unavailable");
    world.portier.break_down(false);
    world.visitor("lea").get("/api/me").await.ok();
}

#[tokio::test]
async fn le_nom_d_hote_presente_a_portier_vient_des_reglages() {
    let world = world().await;
    let lea = world.visitor("lea");
    let elsewhere = lea.request(Method::GET, "/api/me").header("Host", "autre.exemple.com");
    let me = lea.send(elsewhere.header("X-Forwarded-Host", "autre.exemple.com")).await.ok();
    assert_eq!(me["email"], "lea@exemple.com");
}

#[tokio::test]
async fn sans_portier_le_serveur_est_a_une_seule_personne_qui_en_est_la_proprietaire() {
    let world = world_where(|config| config.portier = None).await;
    let alone = world.stranger();
    let me = alone.get("/api/me").await.ok();
    assert_eq!((&me["owner"], &me["signOut"]), (&json!(true), &json!(null)));
    let course = alone.learns("Compter").await;
    assert_eq!(told(&alone.discussion(&course).await), ["tutor : ## Notion 1"]);
    alone.get("/api/admin").await.ok();
}

#[tokio::test]
async fn avec_portier_on_sait_qui_on_est_et_ou_se_deconnecter() {
    let world = world().await;
    let me = world.visitor("lea").get("/api/me").await.ok();
    assert_eq!((&me["email"], &me["owner"]), (&json!("lea@exemple.com"), &json!(false)));
    assert!(me["signOut"].as_str().is_some_and(|path| path.starts_with('/')), "{me}");
    assert_eq!(world.owner().get("/api/me").await.ok()["owner"], true);
}

#[tokio::test]
async fn un_autre_site_ne_change_rien_avec_le_cookie_de_la_personne() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    let before = lea.discussion(&course).await;
    // `same-site` : un autre site du même domaine n'est pas notre page.
    for site in ["cross-site", "same-site"] {
        let changes = doors(&course, &json!(1)).into_iter().filter(|(method, ..)| *method != Method::GET);
        let create = (Method::POST, "/api/courses".into(), Some(json!({ "goal": "Piège", "language": "fr" })));
        for change in changes.chain([create]) {
            let request = knock(&lea, change).header("Sec-Fetch-Site", site);
            lea.send(request.header("Origin", "https://piege.exemple.org")).await.refused(403, "foreign");
        }
    }
    assert_eq!((lea.courses().await.len(), lea.discussion(&course).await), (1, before));
}
