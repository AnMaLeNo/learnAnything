//! Au hasard : quatre personnes, chacune sur deux écrans, créent, écrivent, relancent et suppriment, pendant que leurs liaisons
//! tombent, que Claude échoue de toutes les façons et que les sessions se résument. À la fin, tout doit être juste.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use learnanything::config::Rest;
use rand::rngs::SmallRng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use sandbox::claude_code::script::{Rule, Step};
use sandbox::{Visitor, World};
use serde_json::json;
use tokio::task::JoinSet;

use crate::shown::Shown;
use crate::{once_free, world_where};

/// Les gestes de chaque écran, et le temps qu'il laisse au plus entre deux, en millisecondes.
const GESTURES: usize = 25;
const PAUSE: u64 = 60;
/// Ce qu'on y écrit : chaque mot fait faire autre chose au tuteur.
const WORDS: [&str; 9] = ["Oui.", "Oui.", "lent", "panne", "coupé", "recommencé", "refus", "outil", "grosse"];

/// Un parcours, vu de la personne.
#[derive(Clone, Default)]
struct Course {
    id: String,
    /// Ce que le serveur a accepté d'elle.
    said: Arc<Mutex<Vec<String>>>,
    /// Ce qu'en montre un écran.
    screen: Arc<Mutex<Shown>>,
}

type Shelf = Arc<Mutex<Vec<Course>>>;

/// Des gestes au hasard, sans attendre que le tuteur ait fini. Rend les pages ouvertes.
async fn wander(person: Visitor, shelf: Shelf, mut random: SmallRng) -> JoinSet<()> {
    let mut pages = JoinSet::new();
    for gesture in 0..GESTURES {
        tokio::time::sleep(Duration::from_millis(random.random_range(0..PAUSE))).await;
        let (picked, count) = {
            let shelf = shelf.lock().unwrap();
            (shelf.choose(&mut random).cloned(), shelf.len())
        };
        // Refusé parce que le tuteur est pris, ou introuvable parce que l'autre écran vient de le supprimer : c'est normal.
        let (status, expected) = match (random.random_range(0..20), picked) {
            (0..2, _) | (_, None) if count < 4 => {
                let answer = person.post("/api/courses", json!({ "goal": "Compter", "language": "fr" })).await;
                if answer.status == 201 {
                    let id = answer.json()["id"].as_str().unwrap().to_owned();
                    let course = Course { id, ..Course::default() };
                    shelf.lock().unwrap().push(course.clone());
                    pages.spawn(show(person.clone(), course, SmallRng::from_rng(&mut random)));
                }
                (answer.status, [201, 409].as_slice())
            }
            (2, Some(course)) => {
                let status = person.delete(&format!("/api/courses/{}", course.id)).await.status;
                shelf.lock().unwrap().retain(|known| known.id != course.id);
                (status, [204, 404].as_slice())
            }
            (3..6, Some(course)) => (person.retry(&course.id).await.status, [202, 404, 409].as_slice()),
            (_, Some(course)) => {
                let text = format!("{} {gesture}", WORDS.choose(&mut random).unwrap());
                let status = person.say(&course.id, &text).await.status;
                if status == 202 {
                    course.said.lock().unwrap().push(text);
                }
                (status, [202, 404, 409].as_slice())
            }
            (_, None) => continue,
        };
        assert!(expected.contains(&status), "{status}, au lieu de {expected:?}");
    }
    pages
}

/// Montre un parcours jusqu'à sa suppression, sur une liaison qui tombe sans prévenir.
async fn show(person: Visitor, course: Course, mut random: SmallRng) {
    loop {
        let last = course.screen.lock().unwrap().last();
        let Some(mut page) = person.watch(&course.id, last).await else { return };
        for _ in 0..random.random_range(1..40) {
            let Some(event) = page.next().await else { break };
            course.screen.lock().unwrap().receive(&event);
        }
    }
}

/// Une colonne de la base, dans l'ordre.
fn column(world: &World, query: &str) -> Vec<String> {
    let database = world.database();
    let mut query = database.prepare(query).unwrap();
    query.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn au_hasard_rien_ne_se_perd_ni_ne_reste_bloque() {
    let rest = Rest { after: Duration::from_millis(150), above: 100_000 };
    let world = world_where(|config| config.rest = rest).await;
    let once = |rule: Rule| Rule { once: true, ..rule };
    let declared = "Juste.\n\n> [!appris] Notion 1\n\n## Notion 2\n\nUne ex";
    world.claude.play([
        Rule::on("/compact", [Step::Wait(20)]),
        Rule::on("lent", [Step::begin("Un long "), Step::Wait(40), Step::say("message.")]),
        once(Rule::on("panne", [Step::begin(declared), Step::crash("boum")])),
        once(Rule::on(
            "coupé",
            [Step::say("Un message fini."), Step::create("Addition", "2 + 3"), Step::crash("boum")],
        )),
        Rule::on("recommencé", [Step::begin(declared), Step::Again, Step::say("Un seul message.")]),
        once(Rule::on("refus", [Step::Declined])),
        Rule::on("outil", [Step::create("Soustraction", "5 - 3"), Step::say("Noté.")]),
        Rule::on("grosse", [Step::say("Grosse.")]).filling(120_000),
    ]);
    // Un autre tirage à chaque passage. Pour en rejouer un, l'écrire ici ; mais rien ne s'entrelace deux fois de la même façon.
    let draw: u32 = rand::random();
    println!("tirage : {draw}");
    let people = ["lea", "noe", "ines", "samir"].map(|name| (world.visitor(name), Shelf::default()));
    let screens: Vec<_> = (u64::from(draw)..)
        .zip(people.iter().chain(&people))
        .map(|(seed, (person, shelf))| {
            tokio::spawn(wander(person.clone(), shelf.clone(), SmallRng::seed_from_u64(seed)))
        })
        .collect();
    let mut pages = Vec::new();
    for screen in screens {
        pages.push(screen.await.unwrap());
    }

    for (person, shelf) in &people {
        let shelf = shelf.lock().unwrap().clone();
        for Course { id, said, screen } in shelf {
            // Il répond encore, quitte à réessayer : ni une panne ni un refus ne le condamnent.
            once_free(async || person.say(&id, "Et voilà.").await).await.ok();
            let mut tries = 1;
            loop {
                person.live(&id).await.answered().await;
                if person.discussion(&id).await.last().unwrap()["kind"] == "tutor" {
                    break;
                }
                assert!(tries < 5, "ce parcours ne répond plus");
                tries += 1;
                person.retry(&id).await.ok();
            }

            // Tout ce qui a été accepté y est, une fois ; et l'écran, malgré ses coupures, montre la même chose.
            let mut said = said.lock().unwrap().clone();
            said.push("Et voilà.".into());
            said.sort();
            let kept = format!("SELECT text FROM entries WHERE course = '{id}' AND kind = 'learner' ORDER BY text");
            assert_eq!(column(&world, &kept), said);
            let truth = person.discussion(&id).await;
            let last = truth.last().unwrap()["id"].as_i64();
            let caught_up = || {
                let shown = screen.lock().unwrap();
                shown.last() == last && shown.turn.is_none()
            };
            world.until("l'écran a tout reçu", caught_up).await;
            let shown = screen.lock().unwrap().entries.clone();
            assert_eq!(shown[shown.len().saturating_sub(truth.len())..], truth);
        }
    }

    // De ce qui a été supprimé, il ne reste que le coût.
    let sessions = || BTreeSet::from_iter(column(&world, "SELECT session FROM courses WHERE session IS NOT NULL"));
    world.until("les autres sessions sont effacées", || world.claude.sessions() == sessions()).await;
    let counted =
        || -> f64 { world.database().query_row("SELECT total(dollars) FROM expenses", [], |row| row.get(0)).unwrap() };
    world.until("tout ce que Claude a coûté est compté", || (counted() - world.claude.spent()).abs() < 1e-6).await;
}
