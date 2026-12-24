//! Les comptes : ce que chacun a dépensé, les dictées gardées, ce qui n'a pas marché.

use rusqlite::{OptionalExtension, Row, params};

use super::{Result, Store};
use crate::api::{Incident, Instant, OwnLimits, PersonRow, Trouble};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Expense {
    /// Un tour du tuteur, en dollars.
    Lesson(f64),
    /// Un résumé de sa session, en dollars.
    Summary(f64),
    /// Une dictée, en secondes de voix : zéro si Gemini l'a refusée.
    Dictation(f64),
}

/// Ce qu'une personne a dépensé dans un mois.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spent {
    pub dollars: f64,
    pub minutes: f64,
}

/// Une voix qu'on va faire transcrire.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Voice {
    pub course: String,
    pub at: Instant,
    /// Le fichier, sous le dossier des voix.
    pub recording: String,
    pub mime: String,
    pub bytes: usize,
    pub measured: Option<f64>,
    pub request: String,
}

/// Ce que sa transcription a donné.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcribed {
    pub waited: f64,
    pub heard: Option<f64>,
    pub response: Option<String>,
    pub text: Option<String>,
    pub invented: bool,
    pub error: Option<String>,
}

fn incident(row: &Row) -> Result<Incident> {
    let what: String = row.get(2)?;
    Ok(Incident {
        id: row.get(0)?,
        at: row.get(1)?,
        what: if what == "tutor" { Trouble::Tutor } else { Trouble::Dictation },
        person: row.get(3)?,
        detail: row.get(4)?,
    })
}

impl Store {
    pub fn spend(&self, person: i64, expense: Expense, month: &str, now: Instant) -> Result<()> {
        let (what, dollars, seconds) = match expense {
            Expense::Lesson(dollars) => ("lesson", dollars, 0.0),
            Expense::Summary(dollars) => ("summary", dollars, 0.0),
            Expense::Dictation(seconds) => ("dictation", 0.0, seconds),
        };
        self.db().execute(
            "INSERT INTO expenses (person, at, month, what, dollars, seconds) VALUES (?, ?, ?, ?, ?, ?)",
            params![person, now, month, what, dollars, seconds],
        )?;
        Ok(())
    }

    pub fn spent(&self, person: i64, month: &str) -> Result<Spent> {
        self.db().query_row(
            "SELECT total(dollars), total(seconds) / 60 FROM expenses WHERE person = ? AND month = ?",
            params![person, month],
            |row| Ok(Spent { dollars: row.get(0)?, minutes: row.get(1)? }),
        )
    }

    /// L'instant de la `rank`-ième dictée d'une personne dans ce mois, en remontant : même refusée, même d'un parcours supprimé
    /// depuis.
    pub fn dictation_back(&self, person: i64, month: &str, rank: u32) -> Result<Option<Instant>> {
        self.db()
            .query_row(
                "SELECT at FROM expenses WHERE month = ? AND person = ? AND what = 'dictation'
                 ORDER BY at DESC LIMIT 1 OFFSET ?",
                params![month, person, rank - 1],
                |row| row.get(0),
            )
            .optional()
    }

    /// Les mois où quelqu'un a dépensé quelque chose, du plus récent au plus ancien.
    pub fn months(&self) -> Result<Vec<String>> {
        let db = self.db();
        let mut months = db.prepare("SELECT DISTINCT month FROM expenses ORDER BY month DESC")?;
        months.query_map([], |row| row.get(0))?.collect()
    }

    /// Chaque personne, et ce qu'elle a consommé dans un mois.
    pub fn consumption(&self, month: &str) -> Result<Vec<PersonRow>> {
        let db = self.db();
        let mut people = db.prepare(
            "SELECT id, email, owner, arrived_at, seen_at, tutor_limit, dictation_limit,
                (SELECT count(*) FROM courses WHERE person = p.id),
                (SELECT count(*) FROM notions n JOIN courses c ON c.id = n.course WHERE c.person = p.id),
                (SELECT total(dollars) FROM expenses WHERE person = p.id AND month = ?1),
                (SELECT total(seconds) / 60 FROM expenses WHERE person = p.id AND month = ?1)
             FROM people p ORDER BY owner DESC, seen_at DESC",
        )?;
        people
            .query_map([month], |row| {
                Ok(PersonRow {
                    id: row.get(0)?,
                    email: row.get(1)?,
                    owner: row.get(2)?,
                    arrived_at: row.get(3)?,
                    seen_at: row.get(4)?,
                    limits: OwnLimits { tutor: row.get(5)?, dictation: row.get(6)? },
                    courses: row.get(7)?,
                    notions: row.get(8)?,
                    dollars: row.get(9)?,
                    minutes: row.get(10)?,
                })
            })?
            .collect()
    }

    /// Note une dictée avant de la faire transcrire, et avant d'écrire la voix : supprimer le parcours saura l'effacer.
    pub fn begin_dictation(&self, voice: &Voice) -> Result<i64> {
        let Voice { course, at, recording, mime, bytes, measured, request } = voice;
        let db = self.db();
        db.execute(
            "INSERT INTO dictations (course, at, recording, mime, bytes, measured, request) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![course, at, recording, mime, bytes.cast_signed(), measured, request],
        )?;
        Ok(db.last_insert_rowid())
    }

    /// Faux si la dictée n'est plus là : son parcours a été supprimé entre-temps.
    pub fn end_dictation(&self, id: i64, done: &Transcribed) -> Result<bool> {
        let Transcribed { waited, heard, response, text, invented, error } = done;
        let changed = self.db().execute(
            "UPDATE dictations SET waited = ?, heard = ?, response = ?, text = ?, invented = ?, error = ? WHERE id = ?",
            params![waited, heard, response, text, invented, error, id],
        )?;
        Ok(changed > 0)
    }

    /// Les dictées depuis cet instant, et celles qui ont échoué.
    pub fn dictations_since(&self, since: Instant) -> Result<(u32, u32)> {
        let count = "SELECT count(*), count(error) FROM dictations WHERE at >= ?";
        self.db().query_row(count, [since], |row| Ok((row.get(0)?, row.get(1)?)))
    }

    pub fn note_incident(&self, person: i64, what: Trouble, detail: &str, now: Instant) -> Result<()> {
        let what = match what {
            Trouble::Tutor => "tutor",
            Trouble::Dictation => "dictation",
        };
        self.db().execute(
            "INSERT INTO incidents (person, at, what, detail) VALUES (?, ?, ?, ?)",
            params![person, now, what, detail],
        )?;
        Ok(())
    }

    /// Ce qui n'a pas marché entre deux instants, le plus récent d'abord.
    pub fn incidents(&self, from: Instant, to: Instant) -> Result<Vec<Incident>> {
        let db = self.db();
        let mut incidents = db.prepare(
            "SELECT i.id, i.at, i.what, p.email, i.detail FROM incidents i JOIN people p ON p.id = i.person
             WHERE i.at >= ? AND i.at < ? ORDER BY i.at DESC LIMIT 200",
        )?;
        incidents.query_map([from, to], incident)?.collect()
    }
}
