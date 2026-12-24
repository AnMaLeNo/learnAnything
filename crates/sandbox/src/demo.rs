//! La démonstration : le vrai serveur, dans un monde à part rempli de données inventées, avec un tuteur qui fait semblant.
//! Rien n'est réel, et rien n'est gardé.

mod people;
mod story;

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Context;
use learnanything::DATABASE;
use learnanything::store::{Expense, Store, Transcribed, Voice};
use serde_json::json;
use tokio::signal::unix::{SignalKind, signal};

use crate::World;
use crate::claude_code;
use crate::claude_code::script::{Pace, Rule, Script, Step};
use crate::gemini::Reply;
use story::{Story, ago, month};

const ADDRESS: &str = "127.0.0.1:8421";
/// L'adresse que le serveur donne à la seule personne qu'il a, sans portier.
const ALONE: &str = "local";

const COURSES: [(&str, &str); 3] = [
    ("statistiques", include_str!("../demo/statistiques.md")),
    ("chimie", include_str!("../demo/chimie.md")),
    ("notes", include_str!("../demo/notes.md")),
];
/// Ce que le faux tuteur enseigne dans un parcours créé pendant la démonstration, quel qu'en soit l'objectif.
const ANY: &str = include_str!("../demo/apprendre.md");

/// Ce que le faux Gemini entend, tour à tour.
const HEARD: [(&str, &[&str]); 3] = [
    (
        "fr-FR",
        &[
            "La deuxième, parce qu'elle est plus loin de la moyenne.",
            "Je n'ai pas compris, tu peux m'expliquer autrement ?",
            "Je connais déjà.",
        ],
    ),
    ("ru-RU", &["Наверное, ми.", "Мне непонятно, можно ещё один пример?", "Это я уже знаю."]),
    ("en-US", &["The second one, because it happens less often.", "I already know this one."]),
];

const USAGE: &str = "\
demo [adresse:port]    montre learnAnything rempli de données inventées (sinon : 127.0.0.1:8421)";

pub fn main() -> ExitCode {
    let mut args = std::env::args();
    // Un seul programme à construire : sous le nom de Claude Code, c'est lui qui le joue.
    if args.next().is_some_and(|called| called.ends_with("/claude")) {
        return claude_code::main();
    }
    let address = args.next().unwrap_or_else(|| ADDRESS.into());
    let shown = address.parse().context(USAGE).and_then(|address| {
        let runtime = tokio::runtime::Runtime::new()?;
        runtime.block_on(show(address))
    });
    match shown {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why:?}");
            ExitCode::FAILURE
        }
    }
}

async fn show(address: SocketAddr) -> anyhow::Result<()> {
    let mut world = World::new(&std::env::current_exe()?, |config| config.portier = None).await;
    std::fs::create_dir_all(&world.config.data)?;
    let store = Store::open(&world.config.data.join(DATABASE))?;
    let now = jiff::Timestamp::now().as_millisecond();

    // Celle qui regarde : trois parcours, et quelques dictées.
    let person = store.arrive(ALONE, true, ago(jiff::Span::new().days(19), now))?.id;
    let stories = COURSES.map(|(id, file)| (id, Story::read(file)));
    for (id, story) in &stories {
        story.tell(&store, person, id, now);
    }
    dictate(&store, person, now)?;
    people::meet(&store, now);

    world.listen = address;
    world.start();
    warm_up(&world).await;
    world.claude.follow(&Script {
        rules: rules(stories.map(|(_, story)| story)),
        pace: Pace { thinking: 1500, writing: 35 },
        pieces: Vec::new(),
    });
    world.gemini.replies(Reply::Spoken(HEARD.map(|(code, phrases)| (code, phrases.to_vec())).to_vec()));
    world.gemini.takes(Duration::from_millis(1200));

    println!(
        "learnAnything, en démonstration : http://{address}\n\n\
         Le tuteur fait semblant : réponds ce que tu veux, « Je connais déjà », « Je n'ai pas compris »,\n\
         ou « panne » pour en voir une. La dictée entend toujours la même chose.\n\n\
         Ctrl-C pour arrêter. Rien n'est gardé."
    );
    let mut terminated = signal(SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminated.recv() => {}
    }
    Ok(())
}

/// Ce que fait le faux tuteur : une panne à la demande, sinon son cours.
fn rules(stories: [Story; 3]) -> Vec<Rule> {
    let cut = [
        Step::begin("Bonne question. Reprenons depuis le dé"),
        Step::Wait(900),
        Step::ApiError { status: 529, text: "Overloaded".into() },
    ];
    let mut rules = vec![Rule { once: true, ..Rule::on("panne", cut) }.costing(0.0)];
    for story in stories {
        let teach = Rule { teaching: Some(story.teaching), ..Rule::default() };
        rules.push(teach.about(&story.draft.goal).costing(0.06));
    }
    let any = Rule { teaching: Some(Story::read(ANY).teaching), ..Rule::default() };
    rules.push(any.costing(0.06));
    rules
}

/// Un tour pour rien : le serveur ne sait où en est le compte Claude que quand Claude le lui a dit.
async fn warm_up(world: &World) {
    let visitor = world.stranger();
    let course = visitor.learns("Un essai").await;
    visitor.delete(&format!("/api/courses/{course}")).await.ok();
    let courses = visitor.courses().await;
    assert_eq!(courses.len(), COURSES.len(), "le serveur ne connaît pas les parcours de « {ALONE} »");
}

/// Les dernières dictées de la personne : deux réussies, une ratée.
fn dictate(store: &Store, person: i64, now: i64) -> anyhow::Result<()> {
    let dictations = [
        (2, Some("Dix personnes, huit plus deux, donc vingt-cinq pour cent."), 6.4),
        (3, None, 4.1),
        (20, Some("Au même endroit, il y a autant de monde à gauche qu'à droite de la bosse."), 5.8),
    ];
    for (hours, text, seconds) in dictations {
        let at = ago(jiff::Span::new().hours(hours), now);
        let error = text.is_none().then(|| "Gemini refuse (500) : An internal error has occurred.".to_owned());
        let voice = store.begin_dictation(&Voice {
            course: COURSES[0].0.into(),
            at,
            recording: format!("{}/il-y-a-{hours}-heures.webm", month(at)),
            mime: "audio/webm".into(),
            bytes: 26_000,
            measured: Some(seconds),
            request: json!({ "model": crate::TRANSCRIBER }).to_string(),
        })?;
        let done = Transcribed {
            waited: 1.2,
            heard: text.map(|_| seconds),
            text: text.map(Into::into),
            error: error.clone(),
            ..Transcribed::default()
        };
        store.end_dictation(voice, &done)?;
        match error {
            Some(error) => store.note_incident(person, learnanything::api::Trouble::Dictation, &error, at)?,
            None => store.spend(person, Expense::Dictation(seconds), &month(at), at)?,
        }
    }
    Ok(())
}
