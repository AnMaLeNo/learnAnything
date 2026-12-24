//! Un tuteur sans modèle : il donne un cours écrit d'avance, une notion par message, et suit ce que la personne répond comme
//! le demande `tuteur/REGLES.md`. Il ne juge pas une réponse : elle est toujours juste.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Teaching {
    /// Dans l'ordre. La première est celle qui est en cours quand la session commence.
    pub lessons: Vec<Lesson>,
    pub words: Words,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lesson {
    pub title: String,
    pub explanation: String,
    pub question: String,
    /// Ce qu'il dit d'une bonne réponse.
    pub right: String,
    /// La même notion prise autrement, pour qui n'a pas compris.
    pub again: Option<Again>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Again {
    pub explanation: String,
    pub question: String,
}

/// Ce qu'il dit autour des notions, dans la langue du cours.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Words {
    /// Avant la première notion.
    pub opening: String,
    /// Elle la connaissait déjà.
    pub known: String,
    /// Elle n'a pas compris.
    pub lost: String,
    /// Elle demande où on en était.
    pub reminder: String,
    /// Elle revient sur une autre notion.
    pub aside: String,
    /// Le cours écrit d'avance s'arrête là.
    pub over: String,
}

/// Ce qu'une personne fait d'une question, d'après ses mots : ceux que la page lui propose, en français et en russe.
const KNOWN: [&str; 2] = ["connais déjà", "уже знаю"];
const LOST: [&str; 4] = ["pas compris", "autre exemple", "непонятно", "один пример"];
/// « panne » : la démonstration vient d'en montrer une, et on réessaie.
const RETURNING: [&str; 3] = ["où on en était", "напомни", "panne"];
const ELSEWHERE: [&str; 4] = ["explique-moi", "interroge-moi", "объясни мне", "проверь меня"];

/// Une question, dans le bloc que la page met en valeur.
fn asking(question: &str) -> String {
    let lines: Vec<String> = question.lines().map(|line| format!("> {line}").trim_end().to_owned()).collect();
    format!("> [!question]\n{}", lines.join("\n"))
}

/// Une notion, dans la forme que la page attend : son titre, son explication, sa question.
pub fn section(title: &str, explanation: &str, question: &str) -> String {
    format!("## {title}\n\n{explanation}\n\n{}", asking(question))
}

/// La ligne par laquelle il enregistre une notion qu'il a expliquée.
pub fn declared(title: &str) -> String {
    format!("> [!appris] {title}")
}

impl Lesson {
    /// Une notion quelconque, pour un tuteur sans consigne.
    fn numbered(rank: usize) -> Self {
        Self {
            title: format!("Notion {rank}"),
            explanation: format!("Explication {rank}."),
            question: format!("Question {rank} ?"),
            right: format!("Juste pour la notion {rank}."),
            again: None,
        }
    }

    /// Le message qui l'enseigne.
    pub fn message(&self) -> String {
        section(&self.title, &self.explanation, &self.question)
    }
}

/// Sans consigne, il enseigne « Notion 1 », puis « Notion 2 »… et enregistre chacune au message suivant. `said` : ce que la
/// personne vient d'écrire, vide si c'est l'appli qui parle. `written` : tout ce qu'il a écrit dans cette session.
pub fn ordinary(said: &str, written: &str) -> String {
    let taught = written.matches("## Notion ").count();
    let next = Lesson::numbered(taught + 1).message();
    if taught == 0 || said.is_empty() {
        return next;
    }
    let last = Lesson::numbered(taught);
    format!("{}\n\n{}\n\n{next}", last.right, declared(&last.title))
}

impl Teaching {
    /// Ce qu'il répond.
    pub fn answer(&self, said: &str, written: &str) -> String {
        let taught = |lesson: &&Lesson| written.contains(&declared(&lesson.title));
        let done = self.lessons.iter().take_while(taught).count();
        let Some(lesson) = self.lessons.get(done) else { return self.words.over.clone() };
        let next = self.lessons.get(done + 1).map_or(self.words.over.clone(), Lesson::message);
        let understood = |why: &str| format!("{why}\n\n{}\n\n{next}", declared(&lesson.title));

        let said = said.to_lowercase();
        let hears = |phrases: &[&str]| phrases.iter().any(|phrase| said.contains(phrase));
        match &lesson.again {
            _ if said.is_empty() && written.is_empty() => format!("{}\n\n{}", self.words.opening, lesson.message()),
            _ if said.is_empty() => lesson.message(),
            _ if hears(&KNOWN) => understood(&self.words.known),
            Some(again) if hears(&LOST) => {
                format!("{}\n\n{}", self.words.lost, section(&lesson.title, &again.explanation, &again.question))
            }
            // Sans redire l'explication : sa fiche la prendrait deux fois.
            _ if hears(&RETURNING) => format!("{}\n\n{}", self.words.reminder, asking(&lesson.question)),
            _ if hears(&ELSEWHERE) => format!("{}\n\n{}", self.words.aside, asking(&lesson.question)),
            _ => understood(&lesson.right),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn teaching() -> Teaching {
        let lesson = |title: &str| Lesson {
            title: title.into(),
            explanation: format!("Ce qu'est {title}."),
            question: "Combien ?\nEt pourquoi ?".into(),
            right: "C'est ça.".into(),
            again: Some(Again { explanation: format!("{title}, autrement."), question: "Et là ?".into() }),
        };
        let words = Words {
            opening: "Bienvenue.".into(),
            known: "Passons.".into(),
            lost: "Reprenons.".into(),
            reminder: "On en était là.".into(),
            aside: "Plus tard.".into(),
            over: "Fini.".into(),
        };
        Teaching { lessons: vec![lesson("A"), lesson("B")], words }
    }

    #[test]
    fn une_reponse_enregistre_la_notion_et_passe_a_la_suivante() {
        let b = "## B\n\nCe qu'est B.\n\n> [!question]\n> Combien ?\n> Et pourquoi ?";
        let first = teaching().answer("Douze.", "");
        assert_eq!(first, format!("C'est ça.\n\n> [!appris] A\n\n{b}"));
        assert_eq!(teaching().answer("", &first), b, "l'appli lui demande de reprendre");
        assert!(teaching().answer("", "").starts_with("Bienvenue.\n\n## A\n\n"));
        assert_eq!(teaching().answer("Douze.", &first), "C'est ça.\n\n> [!appris] B\n\nFini.");
        assert_eq!(teaching().answer("Douze.", "> [!appris] A\n> [!appris] B"), "Fini.");
    }

    #[test]
    fn il_suit_les_debuts_de_phrase_de_la_page() {
        assert!(teaching().answer("Je connais déjà.", "").starts_with("Passons.\n\n> [!appris] A\n\n## B"));
        let question = "> [!question]\n> Combien ?\n> Et pourquoi ?";
        assert_eq!(teaching().answer("Rappelle-moi où on en était", ""), format!("On en était là.\n\n{question}"));
        assert_eq!(teaching().answer("Réexplique-moi « Z ».", ""), format!("Plus tard.\n\n{question}"));
        // Le même titre : la fiche réunira les deux explications.
        let again = "Reprenons.\n\n## A\n\nA, autrement.\n\n> [!question]\n> Et là ?";
        assert_eq!(teaching().answer("Je n’ai pas compris", ""), again);
    }

    #[test]
    fn sans_consigne_il_enregistre_au_message_suivant_ce_qu_il_vient_d_enseigner() {
        let first = "## Notion 1\n\nExplication 1.\n\n> [!question]\n> Question 1 ?";
        assert_eq!(ordinary("", ""), first);
        let second = "Juste pour la notion 1.\n\n> [!appris] Notion 1\n\n## Notion 2\n\n";
        assert!(ordinary("Oui.", first).starts_with(second));
    }
}
