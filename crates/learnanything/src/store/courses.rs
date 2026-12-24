//! Les parcours.

use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};
use rusqlite::{OptionalExtension, Row, params};

use super::{Result, Store};
use crate::api::{Awaiting, Course, Instant, Language};

/// Un parcours tel que la personne le décrit, vérifié.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub name: String,
    pub goal: String,
    pub start: Option<String>,
    pub language: Language,
}

/// Ce que le tuteur a besoin de savoir d'un parcours.
#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub course: String,
    pub person: i64,
    pub goal: String,
    pub start: Option<String>,
    pub language: Language,
    pub session: Option<String>,
    /// La dernière notion d'un autre parcours dont le tuteur a entendu parler.
    pub told: i64,
    /// Ce que l'appli a à lui dire avec le prochain message.
    pub note: Option<String>,
    /// La discussion jusqu'à cet élément ne lui est plus redonnée : Claude l'a refusée.
    pub forgotten: i64,
}

/// Ce qu'un parcours supprimé laisse hors de la base.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Removed {
    pub session: Option<String>,
    pub recordings: Vec<String>,
}

impl ToSql for Language {
    fn to_sql(&self, value: Assign) -> Result<()> {
        self.code().to_sql(value)
    }
}

impl FromSql for Language {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let code = value.as_str()?;
        Self::ALL.into_iter().find(|language| language.code() == code).ok_or(FromSqlError::InvalidType)
    }
}

/// Un parcours tel qu'il se montre. Sans réponse en cours, son dernier élément dit à qui c'est : la salle de classe corrige
/// quand le tuteur est en train de répondre.
const SHOWN: &str = "
    SELECT id, name, goal, start, language, created_at, active_at,
        (SELECT count(*) FROM notions WHERE course = c.id),
        (SELECT title FROM notions WHERE course = c.id ORDER BY rank DESC LIMIT 1),
        (SELECT kind FROM entries WHERE course = c.id ORDER BY id DESC LIMIT 1)
    FROM courses c";

fn shown(row: &Row) -> Result<Course> {
    let last: Option<String> = row.get(9)?;
    Ok(Course {
        id: row.get(0)?,
        name: row.get(1)?,
        goal: row.get(2)?,
        start: row.get(3)?,
        language: row.get(4)?,
        created_at: row.get(5)?,
        active_at: row.get(6)?,
        notions: row.get(7)?,
        latest: row.get(8)?,
        awaiting: match last.as_deref() {
            None | Some("learner" | "failure") => Awaiting::Retry,
            Some(_) => Awaiting::Learner,
        },
    })
}

impl Store {
    /// Les parcours d'une personne, le dernier où il s'est passé quelque chose en tête.
    pub fn courses(&self, person: i64) -> Result<Vec<Course>> {
        let db = self.db();
        let mut courses = db.prepare_cached(&format!("{SHOWN} WHERE person = ? ORDER BY active_at DESC, id"))?;
        courses.query_map([person], shown)?.collect()
    }

    /// Un parcours, s'il est à cette personne : celui d'une autre n'existe pas pour elle.
    pub fn course(&self, person: i64, id: &str) -> Result<Option<Course>> {
        let db = self.db();
        let mut course = db.prepare_cached(&format!("{SHOWN} WHERE person = ? AND id = ?"))?;
        course.query_row(params![person, id], shown).optional()
    }

    pub fn create_course(&self, person: i64, id: &str, draft: &Draft, now: Instant) -> Result<()> {
        self.db().execute(
            "INSERT INTO courses (id, person, name, goal, start, language, created_at, active_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![id, person, draft.name, draft.goal, draft.start, draft.language, now],
        )?;
        Ok(())
    }

    /// Faux si ce parcours n'est pas à cette personne.
    pub fn edit_course(&self, person: i64, id: &str, draft: &Draft) -> Result<bool> {
        let changed = self.db().execute(
            "UPDATE courses SET name = ?, goal = ?, start = ?, language = ? WHERE person = ? AND id = ?",
            params![draft.name, draft.goal, draft.start, draft.language, person, id],
        )?;
        Ok(changed > 0)
    }

    /// Supprime un parcours, sa discussion, ses notions et ses dictées. `None` s'il n'est pas à cette personne.
    pub fn remove_course(&self, person: i64, id: &str) -> Result<Option<Removed>> {
        let mut db = self.db();
        let change = db.transaction()?;
        let recordings = change
            .prepare("SELECT recording FROM dictations WHERE course = ? AND recording IS NOT NULL")?
            .query_map([id], |row| row.get(0))?
            .collect::<Result<_>>()?;
        let removed: Option<Option<String>> = change
            .query_row(
                "DELETE FROM courses WHERE person = ? AND id = ? RETURNING session",
                params![person, id],
                |row| row.get(0),
            )
            .optional()?;
        change.commit()?;
        // Ce qui est effacé n'est plus lisible nulle part : `secure_delete` l'écrase dans la base, et ceci vide son journal.
        db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(removed.map(|session| Removed { session, recordings }))
    }

    pub fn lesson(&self, course: &str) -> Result<Option<Lesson>> {
        self.db()
            .query_row(
                "SELECT id, person, goal, start, language, session, told, note, forgotten FROM courses WHERE id = ?",
                [course],
                |row| {
                    Ok(Lesson {
                        course: row.get(0)?,
                        person: row.get(1)?,
                        goal: row.get(2)?,
                        start: row.get(3)?,
                        language: row.get(4)?,
                        session: row.get(5)?,
                        told: row.get(6)?,
                        note: row.get(7)?,
                        forgotten: row.get(8)?,
                    })
                },
            )
            .optional()
    }

    /// Le tuteur ouvre une session sous ce nom. Noté avant qu'elle existe : supprimer le parcours saura l'effacer. Faux si le
    /// parcours n'est plus là.
    pub fn open_session(&self, course: &str, session: &str) -> Result<bool> {
        let changed = self.db().execute("UPDATE courses SET session = ? WHERE id = ?", [session, course])?;
        Ok(changed > 0)
    }

    /// Claude a refusé cette session : le tuteur ne la reprendra plus, et la discussion jusqu'ici ne lui sera plus redonnée.
    pub fn leave_session(&self, course: &str) -> Result<()> {
        self.db().execute(
            "UPDATE courses SET session = NULL, context = 0,
                forgotten = coalesce((SELECT max(id) FROM entries WHERE course = ?1), 0)
             WHERE id = ?1",
            [course],
        )?;
        Ok(())
    }

    /// Le tuteur se met à répondre, ou a fini.
    pub fn set_answering(&self, course: &str, answering: bool) -> Result<()> {
        self.db().execute("UPDATE courses SET answering = ? WHERE id = ?", params![answering, course])?;
        Ok(())
    }

    /// Les parcours où le tuteur répondait quand le programme s'est arrêté.
    pub fn interrupted(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut courses = db.prepare("SELECT id FROM courses WHERE answering")?;
        courses.query_map([], |row| row.get(0))?.collect()
    }

    /// Le tuteur a répondu. Il a entendu parler des notions des autres parcours jusqu'à `told`, et a lu `note`.
    pub fn set_told(&self, course: &str, told: i64, note: Option<&str>) -> Result<()> {
        // Une note laissée pendant ce tour est pour le suivant.
        let change = "UPDATE courses SET told = ?, note = iif(note IS ?, NULL, note) WHERE id = ?";
        self.db().execute(change, params![told, note, course])?;
        Ok(())
    }

    pub fn leave_note(&self, course: &str, note: &str) -> Result<()> {
        self.db().execute(
            "UPDATE courses SET note = iif(note IS NULL, ?1, note || char(10) || ?1) WHERE id = ?2",
            [note, course],
        )?;
        Ok(())
    }

    /// La taille de la session, en jetons.
    pub fn set_context(&self, course: &str, tokens: u64) -> Result<()> {
        self.db().execute("UPDATE courses SET context = ? WHERE id = ?", params![tokens.cast_signed(), course])?;
        Ok(())
    }

    /// Les parcours à faire résumer : une session de plus de `above` jetons, laissée entre `from` et `to`, et qu'on n'a pas
    /// déjà voulu résumer depuis.
    pub fn at_rest(&self, from: Instant, to: Instant, above: u64) -> Result<Vec<String>> {
        let db = self.db();
        let mut courses = db.prepare_cached(
            "SELECT id FROM courses
             WHERE session IS NOT NULL AND context > ? AND active_at BETWEEN ? AND ? AND rested_at < active_at",
        )?;
        courses.query_map(params![above.cast_signed(), from, to], |row| row.get(0))?.collect()
    }

    pub fn set_rested(&self, course: &str, now: Instant) -> Result<()> {
        self.db().execute("UPDATE courses SET rested_at = ? WHERE id = ?", params![now, course])?;
        Ok(())
    }
}
