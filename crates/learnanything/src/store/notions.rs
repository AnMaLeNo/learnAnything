//! Les notions apprises.

use rusqlite::{OptionalExtension, Row, params};

use super::{Result, Store};
use crate::api::{Explanation, Instant, Notion};
use crate::titles;

/// Pourquoi une notion n'a pas été enregistrée ou corrigée.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// Celle-ci porte déjà ce titre.
    Known(Notion),
    /// Il n'y a pas de notion à ce rang.
    Unknown,
}

/// Ce que la personne a appris dans un autre de ses parcours.
#[derive(Debug, Clone, PartialEq)]
pub struct Elsewhere {
    /// Le nom du parcours.
    pub course: String,
    pub titles: Vec<String>,
}

const COLUMNS: &str = "id, course, rank, title, learned_at FROM notions";

fn notion(row: &Row) -> Result<Notion> {
    let title: String = row.get(3)?;
    let terms = titles::terms(&title);
    Ok(Notion { id: row.get(0)?, course: row.get(1)?, rank: row.get(2)?, title, terms, learned_at: row.get(4)? })
}

impl Store {
    /// Enregistre une notion que la personne vient d'apprendre.
    pub fn learn(
        &self,
        course: &str,
        title: &str,
        explanation: &str,
        now: Instant,
    ) -> Result<std::result::Result<Notion, Refused>> {
        let known = self.notions_of(course)?;
        if let Some(same) = known.iter().find(|n| titles::same(&n.title, title)) {
            return Ok(Err(Refused::Known(same.clone())));
        }
        let rank = known.last().map_or(1, |n| n.rank + 1);
        let db = self.db();
        db.execute(
            "INSERT INTO notions (course, rank, title, explanation, learned_at) VALUES (?, ?, ?, ?, ?)",
            params![course, rank, title, explanation, now],
        )?;
        db.query_row(&format!("SELECT {COLUMNS} WHERE id = ?"), [db.last_insert_rowid()], notion).map(Ok)
    }

    /// Remplace l'explication d'une notion, et son titre s'il est donné.
    pub fn correct(
        &self,
        course: &str,
        rank: u32,
        title: Option<&str>,
        explanation: &str,
        now: Instant,
    ) -> Result<std::result::Result<Notion, Refused>> {
        let known = self.notions_of(course)?;
        let Some(before) = known.iter().find(|n| n.rank == rank) else { return Ok(Err(Refused::Unknown)) };
        let title = title.unwrap_or(&before.title);
        if let Some(same) = known.iter().find(|n| n.rank != rank && titles::same(&n.title, title)) {
            return Ok(Err(Refused::Known(same.clone())));
        }
        let db = self.db();
        db.execute(
            "UPDATE notions SET title = ?, explanation = ?, corrected_at = ? WHERE id = ?",
            params![title, explanation, now, before.id],
        )?;
        db.query_row(&format!("SELECT {COLUMNS} WHERE id = ?"), [before.id], notion).map(Ok)
    }

    pub fn has_notion(&self, course: &str, title: &str) -> Result<bool> {
        Ok(self.notions_of(course)?.iter().any(|known| titles::same(&known.title, title)))
    }

    /// Les notions d'un parcours, dans l'ordre où elles ont été apprises.
    pub fn notions_of(&self, course: &str) -> Result<Vec<Notion>> {
        let db = self.db();
        let mut notions = db.prepare_cached(&format!("SELECT {COLUMNS} WHERE course = ? ORDER BY rank"))?;
        notions.query_map([course], notion)?.collect()
    }

    /// Toutes les notions d'une personne, dans l'ordre où elle les a apprises.
    pub fn notions(&self, person: i64) -> Result<Vec<Notion>> {
        let db = self.db();
        let mut notions = db.prepare_cached(&format!(
            "SELECT {COLUMNS} WHERE course IN (SELECT id FROM courses WHERE person = ?) ORDER BY learned_at, id"
        ))?;
        notions.query_map([person], notion)?.collect()
    }

    /// L'explication d'une notion, si elle est à cette personne.
    pub fn explanation(&self, person: i64, notion: i64) -> Result<Option<Explanation>> {
        self.db()
            .query_row(
                "SELECT explanation, corrected_at FROM notions
                 WHERE id = ? AND course IN (SELECT id FROM courses WHERE person = ?)",
                [notion, person],
                |row| Ok(Explanation { text: row.get(0)?, corrected_at: row.get(1)? }),
            )
            .optional()
    }

    /// Le titre et l'explication d'une notion, par son rang dans le parcours.
    pub fn read_notion(&self, course: &str, rank: u32) -> Result<Option<(String, String)>> {
        let read = "SELECT title, explanation FROM notions WHERE course = ? AND rank = ?";
        self.db().query_row(read, params![course, rank], |row| Ok((row.get(0)?, row.get(1)?))).optional()
    }

    /// Ce que la personne a appris dans ses autres parcours depuis la notion `after`, et le numéro de la dernière.
    pub fn learned_elsewhere(&self, course: &str, after: i64) -> Result<(Vec<Elsewhere>, i64)> {
        let db = self.db();
        let mut learned = db.prepare_cached(
            "SELECT c.id, c.name, n.title, n.id FROM notions n JOIN courses c ON c.id = n.course
             WHERE c.id <> ?1 AND c.person = (SELECT person FROM courses WHERE id = ?1) AND n.id > ?2
             ORDER BY c.created_at, c.id, n.rank",
        )?;
        let mut rows = learned.query(params![course, after])?;
        let (mut courses, mut current, mut last) = (Vec::<Elsewhere>::new(), String::new(), after);
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            if id != current {
                courses.push(Elsewhere { course: row.get(1)?, titles: Vec::new() });
                current = id;
            }
            if let Some(course) = courses.last_mut() {
                course.titles.push(row.get(2)?);
            }
            last = last.max(row.get(3)?);
        }
        Ok((courses, last))
    }
}
