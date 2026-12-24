//! Les règles que la base tient.

use super::*;
use crate::api::{Awaiting, Content, Language, Limits, OwnLimits, Trouble};

struct Scene {
    store: Store,
    alice: Person,
    bob: Person,
}

fn draft(name: &str) -> Draft {
    Draft { name: name.into(), goal: "Comprendre.".into(), start: None, language: Language::Fr }
}

fn scene() -> Scene {
    let store = Store::in_memory().unwrap();
    let alice = store.arrive("alice@exemple.com", false, 1).unwrap();
    let bob = store.arrive("bob@exemple.com", false, 2).unwrap();
    for (person, course) in [(&alice, "maths"), (&alice, "chimie"), (&bob, "piano")] {
        store.create_course(person.id, course, &draft(course), 10).unwrap();
    }
    Scene { store, alice, bob }
}

impl Scene {
    fn learn(&self, course: &str, title: &str) -> crate::api::Notion {
        self.store.learn(course, title, "Une explication.", 20).unwrap().unwrap()
    }

    fn tutor(&self, course: &str, text: &str) -> i64 {
        self.store.add_entry(course, Content::Tutor { text: text.into() }, 30).unwrap().id
    }
}

#[test]
fn une_adresse_garde_son_numero_d_une_visite_a_l_autre() {
    let Scene { store, alice, .. } = scene();
    let hour = 60 * 60 * 1000;
    let back = store.arrive("alice@exemple.com", false, hour).unwrap();
    assert_eq!(back.id, alice.id);
    let row = store.consumption("2026-12").unwrap().into_iter().find(|row| row.id == alice.id).unwrap();
    assert_eq!((row.arrived_at, row.seen_at), (1, hour));
    // Portier dit qui est propriétaire : cela peut changer.
    assert!(store.arrive("alice@exemple.com", true, hour).unwrap().owner);
}

#[test]
fn le_parcours_d_une_autre_n_existe_pas() {
    let Scene { store, alice, bob } = scene();
    let mut mine: Vec<String> = store.courses(alice.id).unwrap().into_iter().map(|course| course.id).collect();
    mine.sort();
    assert_eq!(mine, ["chimie", "maths"]);
    assert_eq!(store.course(bob.id, "maths").unwrap(), None);
    assert!(!store.edit_course(bob.id, "maths", &draft("à moi")).unwrap());
    assert_eq!(store.remove_course(bob.id, "maths").unwrap(), None);
    assert!(store.course(alice.id, "maths").unwrap().is_some());
}

#[test]
fn les_notions_d_ailleurs_sont_celles_de_ses_autres_parcours() {
    let scene = scene();
    scene.learn("maths", "Addition");
    let first = scene.learn("chimie", "Atome");
    scene.learn("piano", "Gamme");
    let elsewhere = |after| scene.store.learned_elsewhere("maths", after).unwrap();
    let chemistry = |title: &str| vec![Elsewhere { course: "chimie".into(), titles: vec![title.into()] }];
    assert_eq!(elsewhere(0), (chemistry("Atome"), first.id));
    // Ce que le tuteur sait déjà ne lui est pas redit.
    assert_eq!(elsewhere(first.id), (vec![], first.id));
    let second = scene.learn("chimie", "Molécule");
    assert_eq!(elsewhere(first.id), (chemistry("Molécule"), second.id));
}

#[test]
fn une_notion_ne_s_apprend_pas_deux_fois_mais_se_corrige() {
    let scene = scene();
    let store = &scene.store;
    scene.learn("maths", "Dérivée");
    let pente = scene.learn("maths", "Pente");
    assert_eq!((pente.rank, scene.learn("chimie", "Dérivée").rank), (2, 1), "ailleurs, c'est une autre");
    let again = store.learn("maths", " dérivée", "Autre.", 40).unwrap();
    assert!(matches!(again, Err(Refused::Known(known)) if known.title == "Dérivée"));

    let corrected = store.correct("maths", 2, Some("La pente"), "Mieux dit.", 50).unwrap().unwrap();
    assert_eq!((corrected.id, corrected.title.as_str()), (pente.id, "La pente"));
    let read = store.explanation(scene.alice.id, pente.id).unwrap().unwrap();
    assert_eq!((read.text.as_str(), read.corrected_at), ("Mieux dit.", Some(50)));
    assert_eq!(store.explanation(scene.bob.id, pente.id).unwrap(), None);
    assert!(matches!(store.correct("maths", 2, Some("Dérivée"), "x", 60).unwrap(), Err(Refused::Known(_))));
    assert_eq!(store.correct("maths", 9, None, "x", 60).unwrap(), Err(Refused::Unknown));
}

#[test]
fn la_discussion_se_lit_par_la_fin_puis_en_remontant() {
    let scene = scene();
    let ids: Vec<i64> = (0..5).map(|i| scene.tutor("maths", &format!("message {i}"))).collect();
    let read = |page: crate::api::Page| (page.entries.iter().map(|e| e.id).collect::<Vec<_>>(), page.earlier);
    assert_eq!(read(scene.store.page("maths", None, 2).unwrap()), (ids[3..].to_vec(), true));
    assert_eq!(read(scene.store.page("maths", Some(ids[3]), 3).unwrap()), (ids[..3].to_vec(), false));
    let after = |id| Some(scene.store.since("maths", id).unwrap()?.iter().map(|e| e.id).collect::<Vec<_>>());
    assert_eq!(after(ids[2]).as_deref(), Some(&ids[3..]));
    assert_eq!(after(ids[4]).as_deref(), Some(&[][..]), "à jour");
    assert_eq!(after(ids[4] + 1), None, "un élément qui n'existe pas, ou plus");
}

#[test]
fn le_dernier_element_dit_a_qui_c_est() {
    let scene = scene();
    let awaiting = || scene.store.course(scene.alice.id, "maths").unwrap().unwrap().awaiting;
    assert_eq!(awaiting(), Awaiting::Retry, "un parcours que le tuteur n'a jamais ouvert");
    scene.tutor("maths", "Combien font 2 + 3 ?");
    assert_eq!(awaiting(), Awaiting::Learner);
    scene.store.say("maths", "5", "cle-1", 40).unwrap();
    assert_eq!(awaiting(), Awaiting::Retry, "un arrêt brutal a emporté la réponse");
    assert!(scene.store.has_said("maths", "cle-1").unwrap() && !scene.store.has_said("chimie", "cle-1").unwrap());

    let failure = Content::Failure { text: "Raté.".into(), retry_at: None };
    let failed = scene.store.add_entry("maths", failure, 50).unwrap().id;
    assert_eq!(awaiting(), Awaiting::Retry);
    assert_eq!(scene.store.unanswered("maths").unwrap(), ["5"]);
    assert_eq!(scene.store.drop_failure("maths").unwrap(), Some(failed));
    assert_eq!(scene.store.drop_failure("maths").unwrap(), None, "le message de la personne reste");

    scene.store.say("maths", "allô ?", "cle-2", 60).unwrap();
    assert_eq!(scene.store.unanswered("maths").unwrap(), ["5", "allô ?"], "il doit répondre aux deux");
    scene.store.leave_session("maths").unwrap();
    assert_eq!(scene.store.unanswered("maths").unwrap(), ["allô ?"], "refusés : seul le dernier peut se retenter");
    scene.store.say("maths", "autre chose", "cle-3", 70).unwrap();
    assert_eq!(scene.store.unanswered("maths").unwrap(), ["autre chose"]);
    scene.tutor("maths", "Juste.");
    assert_eq!(scene.store.unanswered("maths").unwrap(), [""; 0]);
}

#[test]
fn supprimer_un_parcours_efface_tout_sauf_ce_qu_il_a_coute() {
    let scene = scene();
    let store = &scene.store;
    let notion = scene.learn("maths", "Addition");
    store.add_entry("maths", Content::Learned { notion: notion.id, title: notion.title }, 30).unwrap();
    store.open_session("maths", "session-1").unwrap();
    store.spend(scene.alice.id, Expense::Lesson(0.5), "2026-12", 30).unwrap();
    let voice = Voice { course: "maths".into(), recording: "a.webm".into(), ..Voice::default() };
    let dictation = store.begin_dictation(&voice).unwrap();
    assert!(store.end_dictation(dictation, &Transcribed::default()).unwrap());

    let removed = store.remove_course(scene.alice.id, "maths").unwrap().unwrap();
    assert_eq!(removed, Removed { session: Some("session-1".into()), recordings: vec!["a.webm".into()] });
    assert_eq!(store.notions(scene.alice.id).unwrap(), []);
    assert_eq!(store.dictations_since(0).unwrap(), (0, 0));
    assert_eq!(store.spent(scene.alice.id, "2026-12").unwrap().dollars, 0.5);
    // Ce qui arrive encore pour lui ne le fait pas revenir.
    assert!(!store.end_dictation(dictation, &Transcribed::default()).unwrap());
    assert!(!store.open_session("maths", "session-2").unwrap());
    let orphans = [store.begin_dictation(&voice).err(), store.say("maths", "Oui.", "cle", 50).err()];
    assert!(orphans.iter().all(|error| error.as_ref().is_some_and(is_orphan)), "{orphans:?}");
}

#[test]
fn les_comptes_se_tiennent_par_mois_et_par_personne() {
    let Scene { store, alice, bob } = scene();
    store.spend(alice.id, Expense::Lesson(1.0), "2026-11", 1).unwrap();
    store.spend(alice.id, Expense::Lesson(0.25), "2026-12", 2).unwrap();
    store.spend(alice.id, Expense::Summary(0.25), "2026-12", 3).unwrap();
    store.spend(alice.id, Expense::Dictation(90.0), "2026-12", 4).unwrap();
    assert_eq!(store.spent(alice.id, "2026-12").unwrap(), Spent { dollars: 0.5, minutes: 1.5 });
    assert_eq!(store.spent(bob.id, "2026-12").unwrap(), Spent::default());
    assert_eq!(store.months().unwrap(), ["2026-12", "2026-11"]);

    // Une dictée refusée ne coûte rien, mais compte dans la journée.
    store.spend(alice.id, Expense::Dictation(0.0), "2026-12", 5).unwrap();
    let back = |rank| store.dictation_back(alice.id, "2026-12", rank).unwrap();
    assert_eq!((back(1), back(2), back(3)), (Some(5), Some(4), None));

    store.set_limits(Limits { tutor: 7.0, dictation: 30.0 }).unwrap();
    assert_eq!(store.limits().unwrap(), Limits { tutor: 7.0, dictation: 30.0 });
    assert!(store.set_own_limits(bob.id, OwnLimits { tutor: Some(1.0), dictation: None }).unwrap());
    assert!(!store.set_own_limits(99, OwnLimits { tutor: None, dictation: None }).unwrap());
    let rows = store.consumption("2026-12").unwrap();
    let row = |id| rows.iter().find(|row| row.id == id).unwrap();
    assert_eq!((row(alice.id).dollars, row(alice.id).courses), (0.5, 2));
    assert_eq!(row(bob.id).limits.tutor, Some(1.0));
}

#[test]
fn les_incidents_se_lisent_mois_par_mois() {
    let Scene { store, alice, .. } = scene();
    for at in [5, 15, 25] {
        store.note_incident(alice.id, Trouble::Tutor, &format!("à {at}"), at).unwrap();
    }
    let read: Vec<String> = store.incidents(10, 25).unwrap().into_iter().map(|incident| incident.detail).collect();
    assert_eq!(read, ["à 15"]);
}

#[test]
fn seule_une_grosse_session_laissee_au_repos_se_resume_et_une_fois() {
    let scene = scene();
    let store = &scene.store;
    let resting = || store.at_rest(100, 200, 1000).unwrap();
    let active = |at| store.add_entry("maths", Content::Tutor { text: "…".into() }, at).unwrap();
    active(150);
    store.set_context("maths", 5000).unwrap();
    assert_eq!(resting(), [""; 0], "sans session, il n'y a rien à résumer");
    store.open_session("maths", "s").unwrap();
    assert_eq!(resting(), ["maths"]);
    store.set_context("maths", 900).unwrap();
    assert_eq!(resting(), [""; 0], "trop petite");
    store.set_context("maths", 5000).unwrap();
    store.set_rested("maths", 180).unwrap();
    assert_eq!(resting(), [""; 0], "déjà fait depuis le dernier message");
    active(190);
    assert_eq!(resting(), ["maths"]);
    active(250);
    assert_eq!(resting(), [""; 0], "elle y est encore");
}

#[test]
fn une_note_au_tuteur_se_donne_une_fois() {
    let scene = scene();
    let store = &scene.store;
    let note = || store.lesson("maths").unwrap().unwrap().note;
    store.leave_note("maths", "un").unwrap();
    let read = note();
    store.leave_note("maths", "deux").unwrap();
    store.set_told("maths", 0, read.as_deref()).unwrap();
    assert_eq!(note().as_deref(), Some("un\ndeux"), "elle a changé pendant le tour : elle attend le suivant");
    store.set_told("maths", 0, Some("un\ndeux")).unwrap();
    assert_eq!(note(), None);
}

#[test]
fn une_base_d_une_autre_version_ne_s_ouvre_pas() {
    let dossier = tempfile::tempdir().unwrap();
    let path = dossier.path().join("essai.db");
    drop(Store::open(&path).unwrap());
    drop(Store::open(&path).expect("la même version se rouvre"));
    Connection::open(&path).unwrap().pragma_update(None, "user_version", 99).unwrap();
    assert!(Store::open(&path).is_err());
}
