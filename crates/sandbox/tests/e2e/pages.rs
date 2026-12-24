//! Les fichiers de la page, servis par le programme.

use reqwest::Method;

use crate::world;

/// Le geste « retour » et un rechargement passent par là : `docs/interface.md` donne les adresses.
#[tokio::test]
async fn chaque_lieu_de_l_interface_rend_la_page() {
    let world = world().await;
    let lea = world.visitor("lea");
    let home = lea.get("/").await;
    assert!(home.header("content-type").starts_with("text/html"), "{}", home.header("content-type"));
    for place in ["/parcours", "/parcours/nouveau", "/parcours/abc/notions/3", "/notions", "/compte", "/gestion"] {
        let page = lea.get(place).await;
        assert_eq!((page.status, page.text == home.text), (home.status, true), "{place}");
    }
}

#[tokio::test]
async fn ce_qui_n_existe_pas_est_introuvable() {
    let world = world().await;
    let lea = world.visitor("lea");
    for file in ["/assets/absent.js", "/absent.png", "/assets/../Cargo.toml", "/assets/%2e%2e/Cargo.toml", "/.env"] {
        assert_eq!(lea.get(file).await.status, 404, "{file}");
    }
    lea.get("/api/inconnu").await.refused(404, "not-found");
    lea.post("/parcours", serde_json::json!({})).await.refused(404, "not-found");
    let unreadable = lea.get("/api/courses/%ff/live").await.status;
    assert!((400..500).contains(&unreadable), "une adresse illisible n'est pas une panne : {unreadable}");
}

/// Quand elle change, une page ouverte sait qu'elle n'est plus celle du serveur.
#[tokio::test]
async fn toute_reponse_porte_la_version_de_la_page() {
    let world = world().await;
    let lea = world.visitor("lea");
    let version = lea.get("/api/me").await.header("x-version").to_owned();
    assert!(!version.is_empty());
    let foreign = lea.request(Method::POST, "/api/courses").header("Sec-Fetch-Site", "cross-site");
    for answer in [
        lea.get("/").await,
        lea.get("/api/inconnu").await,
        lea.get("/assets/absent.js").await,
        world.stranger().get("/api/me").await,
        lea.send(foreign).await,
    ] {
        assert_eq!(answer.header("x-version"), version, "{answer:?}");
    }
}
