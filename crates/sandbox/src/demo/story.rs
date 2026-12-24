//! Un parcours raconté dans un fichier de `demo/`, qu'on relit et corrige sans toucher au code :
//!
//! ```text
//! nom : Statistiques            l'en-tête : un champ par ligne
//! --- séance 19 19:04           il y a 19 jours, à 19 h 04 ; ou « il y a 35 minutes »
//! === Addition                  une notion, et son explication
//! --- question                  la question qui la suit
//! --- elle                      ce que la personne répond
//! --- retour                    ce que le tuteur en dit, avant de reprendre la notion
//! --- autrement                 la même notion sous un autre angle, qui a sa question aussi
//! --- appris                    la notion est comprise : ce que le tuteur en dit, en tête du message suivant
//! --- aussi Multiplication      une notion qu'elle connaissait, et son explication, enregistrée par un outil
//! --- corrige Moyenne           la nouvelle explication d'une notion apprise plus tôt, par un outil aussi
//! --- juste                     dans une notion à venir : ce que le faux tuteur dira d'une réponse
//! ```
//!
//! Les notions qui ont un `juste` ne sont pas encore apprises. La première est en attente de réponse ; le faux tuteur
//! enseignera les suivantes.

use jiff::civil::Time;
use jiff::{Span, ToSpan, ZonedDateTime};
use learnanything::api::{Content, Instant, Language};
use learnanything::store::{Draft, Expense, Store};

use crate::claude_code::teaching::{Again, Lesson, Teaching, Words, declared, section};

pub struct Story {
    pub draft: Draft,
    past: Vec<Beat>,
    /// La suite, que le faux tuteur sait donner.
    pub teaching: Teaching,
}

/// Ce qui s'est passé, dans l'ordre.
enum Beat {
    /// La personne vient, ou revient.
    Sitting(String),
    Learner(String),
    Tutor(String),
    /// Une notion que le tuteur vient de déclarer apprise dans son message, et sa fiche.
    Declared(String, String),
    /// Une notion qu'il a enregistrée, ou corrigée, par un outil : la discussion le montre.
    Created(String, String),
    Corrected(String, String),
}

/// Une ligne `=== Titre` ou `--- mot précision`, et le texte qui la suit.
struct Part {
    mark: String,
    about: String,
    text: String,
}

fn parts(file: &str) -> Vec<Part> {
    let mut parts = vec![Part { mark: "en-tête".into(), about: String::new(), text: String::new() }];
    for line in file.lines() {
        if let Some(title) = line.strip_prefix("=== ") {
            parts.push(Part { mark: "notion".into(), about: title.into(), text: String::new() });
        } else if let Some(mark) = line.strip_prefix("--- ") {
            let (mark, about) = mark.split_once(' ').unwrap_or((mark, ""));
            parts.push(Part { mark: mark.into(), about: about.into(), text: String::new() });
        } else if let Some(part) = parts.last_mut() {
            part.text += line;
            part.text.push('\n');
        }
    }
    for part in &mut parts {
        part.text = part.text.trim().to_owned();
    }
    parts
}

impl Story {
    pub fn read(file: &str) -> Self {
        let mut parts = parts(file);
        let header = parts.remove(0).text;
        let field = |name: &str| {
            let line = header.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(" : "));
            line.map(str::to_owned)
        };
        let known = |name: &str| field(name).unwrap_or_else(|| panic!("l'en-tête n'a pas de « {name} »"));
        let code = known("langue");
        let mut story = Self {
            draft: Draft {
                name: known("nom"),
                goal: known("objectif"),
                start: field("départ"),
                language: Language::ALL.into_iter().find(|language| language.code() == code).expect("une langue"),
            },
            past: Vec::new(),
            teaching: Teaching {
                lessons: Vec::new(),
                words: Words {
                    opening: field("ouverture").unwrap_or_default(),
                    known: known("connu"),
                    lost: known("perdu"),
                    reminder: known("rappel"),
                    aside: known("détour"),
                    over: known("fin"),
                },
            },
        };
        // Ce qui précède la première notion : la séance où le parcours s'est ouvert.
        let first = parts.iter().position(|part| part.mark == "notion").expect("au moins une notion");
        let opening = parts.drain(..first).map(|part| Beat::Sitting(part.about));
        story.past.extend(opening);
        // Ce que le tuteur a à dire avant la prochaine notion, dans le même message.
        let mut before = String::new();
        while !parts.is_empty() {
            let end = parts.iter().skip(1).position(|part| part.mark == "notion").map_or(parts.len(), |next| next + 1);
            let notion: Vec<Part> = parts.drain(..end).collect();
            if notion.iter().any(|part| part.mark == "juste") {
                story.teaching.lessons.push(to_come(&notion));
            } else {
                learned(&notion, &mut before, &mut story.past);
            }
        }
        if let (Some(waiting), false) = (story.teaching.lessons.first(), story.past.is_empty()) {
            story.past.push(Beat::Tutor(after(&mut before, &waiting.message())));
        }
        story
    }

    /// Écrit tout ce qui s'est passé, par le vrai `Store`, comme si la personne l'avait vécu.
    pub fn tell(&self, store: &Store, person: i64, course: &str, now: Instant) {
        let mut at = now;
        let mut read = 0;
        for (rank, beat) in self.past.iter().enumerate() {
            match beat {
                Beat::Sitting(when) => {
                    at = instant(when, now);
                    if rank == 0 {
                        store.create_course(person, course, &self.draft, at).unwrap();
                    }
                }
                Beat::Learner(text) => {
                    // Le temps de lire, de réfléchir et d'écrire.
                    at += 20_000 + 40 * read + 90 * length(text);
                    store.say(course, text, &format!("demo-{rank}"), at).unwrap();
                    read = 0;
                }
                Beat::Tutor(text) => {
                    if read == 0 {
                        at += 3_000;
                        let dollars = 0.04 + 0.000_02 * length(text) as f64;
                        store.spend(person, Expense::Lesson(dollars), &month(at), at).unwrap();
                    }
                    at += 4 * length(text);
                    read += length(text);
                    store.add_entry(course, Content::Tutor { text: text.clone() }, at).unwrap();
                }
                Beat::Declared(title, card) => {
                    store.learn(course, title, card, at).unwrap().expect("une notion neuve");
                }
                Beat::Created(title, card) => {
                    let notion = store.learn(course, title, card, at).unwrap().expect("une notion neuve");
                    let entry = Content::Learned { notion: notion.id, title: notion.title };
                    store.add_entry(course, entry, at).unwrap();
                }
                Beat::Corrected(title, card) => {
                    let notions = store.notions_of(course).unwrap();
                    let rank = notions.iter().find(|notion| notion.title == *title).expect("une notion apprise").rank;
                    let notion = store.correct(course, rank, None, card, at).unwrap().expect("une correction");
                    let entry = Content::Corrected { notion: notion.id, title: notion.title };
                    store.add_entry(course, entry, at).unwrap();
                }
            }
        }
        assert!(at < now, "« {} » finit dans l'avenir", self.draft.name);
    }
}

/// Ce message, précédé de ce que le tuteur avait à dire avant.
fn after(before: &mut String, message: &str) -> String {
    format!("{}\n\n{message}", std::mem::take(before)).trim().to_owned()
}

/// Une notion déjà apprise : la suite des échanges.
fn learned(notion: &[Part], before: &mut String, beats: &mut Vec<Beat>) {
    let title = &notion[0].about;
    let mut explanation = notion[0].text.as_str();
    let mut card = explanation.to_owned();
    for Part { mark, about, text } in &notion[1..] {
        match mark.as_str() {
            "question" => beats.push(Beat::Tutor(after(before, &section(title, explanation, text)))),
            "elle" => beats.push(Beat::Learner(text.clone())),
            "retour" => before.clone_from(text),
            "autrement" => {
                explanation = text;
                card = format!("{card}\n\n{text}");
            }
            "appris" => {
                *before = format!("{text}\n\n{}", declared(title));
                beats.push(Beat::Declared(title.clone(), card.clone()));
            }
            // Un outil coupe la réponse : ce qui précède est déjà un message.
            "aussi" => {
                beats.push(Beat::Tutor(after(before, "")));
                beats.push(Beat::Created(about.clone(), text.clone()));
            }
            "corrige" => beats.push(Beat::Corrected(about.clone(), text.clone())),
            "séance" => beats.push(Beat::Sitting(about.clone())),
            unknown => panic!("« {title} » : que veut dire « {unknown} » ?"),
        }
    }
}

/// Une notion que le faux tuteur enseignera.
fn to_come(notion: &[Part]) -> Lesson {
    let text = |mark: &str, rank: usize| {
        let part = notion.iter().filter(|part| part.mark == mark).nth(rank);
        part.unwrap_or_else(|| panic!("« {} » n'a pas de « {mark} »", notion[0].about)).text.clone()
    };
    Lesson {
        title: notion[0].about.clone(),
        explanation: notion[0].text.clone(),
        question: text("question", 0),
        right: text("juste", 0),
        again: Some(Again { explanation: text("autrement", 0), question: text("question", 1) }),
    }
}

fn length(text: &str) -> i64 {
    text.chars().count() as i64
}

fn local(at: Instant) -> ZonedDateTime {
    jiff::Timestamp::from_millisecond(at).unwrap().to_zoned_datetime(jiff::tz::TimeZone::system())
}

/// Le mois d'un instant, tel que la base l'écrit : `2026-12`.
pub fn month(at: Instant) -> String {
    local(at).strftime("%Y-%m").to_string()
}

/// `now`, moins ce temps.
pub fn ago(span: Span, now: Instant) -> Instant {
    local(now).checked_sub(span).unwrap().timestamp().as_millisecond()
}

/// « 19 19:04 » : il y a 19 jours, à 19 h 04. « il y a 35 minutes », sinon.
fn instant(when: &str, now: Instant) -> Instant {
    if let Some(minutes) = when.strip_prefix("il y a ").and_then(|rest| rest.strip_suffix(" minutes")) {
        return ago(minutes.parse::<i64>().unwrap().minutes(), now);
    }
    let (days, time) = when.split_once(' ').expect("un nombre de jours et une heure");
    let day = local(now).checked_sub(days.parse::<i64>().unwrap().days()).unwrap();
    let time: Time = time.parse().unwrap();
    day.with().time(time).build().unwrap().timestamp().as_millisecond()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: [&str; 4] = [
        include_str!("../../demo/statistiques.md"),
        include_str!("../../demo/chimie.md"),
        include_str!("../../demo/notes.md"),
        include_str!("../../demo/apprendre.md"),
    ];

    /// Tout ce que dit le tuteur dans un parcours : ce qu'il a dit, et ce qu'il dira.
    fn messages(story: &Story) -> Vec<String> {
        let past = story.past.iter().filter_map(|beat| match beat {
            Beat::Tutor(text) => Some(text.clone()),
            _ => None,
        });
        past.chain(story.teaching.lessons.iter().map(Lesson::message)).collect()
    }

    #[test]
    fn un_cours_se_raconte_dans_l_ordre() {
        let story = Story::read(FILES[0]);
        let learned: Vec<&str> = story
            .past
            .iter()
            .filter_map(|beat| match beat {
                Beat::Declared(title, _) | Beat::Created(title, _) => Some(title.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(learned[..4], ["Addition", "Soustraction", "Multiplication", "Division"]);
        assert!(learned.len() >= 28, "une trentaine de notions : {}", learned.len());
        let waiting = &story.teaching.lessons[0].title;
        assert!(!learned.contains(&waiting.as_str()), "{waiting} attend encore sa réponse");
        assert!(matches!(story.past.last(), Some(Beat::Tutor(text)) if text.contains(waiting.as_str())));
    }

    /// Les consignes du tuteur (`tuteur/REGLES.md`) valent aussi pour celui qui fait semblant.
    #[test]
    fn les_messages_et_les_dessins_ont_la_forme_demandee_au_tuteur() {
        for file in FILES {
            for message in messages(&Story::read(file)) {
                assert!(message.matches("[!question]").count() <= 1, "une question par message : {message}");
                assert_eq!(message.matches("```").count() % 2, 0, "un bloc ouvert : {message}");
                assert_eq!(message.replace("\\$", "").matches('$').count() % 2, 0, "une formule ouverte : {message}");
                for drawing in message.split("```svg\n").skip(1).filter_map(|rest| rest.split("```").next()) {
                    let start = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 340 ";
                    let (opening, inside) = drawing.split_once(">\n").unwrap();
                    assert!(opening.starts_with(start) && opening.matches('"').count() == 4, "{opening}");
                    assert!(inside.starts_with("<title>"), "d'abord ce qu'on y voit : {inside}");
                }
            }
        }
    }
}
