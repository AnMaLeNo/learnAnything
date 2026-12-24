//! La base SQLite : les personnes, leurs parcours, ce qui s'y dit et s'y apprend, ce que ça coûte.
//!
//! Personne d'autre n'écrit de SQL. Une demande dure moins d'une milliseconde : un seul fil à la fois, sans file d'attente.

mod accounts;
mod conversation;
mod courses;
mod notions;
mod people;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

pub use accounts::{Expense, Spent, Transcribed, Voice};
pub use courses::{Draft, Lesson, Removed};
pub use notions::{Elsewhere, Refused};
pub use people::Person;

pub type Error = rusqlite::Error;
pub type Result<T> = rusqlite::Result<T>;

/// Ce qu'on écrivait est pour un parcours qui n'existe plus.
pub fn is_orphan(error: &Error) -> bool {
    matches!(error, Error::SqliteFailure(why, _) if why.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY)
}

const SCHEMA: &str = include_str!("store/schema.sql");
/// La version du schéma, gardée dans la base. En changer demande d'écrire comment passer de l'une à l'autre.
const VERSION: u32 = 1;

pub struct Store {
    db: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> anyhow::Result<Self> {
        db.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON;",
        )?;
        match db.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))? {
            0 => db.execute_batch(&format!("BEGIN; {SCHEMA} PRAGMA user_version = {VERSION}; COMMIT;"))?,
            VERSION => {}
            other => anyhow::bail!("la base est à la version {other}, ce programme attend la {VERSION}"),
        }
        Ok(Self { db: Mutex::new(db) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        // Une demande qui a paniqué a rendu sa transaction : la base reste juste.
        self.db.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
