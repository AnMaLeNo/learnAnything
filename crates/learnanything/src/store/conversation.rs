//! La discussion d'un parcours.

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{Result, Store};
use crate::api::{Content, Entry, Instant, Page};

const COLUMNS: &str = "e.id, e.at, e.kind, e.text, e.notion, e.key, e.retry_at, n.title
    FROM entries e LEFT JOIN notions n ON n.id = e.notion";

fn entry(row: &Row) -> Result<Entry> {
    let text = || row.get::<_, Option<String>>(3).map(Option::unwrap_or_default);
    let kind: String = row.get(2)?;
    let content = match kind.as_str() {
        "learner" => Content::Learner { text: text()?, key: row.get(5)? },
        "tutor" => Content::Tutor { text: text()? },
        "learned" => Content::Learned { notion: row.get(4)?, title: row.get(7)? },
        "corrected" => Content::Corrected { notion: row.get(4)?, title: row.get(7)? },
        _ => Content::Failure { text: text()?, retry_at: row.get(6)? },
    };
    Ok(Entry { id: row.get(0)?, at: row.get(1)?, content })
}

fn add(db: &Connection, course: &str, content: Content, now: Instant) -> Result<Entry> {
    let (kind, text, notion, key, retry_at) = match &content {
        Content::Learner { text, key } => ("learner", Some(text), None, key.as_ref(), None),
        Content::Tutor { text } => ("tutor", Some(text), None, None, None),
        Content::Learned { notion, .. } => ("learned", None, Some(notion), None, None),
        Content::Corrected { notion, .. } => ("corrected", None, Some(notion), None, None),
        Content::Failure { text, retry_at } => ("failure", Some(text), None, None, *retry_at),
    };
    db.execute(
        "INSERT INTO entries (course, at, kind, text, notion, key, retry_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        params![course, now, kind, text, notion, key, retry_at],
    )?;
    let id = db.last_insert_rowid();
    db.execute("UPDATE courses SET active_at = ? WHERE id = ?", params![now, course])?;
    Ok(Entry { id, at: now, content })
}

impl Store {
    pub fn add_entry(&self, course: &str, content: Content, now: Instant) -> Result<Entry> {
        add(&self.db(), course, content, now)
    }

    /// Le message envoyé sous cette clé est déjà là.
    pub fn has_said(&self, course: &str, key: &str) -> Result<bool> {
        self.db().query_row(
            "SELECT EXISTS (SELECT 1 FROM entries WHERE course = ? AND key = ?)",
            [course, key],
            |row| row.get(0),
        )
    }

    pub fn say(&self, course: &str, text: &str, key: &str, now: Instant) -> Result<Entry> {
        self.add_entry(course, Content::Learner { text: text.into(), key: Some(key.into()) }, now)
    }

    /// Les derniers éléments avant `before` (ou de toute la discussion), `limit` au plus.
    pub fn page(&self, course: &str, before: Option<i64>, limit: u32) -> Result<Page> {
        let db = self.db();
        let mut last =
            db.prepare_cached(&format!("SELECT {COLUMNS} WHERE e.course = ? AND e.id < ? ORDER BY e.id DESC LIMIT ?"))?;
        let before = before.unwrap_or(i64::MAX);
        let mut entries = last.query_map(params![course, before, limit + 1], entry)?.collect::<Result<Vec<Entry>>>()?;
        let earlier = entries.len() > limit as usize;
        entries.truncate(limit as usize);
        entries.reverse();
        Ok(Page { entries, earlier })
    }

    /// Tout ce qui suit l'élément `after` ; `None` s'il n'est plus là.
    pub fn since(&self, course: &str, after: i64) -> Result<Option<Vec<Entry>>> {
        let db = self.db();
        let mut next =
            db.prepare_cached(&format!("SELECT {COLUMNS} WHERE e.course = ? AND e.id >= ? ORDER BY e.id"))?;
        let mut entries = next.query_map(params![course, after], entry)?.collect::<Result<Vec<Entry>>>()?;
        if entries.first().is_none_or(|first| first.id != after) {
            return Ok(None);
        }
        entries.remove(0);
        Ok(Some(entries))
    }

    /// Ce que la personne a écrit depuis la dernière parole du tuteur : ce à quoi il doit répondre. Après un échec, elle a pu
    /// écrire de nouveau plutôt que réessayer. Ce que Claude a refusé n'en est plus, sauf si elle n'a rien écrit depuis.
    pub fn unanswered(&self, course: &str) -> Result<Vec<String>> {
        let db = self.db();
        let mut said = db.prepare_cached(
            "SELECT text, id <= (SELECT forgotten FROM courses WHERE id = ?1)
             FROM entries WHERE course = ?1 AND kind = 'learner' AND id > coalesce(
                (SELECT max(id) FROM entries WHERE course = ?1 AND kind NOT IN ('learner', 'failure')), 0)
             ORDER BY id",
        )?;
        let mut said =
            said.query_map([course], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<Vec<(String, bool)>>>()?;
        let refused = said.iter().filter(|(_, refused)| *refused).count();
        said.drain(..refused.min(said.len().saturating_sub(1)));
        Ok(said.into_iter().map(|(text, _)| text).collect())
    }

    /// Les derniers messages du tuteur, le plus récent d'abord.
    pub fn taught(&self, course: &str, limit: u32) -> Result<Vec<String>> {
        let db = self.db();
        let mut taught =
            db.prepare_cached("SELECT text FROM entries WHERE course = ? AND kind = 'tutor' ORDER BY id DESC LIMIT ?")?;
        taught.query_map(params![course, limit], |row| row.get(0))?.collect()
    }

    /// Retire le dernier élément si c'est une réponse échouée, et rend son numéro.
    pub fn drop_failure(&self, course: &str) -> Result<Option<i64>> {
        self.db()
            .query_row(
                "DELETE FROM entries WHERE kind = 'failure' AND id = (SELECT max(id) FROM entries WHERE course = ?)
                 RETURNING id",
                [course],
                |row| row.get(0),
            )
            .optional()
    }
}
