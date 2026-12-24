//! Les autres, pour la gestion : cinq personnes inventées, ce qu'elles ont consommé en trois mois, et ce qui a cloché.

use jiff::{Span, ToSpan};
use learnanything::api::{Instant, Language, OwnLimits, Trouble};
use learnanything::store::{Draft, Expense, Store};

use super::story::{ago, month};
use crate::portier::email;

struct Friend {
    name: &'static str,
    /// Il y a combien de jours elle est arrivée, et combien d'heures elle est venue pour la dernière fois.
    arrived: i64,
    seen: i64,
    limits: OwnLimits,
    courses: &'static [(&'static str, Language, &'static [&'static str])],
    /// Des dollars de tuteur et des minutes de dictée : ce mois-ci, puis en remontant.
    spent: [(f64, f64); 3],
    /// Ce qui n'a pas marché, et il y a combien d'heures.
    troubles: &'static [(i64, Trouble, &'static str)],
}

const ORDINARY: OwnLimits = OwnLimits { tutor: None, dictation: None };

const FRIENDS: [Friend; 5] = [
    Friend {
        name: "lea",
        arrived: 74,
        seen: 3,
        limits: ORDINARY,
        courses: &[
            (
                "Concours d'infirmière",
                Language::Fr,
                &["Fraction", "Proportion", "Règle de trois", "Débit", "Concentration"],
            ),
            ("Anglais médical", Language::En, &["Patient", "Symptom", "Prescription"]),
        ],
        spent: [(4.31, 22.5), (3.87, 14.0), (2.12, 6.5)],
        troubles: &[(5, Trouble::Dictation, "Gemini refuse (503) : The model is overloaded. Please try again later.")],
    },
    Friend {
        name: "noe",
        arrived: 61,
        seen: 26,
        limits: OwnLimits { tutor: None, dictation: Some(180.0) },
        courses: &[(
            "Solfège",
            Language::Fr,
            &["Son", "Hauteur", "Note", "Octave", "Portée", "Clé de sol", "Ronde", "Blanche"],
        )],
        spent: [(2.76, 97.0), (4.05, 118.5), (0.94, 21.0)],
        troubles: &[
            (27, Trouble::Tutor, "API Error: 529 Overloaded. This is a server-side issue, usually temporary."),
            (170, Trouble::Dictation, "Gemini ne répond pas : error sending request"),
        ],
    },
    Friend {
        name: "ines",
        arrived: 33,
        seen: 9,
        limits: ORDINARY,
        courses: &[
            ("Algèbre linéaire", Language::Fr, &["Vecteur", "Norme", "Produit scalaire", "Matrice", "Transposée"]),
            ("Python", Language::Fr, &["Variable", "Fonction", "Liste", "Boucle"]),
        ],
        spent: [(5.18, 0.0), (1.6, 0.0), (0.0, 0.0)],
        troubles: &[],
    },
    Friend {
        name: "samir",
        arrived: 6,
        seen: 51,
        limits: ORDINARY,
        courses: &[("Monter une entreprise", Language::Fr, &["Chiffre d'affaires", "Charge"])],
        spent: [(0.42, 3.5), (0.0, 0.0), (0.0, 0.0)],
        troubles: &[(52, Trouble::Tutor, "rien reçu de Claude Code en 180 s")],
    },
    Friend {
        name: "oksana",
        arrived: 80,
        seen: 24 * 31,
        limits: OwnLimits { tutor: Some(8.0), dictation: None },
        courses: &[("Французька для роботи", Language::Uk, &["Привітання", "Артикль", "Дієслово être"])],
        spent: [(0.0, 0.0), (1.38, 9.0), (6.74, 33.0)],
        troubles: &[],
    },
];

pub fn meet(store: &Store, now: Instant) {
    for friend in &FRIENDS {
        let (arrived, seen) = (ago(friend.arrived.days(), now), ago(friend.seen.hours(), now));
        let address = email(friend.name);
        let person = store.arrive(&address, false, arrived).unwrap().id;
        store.arrive(&address, false, seen).unwrap();
        store.set_own_limits(person, friend.limits).unwrap();
        for (rank, (name, language, notions)) in friend.courses.iter().enumerate() {
            let course = format!("{}-{}", friend.name, rank + 1);
            let draft = Draft { name: (*name).into(), goal: (*name).into(), start: None, language: *language };
            store.create_course(person, &course, &draft, arrived).unwrap();
            for title in *notions {
                store.learn(&course, title, title, seen).unwrap().expect("une notion neuve");
            }
        }
        for (months, (dollars, minutes)) in friend.spent.into_iter().enumerate() {
            let at = ago(Span::new().months(months as i64), now);
            for expense in [Expense::Lesson(dollars), Expense::Dictation(minutes * 60.0)] {
                store.spend(person, expense, &month(at), at).unwrap();
            }
        }
        for (hours, what, detail) in friend.troubles {
            store.note_incident(person, *what, detail, ago(hours.hours(), now)).unwrap();
        }
    }
}
