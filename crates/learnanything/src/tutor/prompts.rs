//! Ce qu'on dit au tuteur : ses règles, et ce que l'appli lui apprend de la personne au fil des messages.

use std::fmt::Write;

use crate::api::{Content, Entry, Notion};
use crate::store::{Elsewhere, Lesson};

const RULES: &str = include_str!("../../../../tuteur/REGLES.md");
/// La consigne suivie quand sa session est résumée.
pub const SUMMARY: &str = include_str!("../../../../tuteur/RESUME.md");

/// Ce qu'on rappelle d'un message ancien : assez pour s'y retrouver.
const LONGEST: usize = 2_000;

/// Ce qu'on attend de lui à ce tour.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Ouvrir le parcours.
    Opening,
    /// Répondre à ce que la personne a écrit depuis sa dernière parole.
    Answer(Vec<String>),
    /// Reprendre une réponse coupée en route, dont la personne a déjà lu ceci.
    Resume(String),
}

/// Son prompt système : les règles, puis ce qui est propre au parcours. Il change avec le parcours, jamais avec ce qui
/// s'apprend : il est en tête de la session, et le changer la ferait réécrire en entier au prix fort.
pub fn system(lesson: &Lesson) -> String {
    let start = lesson.start.as_deref().unwrap_or("Elle n'en a pas donné : à toi de trouver la première brique.");
    format!(
        "{}\n\n## L'objectif de la personne\n\n{}\n\n## Son point de départ\n\n{start}\n\n## La langue du cours\n\nLe {}.\n",
        RULES.trim_end(),
        lesson.goal,
        lesson.language.name(),
    )
}

/// Un message, avec ce que l'appli a à dire : ce qu'elle a appris dans ses autres parcours depuis le précédent, une note.
pub fn message(ask: &Ask, news: &[Elsewhere], note: Option<&str>) -> String {
    let mut told = match ask {
        Ask::Opening => "La personne vient d'ouvrir ce parcours et attend ta première explication.".to_string(),
        Ask::Answer(_) => String::new(),
        Ask::Resume(read) => cut_off(read),
    };
    if !news.is_empty() {
        let when = if *ask == Ask::Opening { "déjà appris" } else { "appris, depuis ton dernier message," };
        separate(&mut told);
        let _ = write!(told, "Elle a {when} dans ses autres parcours :\n{}", elsewhere(news));
    }
    if let Some(note) = note {
        separate(&mut told);
        told.push_str(note);
    }
    from_the_app(&told, ask)
}

/// La discussion sans les messages restés sans réponse. Le dernier vient à part. Un autre, que la personne a fait suivre d'un
/// second, Claude l'a peut-être refusé : le redonner ferait refuser aussi cette session.
fn answered(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
    let learner = |entry: &Entry| matches!(entry.content, Content::Learner { .. });
    let next = entries.iter().skip(1).map(Some).chain([None]);
    entries
        .iter()
        .zip(next)
        .filter(move |(entry, next)| !learner(entry) || next.is_some_and(|n| !learner(n)))
        .map(|(e, _)| e)
}

fn cut_off(read: &str) -> String {
    format!("Ta réponse a été coupée. Elle en a déjà lu ceci, écris la suite sans le redire :\n\n{read}")
}

/// Une notion qu'il a déclarée apprise, et dont on ne sait pas faire la fiche.
pub fn unexplained(title: &str) -> String {
    format!(
        "« {title} » n'a pas été enregistrée : aucun de tes messages ne l'explique sous ce titre. Si elle est apprise, \
         enregistre-la avec `creer_notion`."
    )
}

/// Le premier message d'une session neuve, dans un parcours déjà commencé : ce que l'ancienne savait.
pub fn recovery(ask: &Ask, here: &[Notion], news: &[Elsewhere], recent: &[Entry], note: Option<&str>) -> String {
    let mut told = "Tu reprends un parcours commencé, dont tu n'as plus la mémoire.".to_string();
    if !here.is_empty() {
        told.push_str("\n\nCe qu'elle a appris ici, dans l'ordre :");
        for notion in here {
            let _ = write!(told, "\n{}. {}", notion.rank, notion.title);
        }
    }
    if !news.is_empty() {
        let _ = write!(told, "\n\nCe qu'elle a appris dans ses autres parcours :\n{}", elsewhere(news));
    }
    let said: Vec<String> = answered(recent).filter_map(spoken).collect();
    if !said.is_empty() {
        let _ = write!(told, "\n\nLa fin de votre discussion :\n\n{}", said.join("\n\n"));
    }
    let cut = if let Ask::Resume(read) = ask { Some(cut_off(read)) } else { None };
    for more in [cut.as_deref(), note].into_iter().flatten() {
        separate(&mut told);
        told.push_str(more);
    }
    from_the_app(&told, ask)
}

fn from_the_app(told: &str, ask: &Ask) -> String {
    let note = if told.is_empty() { String::new() } else { format!("<appli>\n{told}\n</appli>") };
    match ask {
        Ask::Answer(said) if note.is_empty() => said.join("\n\n"),
        Ask::Answer(said) => format!("{note}\n\n{}", said.join("\n\n")),
        Ask::Opening | Ask::Resume(_) => note,
    }
}

fn separate(text: &mut String) {
    if !text.is_empty() {
        text.push_str("\n\n");
    }
}

pub fn elsewhere(courses: &[Elsewhere]) -> String {
    let line = |Elsewhere { course, titles }: &Elsewhere| format!("- « {course} » : {}", titles.join(" ; "));
    courses.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn spoken(entry: &Entry) -> Option<String> {
    let (who, text) = match &entry.content {
        Content::Learner { text, .. } => ("Elle", text),
        Content::Tutor { text } => ("Toi", text),
        Content::Learned { .. } | Content::Corrected { .. } | Content::Failure { .. } => return None,
    };
    let mut kept: String = text.chars().take(LONGEST).collect();
    if kept.len() < text.len() {
        kept.push('…');
    }
    Some(format!("[{who}]\n{kept}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Language;

    fn lesson(start: Option<&str>) -> Lesson {
        Lesson {
            course: "c".into(),
            person: 1,
            goal: "Décrocher le stage.".into(),
            start: start.map(Into::into),
            language: Language::Ru,
            session: None,
            told: 0,
            note: None,
        }
    }

    fn statistics() -> Vec<Elsewhere> {
        vec![Elsewhere { course: "Statistiques".into(), titles: vec!["Moyenne".into(), "Médiane".into()] }]
    }

    #[test]
    fn les_consignes_portent_les_regles_puis_le_parcours() {
        let system = system(&lesson(Some("Les additions.")));
        assert!(system.starts_with("# Tuteur"));
        assert!(system.contains("## L'objectif de la personne\n\nDécrocher le stage.\n"));
        assert!(system.ends_with("## Son point de départ\n\nLes additions.\n\n## La langue du cours\n\nLe russe.\n"));
        assert!(super::system(&lesson(None)).contains("Elle n'en a pas donné"));
    }

    #[test]
    fn les_regles_nomment_les_outils_qui_existent() {
        for tool in crate::tutor::tools::NAMES {
            assert!(RULES.contains(&format!("`{tool}`")), "{tool} n'est pas dans les règles");
        }
        assert!(SUMMARY.contains("`relire_notion`"));
    }

    fn answer(text: &str) -> Ask {
        Ask::Answer(vec![text.into()])
    }

    #[test]
    fn un_message_ordinaire_arrive_tel_quel() {
        assert_eq!(message(&answer("5 + 5 = 10"), &[], None), "5 + 5 = 10");
    }

    #[test]
    fn ce_qui_s_apprend_ailleurs_accompagne_le_message() {
        assert_eq!(
            message(&answer("oui"), &statistics(), None),
            "<appli>\nElle a appris, depuis ton dernier message, dans ses autres parcours :\n\
             - « Statistiques » : Moyenne ; Médiane\n</appli>\n\noui"
        );
        let opening = message(&Ask::Opening, &statistics(), None);
        assert!(opening.contains("vient d'ouvrir ce parcours") && opening.contains("déjà appris dans ses autres"));
        let noted = message(&answer("oui"), &[], Some("Une note."));
        assert_eq!(noted, "<appli>\nUne note.\n</appli>\n\noui");
    }

    #[test]
    fn une_session_neuve_recoit_ce_que_l_ancienne_savait() {
        let notion =
            Notion { id: 7, course: "c".into(), rank: 1, title: "Addition".into(), terms: vec![], learned_at: 0 };
        let entry = |content| Entry { id: 1, at: 0, content };
        let learner = |text: &str| entry(Content::Learner { text: text.into(), key: None });
        let recent = [
            learner("Un message refusé."),
            learner("Un autre."),
            entry(Content::Tutor { text: "Combien font 2 + 3 ?".into() }),
            learner("5"),
        ];
        let text = recovery(&answer("5"), &[notion], &statistics(), &recent, Some("Une note."));
        for part in ["1. Addition", "« Statistiques »", "[Toi]\nCombien font 2 + 3 ?", "Une note."] {
            assert!(text.contains(part), "{part} manque dans :\n{text}");
        }
        assert!(text.contains("[Elle]\nUn autre."));
        assert!(!text.contains("refusé"));
        assert!(text.ends_with("</appli>\n\n5") && text.matches('5').count() == 1, "{text}");
    }
}
