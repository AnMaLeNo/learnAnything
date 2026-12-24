//! La dictée : une voix ne se perd pas, et on ne laisse pas parler pour rien.

use sandbox::claude_code::script::{Rule, Step};
use sandbox::gemini::{KEY, Reply};
use sandbox::{TRANSCRIBER, Visitor, World};
use serde_json::{Value, json};

use crate::{now, world, world_where};

async fn state(visitor: &Visitor) -> Value {
    visitor.get("/api/me").await.ok()["dictation"].clone()
}

/// Ce que la base garde de chaque dictée : le texte rendu par Gemini, s'il l'a inventé, ce qui a échoué.
fn kept(world: &World) -> Vec<(Option<String>, bool, Option<String>)> {
    let database = world.database();
    let mut kept = database.prepare("SELECT text, invented, error FROM dictations ORDER BY id").unwrap();
    kept.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).unwrap().map(Result::unwrap).collect()
}

#[tokio::test]
async fn gemini_entend_la_langue_du_parcours_et_le_nom_de_ses_notions() {
    let world = world().await;
    let lea = world.visitor("lea");
    let notion = |title| Step::create(title, "…");
    world.claude.play([Rule::always([notion("Признак (feature)"), notion("Среднее"), Step::say("Вот.")])]);
    let course = lea.starts(json!({ "goal": "Понять статистику", "language": "ru" })).await;
    world.gemini.hears("Среднее — это сумма, делённая на количество.", 4.0);
    let transcript = lea.dictate(&course, b"une voix", Some(4.2)).await.ok();
    assert_eq!(transcript, json!({ "text": "Среднее — это сумма, делённая на количество." }));

    let [asked] = &world.gemini.asked()[..] else { panic!("une demande") };
    assert_eq!((asked.key.as_str(), asked.model.as_str(), asked.mime.as_str()), (KEY, TRANSCRIBER, "audio/webm"));
    assert_eq!(asked.audio, b"une voix");
    assert_eq!(asked.mode, "smart");
    assert!(asked.languages.len() == 1 && asked.languages[0].starts_with("ru"), "{:?}", asked.languages);
    for word in ["Признак", "feature", "Среднее"] {
        assert!(asked.vocabulary.iter().any(|known| known == word), "« {word} » manque : {:?}", asked.vocabulary);
    }
}

#[tokio::test]
async fn un_texte_invente_n_est_pas_rendu_mais_la_base_le_garde() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.tells(&course, "Un.").await;
    world.gemini.replies(Reply::Parrot { seconds: 0.4 });
    assert_eq!(lea.dictate(&course, b"presque rien", Some(0.5)).await.ok(), json!({ "text": "" }));
    let [(text, invented, error)] = &kept(&world)[..] else { panic!("une dictée") };
    assert!(text.as_ref().unwrap().contains("Notion 1"), "{text:?}");
    assert_eq!((*invented, error), (true, &None));
}

/// Se taire n'est pas une panne : Gemini dit ce qu'il a écouté, et ne rend rien.
#[tokio::test]
async fn un_silence_rend_un_texte_vide_et_se_compte() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.gemini.replies(Reply::Silence { seconds: 6.0 });
    assert_eq!(lea.dictate(&course, b"rien", None).await.ok(), json!({ "text": "" }));
    assert_eq!(state(&lea).await["minutes"], 0.1);
    let [(_, invented, error)] = &kept(&world)[..] else { panic!("une dictée") };
    assert_eq!((*invented, error), (false, &None));
}

#[tokio::test]
async fn quand_gemini_refuse_le_micro_le_dit_avant_qu_on_parle() {
    let world = world().await;
    let (lea, noe) = (world.visitor("lea"), world.visitor("noe"));
    let course = lea.learns("Compter").await;
    world.gemini.replies(Reply::Refused { retry_after: Some(3600) });
    lea.dictate(&course, b"une voix", None).await.refused(503, "dictation-paused");
    for person in [&lea, &noe] {
        let dictation = state(person).await;
        assert_eq!(dictation["state"], "paused", "pour tout le monde : c'est le même Gemini");
        let back_in = dictation["backAt"].as_i64().unwrap() - now();
        assert!((3_540_000..=3_600_000).contains(&back_in), "dans une heure, pas dans {back_in} ms");
    }
    // Retenu : on ne lui redemande pas, même s'il allait mieux.
    world.gemini.hears("Bonjour.", 1.0);
    lea.dictate(&course, b"une voix", None).await.refused(503, "dictation-paused");
    assert_eq!(world.gemini.asked().len(), 1);
}

#[tokio::test]
async fn l_heure_dite_passee_la_dictee_revient() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.gemini.replies(Reply::Refused { retry_after: Some(1) });
    lea.dictate(&course, b"une voix", None).await.refused(503, "dictation-paused");
    let back_at = state(&lea).await["backAt"].as_i64();
    world.gemini.hears("Bonjour.", 1.0);
    world.until("l'heure dite", || back_at.is_none_or(|back_at| now() > back_at)).await;
    assert_eq!(state(&lea).await["state"], "ready");
    assert_eq!(lea.dictate(&course, b"une voix", None).await.ok()["text"], "Bonjour.");
}

#[tokio::test]
async fn une_transcription_ratee_se_refait() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    for wrong in [Reply::Broken, Reply::Unfinished("incomplete")] {
        world.gemini.replies(wrong);
        lea.dictate(&course, b"une voix", None).await.refused(503, "dictation-failed");
    }
    assert_eq!(state(&lea).await["state"], "ready", "réessayer peut marcher");
    world.gemini.hears("Bonjour.", 1.0);
    assert_eq!(lea.dictate(&course, b"une voix", None).await.ok()["text"], "Bonjour.");
    let failed: Vec<bool> = kept(&world).into_iter().map(|(_, _, error)| error.is_some()).collect();
    assert_eq!(failed, [true, true, false]);
}

#[tokio::test]
async fn une_personne_ne_dicte_qu_une_chose_a_la_fois() {
    let world = world().await;
    let (lea, noe) = (world.visitor("lea"), world.visitor("noe"));
    let (course, other) = (lea.learns("Compter").await, noe.learns("Lire").await);
    world.gemini.hold(true);
    let speaking = |person: &Visitor, course: &str| {
        let (person, course) = (person.clone(), course.to_owned());
        tokio::spawn(async move { person.dictate(&course, b"une voix", None).await })
    };
    let first = speaking(&lea, &course);
    world.until("Gemini écoute", || world.gemini.asked().len() == 1).await;
    lea.dictate(&course, b"une autre", None).await.refused(409, "busy");
    assert_eq!((world.gemini.asked().len(), world.recordings().len()), (1, 1), "la seconde n'est allée nulle part");
    // Quelqu'un d'autre n'attend pas.
    let hers = speaking(&noe, &other);
    world.until("Gemini écoute aussi Noé", || world.gemini.asked().len() == 2).await;

    world.gemini.hold(false);
    for heard in [first, hers] {
        assert_eq!(heard.await.unwrap().ok()["text"], "Bonjour le tuteur.");
    }
    lea.dictate(&course, b"une autre", None).await.ok();
}

#[tokio::test]
async fn on_compte_ce_que_gemini_a_ecoute_ou_a_defaut_ce_que_la_page_a_mesure() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    world.gemini.hears("Bonjour.", 30.0);
    lea.dictate(&course, b"une voix", Some(90.0)).await.ok();
    assert_eq!(state(&lea).await["minutes"], 0.5);
    world.gemini.replies(Reply::Heard { text: "Bonjour.".into(), seconds: None });
    lea.dictate(&course, b"une voix", Some(60.0)).await.ok();
    assert_eq!(state(&lea).await["minutes"], 1.5);
}

#[tokio::test]
async fn chaque_voix_est_gardee_et_rien_ne_la_sert() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    lea.dictate(&course, b"une voix", None).await.ok();
    world.gemini.replies(Reply::Broken);
    lea.dictate(&course, b"une voix perdue", None).await.refused(503, "dictation-failed");
    let recordings = world.recordings();
    let mut voices: Vec<Vec<u8>> = recordings.iter().map(|file| std::fs::read(file).unwrap()).collect();
    voices.sort();
    assert_eq!(voices, [b"une voix".to_vec(), b"une voix perdue".to_vec()]);
    // `dictees/<mois>/<date>-<aléa>.webm`
    let month = jiff::ZonedDateTime::now().strftime("%Y-%m").to_string();
    for file in &recordings {
        assert_eq!(file.parent().unwrap().file_name().unwrap(), month.as_str());
        assert_eq!(file.extension().unwrap(), "webm");
        let served = format!("/dictees/{month}/{}", file.file_name().unwrap().to_str().unwrap());
        assert_eq!(world.owner().get(&served).await.status, 404);
    }
}

#[tokio::test]
async fn sans_cle_il_n_y_a_pas_de_micro() {
    let world = world_where(|config| config.gemini = None).await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    assert_eq!(state(&lea).await["state"], "off");
    lea.dictate(&course, b"une voix", None).await.refused(404, "not-found");
}

#[tokio::test]
async fn ce_qui_n_est_pas_une_voix_est_refuse() {
    let world = world().await;
    let lea = world.visitor("lea");
    let course = lea.learns("Compter").await;
    let send = async |mime: &str, body: Vec<u8>| {
        let request = lea.request(reqwest::Method::POST, &format!("/api/courses/{course}/dictations"));
        let request = request.header("Sec-Fetch-Site", "same-origin").header("Content-Type", mime);
        lea.send(request.body(body)).await
    };
    send("text/plain", b"une voix".to_vec()).await.refused(415, "invalid");
    send("audio/webm", Vec::new()).await.refused(400, "invalid");
    assert!(world.gemini.asked().is_empty() && world.recordings().is_empty());
    // Dix minutes de voix font 2,4 Mo : elles passent, même quand le navigateur n'a pas suivi le débit demandé.
    send("audio/mp4", vec![0; 4_000_000]).await.ok();
}
