//! Reprend les données de la version d'avant (décembre 2026) dans la base de la nouvelle.
//!
//! Il lit l'ancien dossier sans rien y changer, écrit dans un nouveau, et refuse d'écrire par-dessus une base. À supprimer une
//! fois la bascule faite.

mod old;
mod rewrite;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail, ensure};
use learnanything::api::{Content, Language, Limits, Notion, OwnLimits};
use learnanything::store::{Draft, Expense, Store, Transcribed, Voice};
use learnanything::{DATABASE, RECORDINGS};

use old::{Course, Old, Said};

const USAGE: &str = "\
bascule <anciennes données> <ancien dossier de Claude> <nouvelles données> <nouveau dossier de Claude>

Le tuteur travaillera dans /donnees/tuteur, comme dans l'image. Ailleurs, dis-le en cinquième.";

/// Le dossier de travail du tuteur dans l'image : Claude Code range ses sessions d'après lui.
const DESK: &str = "/donnees/tuteur";

fn main() -> anyhow::Result<()> {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let (from, desk) = match &arguments[..] {
        [data, claude, new_data, new_claude] => ([data, claude, new_data, new_claude], PathBuf::from(DESK)),
        [data, claude, new_data, new_claude, desk] => ([data, claude, new_data, new_claude], desk.clone()),
        _ => bail!("{USAGE}"),
    };
    let [data, claude, new_data, new_claude] = from;
    let told = migrate(data, claude, new_data, new_claude, &desk)?;
    println!("{told}");
    Ok(())
}

/// Ce qui a été repris, une ligne par personne et par parcours.
fn migrate(data: &Path, claude: &Path, new_data: &Path, new_claude: &Path, desk: &Path) -> anyhow::Result<String> {
    let old = Old::read(data)?;
    let database = new_data.join(DATABASE);
    ensure!(!database.exists(), "{} existe déjà : je n'écris pas par-dessus", database.display());
    fs::create_dir_all(new_data)?;
    let store = Store::open(&database)?;

    let mut told = Vec::new();
    store.set_limits(Limits { tutor: old.people.limite, dictation: old.people.limite_dictee })?;
    let mut people = HashMap::new();
    for (key, person) in &old.people.personnes {
        let arrived = old::instant(&person.arrivee_le)?;
        let id = store.arrive(&person.email, person.proprietaire, arrived)?.id;
        store.set_own_limits(id, OwnLimits { tutor: person.limite, dictation: person.limite_dictee })?;
        // Sa dernière visite connue est sa dernière dépense.
        if let Some(last) = old.expenses.iter().rfind(|e| e.personne == *key) {
            store.arrive(&person.email, person.proprietaire, old::instant(&last.le)?)?;
        }
        people.insert(key.as_str(), id);
    }

    let sessions = new_claude.join("projects").join(folder_of(desk));
    let mut courses = HashMap::new();
    for course in &old.courses {
        let owner = course.meta.personne.as_deref().and_then(|key| people.get(key));
        let Some(&person) = owner else {
            told.push(format!("  laissé de côté, il n'est à personne : {}", course.id));
            continue;
        };
        let id = learnanything::new_course_id();
        told.push(take_course(&store, course, person, &id)?);
        if let Some(session) = &course.meta.session {
            let name = format!("{session}.jsonl");
            let file = claude.join("projects").join(format!("-donnees-parcours-{}", course.id)).join(&name);
            if file.is_file() {
                fs::create_dir_all(&sessions)?;
                fs::copy(&file, sessions.join(&name))?;
                store.open_session(&id, session)?;
                store.set_context(&id, course.meta.contexte.unwrap_or(0))?;
                told.push("    la mémoire du tuteur suit".into());
            } else {
                told.push("    sa session n'est plus là : le tuteur repartira des notions et de la discussion".into());
            }
        }
        courses.insert(course.id.as_str(), id);
    }

    for expense in &old.expenses {
        let Some(&person) = people.get(expense.personne.as_str()) else { continue };
        let what = match expense.quoi.as_str() {
            "dictee" => Expense::Dictation(expense.secondes),
            "compactage" => Expense::Summary(expense.dollars),
            _ => Expense::Lesson(expense.dollars),
        };
        store.spend(person, what, &expense.mois, old::instant(&expense.le)?)?;
    }
    told.push(format!("{} dépenses", old.expenses.len()));

    let mut voices = 0;
    for dictation in &old.dictations {
        // Une dictée d'un parcours qui n'existe plus n'a plus où aller, ni celle dont la voix n'a pas été gardée.
        let (Some(course), Some(name)) = (courses.get(dictation.parcours.as_str()), &dictation.audio) else { continue };
        let copy = new_data.join(RECORDINGS).join(name);
        fs::create_dir_all(copy.parent().context("le mois d'une voix")?)?;
        fs::copy(data.join("dictees").join(name), copy).with_context(|| format!("la voix {name}"))?;
        voices += 1;
        let id = store.begin_dictation(&Voice {
            course: course.clone(),
            at: old::instant(&dictation.le)?,
            recording: name.clone(),
            mime: dictation.genre.clone(),
            bytes: dictation.octets,
            measured: dictation.duree_navigateur,
            request: dictation.demande.to_string(),
        })?;
        let done = Transcribed {
            waited: dictation.delai,
            heard: dictation.secondes,
            response: dictation.reponse.as_ref().map(ToString::to_string),
            text: dictation.texte.clone(),
            invented: dictation.invente,
            error: dictation.erreur.clone(),
        };
        store.end_dictation(id, &done)?;
    }
    told.push(format!("{voices} dictées sur {}, avec leur voix", old.dictations.len()));
    Ok(told.join("\n"))
}

fn take_course(store: &Store, course: &Course, person: i64, id: &str) -> anyhow::Result<String> {
    let meta = &course.meta;
    let language = rewrite::language(course.said.iter().filter_map(|said| match said {
        Said::Tutor { texte, .. } => Some(texte.as_str()),
        _ => None,
    }));
    let draft = Draft {
        name: meta.nom.clone(),
        goal: meta.objectif.clone(),
        // « Partir de mes notions » : c'est maintenant ce que fait le tuteur quand on ne dit rien.
        start: Some(meta.depart.trim().to_string()).filter(|start| !start.is_empty() && !meta.depuis_notions),
        language,
    };
    store.create_course(person, id, &draft, old::instant(&meta.cree_le)?)?;

    let mut notions: Vec<Notion> = Vec::new();
    for node in &course.nodes {
        let learned = store.learn(id, &node.titre, &node.explication, old::instant(&node.cree_le)?)?;
        let notion = learned.map_err(|_| anyhow::anyhow!("deux notions du même titre : {}", node.titre))?;
        notions.push(notion);
    }

    let mut entries = 0;
    for (rank, said) in course.said.iter().enumerate() {
        let (content, at) = match said {
            // La page l'envoyait d'elle-même à la création : la personne ne l'a jamais écrit.
            Said::Learner { texte, .. } if rank == 0 && texte == "Commençons." => continue,
            Said::Learner { texte, le } => (Content::Learner { text: texte.clone(), key: None }, le),
            Said::Tutor { texte, le } => (Content::Tutor { text: rewrite::question(texte) }, le),
            Said::Tool { outil, entree, le } if outil == "creer_noeud" => {
                let titre = entree.titre.as_deref().unwrap_or_default();
                let Some(notion) = notions.iter().find(|notion| notion.title == rewrite::tidy(titre)) else { continue };
                (Content::Learned { notion: notion.id, title: notion.title.clone() }, le)
            }
            Said::Tool { .. } | Said::Failure { .. } => continue,
        };
        store.add_entry(id, content, old::instant(at)?)?;
        entries += 1;
    }
    ensure!(store.notions_of(id)?.len() == course.nodes.len(), "des notions manquent dans {}", course.id);
    Ok(format!(
        "  « {} » ({}) : {} notions, {entries} éléments de discussion, en {}",
        meta.nom,
        course.id,
        notions.len(),
        if language == Language::Ru { "russe" } else { "français" },
    ))
}

/// Le dossier où Claude Code range les sessions d'un dossier de travail.
fn folder_of(desk: &Path) -> String {
    desk.display().to_string().replace(['/', '.'], "-")
}

#[cfg(test)]
mod tests {
    use learnanything::api::Awaiting;

    use super::*;

    /// De petites données comme l'ancienne version les écrivait.
    fn write_old(root: &Path) {
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "donnees/personnes.json",
            r#"{"limite":20.0,"limite_dictee":120.0,"personnes":{
                "aa":{"email":"alice@exemple.com","arrivee_le":"2026-12-05T10:00:00+00:00","proprietaire":true},
                "bb":{"email":"bob@exemple.com","arrivee_le":"2026-12-06T10:00:00+00:00","proprietaire":false,"limite":3.0}}}"#,
        );
        write(
            "donnees/consommation.jsonl",
            concat!(
                r#"{"le":"2026-12-06T11:00:00+00:00","mois":"2026-12","personne":"bb","parcours":"stage-ml-2","quoi":"tuteur","dollars":0.25}"#,
                "\n",
                r#"{"le":"2026-12-06T12:00:00+00:00","mois":"2026-12","personne":"bb","parcours":"stage-ml-2","quoi":"dictee","secondes":90.0}"#,
                "\n"
            ),
        );
        write(
            "donnees/dictees/journal.jsonl",
            r#"{"le":"2026-12-06T12:00:00+00:00","personne":"bb","parcours":"stage-ml-2","audio":"2026-12/a.webm","genre":"audio/webm","octets":3,"duree_navigateur":91.0,"demande":{"model":"m"},"delai":2.5,"texte":"Bonjour.","secondes":90.0,"reponse":{"status":"completed"}}"#,
        );
        write("donnees/dictees/2026-12/a.webm", "son");
        write(
            "donnees/parcours/stage-ml-2/parcours.json",
            r#"{"nom":"Stage ML","objectif":"Décrocher le stage.","depart":"Les additions.","personne":"bb","cree_le":"2026-12-06T10:30:00+00:00","session":"s-1","contexte":41000,"dernier_tour":1796560000.5}"#,
        );
        write(
            "donnees/parcours/stage-ml-2/noeuds.json",
            r#"{"version":1,"noeuds":[{"id":1,"titre":"Сложение","explication":"Объединить.","cree_le":"2026-12-06T10:40:00+00:00"}]}"#,
        );
        write(
            "donnees/parcours/stage-ml-2/messages.jsonl",
            concat!(
                r#"{"role":"eleve","texte":"Commençons.","le":"2026-12-06T10:30:01+00:00"}"#,
                "\n",
                r#"{"role":"outil","outil":"lister_noeuds","entree":{},"le":"2026-12-06T10:30:05+00:00"}"#,
                "\n",
                r#"{"role":"tuteur","texte":"Сложить числа.\n\n**Вопрос:** сколько будет 2 + 3?","le":"2026-12-06T10:30:09+00:00"}"#,
                "\n",
                r#"{"role":"eleve","texte":"5","le":"2026-12-06T10:39:00+00:00"}"#,
                "\n",
                r#"{"role":"outil","outil":"creer_noeud","entree":{"titre":" Сложение ","explication":"…"},"le":"2026-12-06T10:40:00+00:00"}"#,
                "\n",
                r#"{"role":"tuteur","texte":"Верно.\n\n**Вопрос:** а 4 + 4?","le":"2026-12-06T10:40:05+00:00"}"#,
                "\n"
            ),
        );
        // Une page fermée entre la création et le premier message.
        write(
            "donnees/parcours/vide/parcours.json",
            r#"{"nom":"Vide","objectif":"Rien.","depart":"","depuis_notions":true,"personne":"aa","cree_le":"2026-12-07T10:30:00+00:00","session":null}"#,
        );
        write("claude/projects/-donnees-parcours-stage-ml-2/s-1.jsonl", "{}\n");
    }

    #[test]
    fn tout_ce_qui_compte_est_repris() {
        let root = tempfile::tempdir().unwrap();
        write_old(root.path());
        let path = |name: &str| root.path().join(name);
        let run = || migrate(&path("donnees"), &path("claude"), &path("neuf"), &path("neuf-claude"), Path::new(DESK));
        let told = run().unwrap();
        assert!(told.contains("« Stage ML » (stage-ml-2) : 1 notions, 4 éléments de discussion, en russe"), "{told}");

        let store = Store::open(&path("neuf").join(DATABASE)).unwrap();
        assert_eq!(store.limits().unwrap(), Limits { tutor: 20.0, dictation: 120.0 });
        let rows = store.consumption("2026-12").unwrap();
        let bob = rows.iter().find(|row| row.email == "bob@exemple.com").unwrap();
        assert_eq!((bob.dollars, bob.minutes, bob.limits.tutor), (0.25, 1.5, Some(3.0)));
        assert_eq!(bob.seen_at, old::instant("2026-12-06T12:00:00+00:00").unwrap());
        assert!(rows.iter().any(|row| row.owner && row.email == "alice@exemple.com"));

        let course = store.courses(bob.id).unwrap().remove(0);
        assert_eq!((course.language, course.notions, course.awaiting), (Language::Ru, 1, Awaiting::Learner));
        assert_eq!(course.start.as_deref(), Some("Les additions."));
        let said = store.page(&course.id, None, 50).unwrap().entries;
        let [first, _, learned, last] = &said[..] else { panic!("{said:?}") };
        assert_eq!(
            first.content,
            Content::Tutor {
                text: "Сложить числа.\n\n> [!question]\n> сколько будет 2 + 3?".into()
            }
        );
        assert!(matches!(&learned.content, Content::Learned { title, .. } if title == "Сложение"));
        assert_eq!(last.at, course.active_at);
        assert_eq!(store.lesson(&course.id).unwrap().unwrap().session.as_deref(), Some("s-1"));
        assert!(path("neuf-claude/projects/-donnees-tuteur/s-1.jsonl").is_file());
        assert!(path("neuf/dictees/2026-12/a.webm").is_file());

        // Un parcours que le tuteur n'a jamais ouvert : la page proposera de réessayer.
        let empty = store.courses(rows.iter().find(|row| row.owner).unwrap().id).unwrap().remove(0);
        assert_eq!((empty.start, empty.awaiting), (None, Awaiting::Retry));

        assert!(run().unwrap_err().to_string().contains("existe déjà"), "jamais par-dessus");
        assert!(path("claude/projects/-donnees-parcours-stage-ml-2/s-1.jsonl").is_file(), "l'ancien reste");
    }
}
