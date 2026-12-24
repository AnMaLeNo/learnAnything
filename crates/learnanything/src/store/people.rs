//! Les personnes, et leurs limites.
//!
//! Ce n'est pas une authentification : qui a le droit d'entrer, portier le sait. Ici, une adresse reçoit un numéro à sa
//! première visite, pour ranger ses parcours et compter ce qu'elle consomme.

use rusqlite::{OptionalExtension, Row, params};

use super::{Result, Store};
use crate::api::{Instant, Limits, OwnLimits};

/// Sa dernière visite se note au plus toutes les dix minutes : c'est assez, et cela évite d'écrire à chaque demande.
const VISIT: Instant = 10 * 60 * 1000;

#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub id: i64,
    pub email: String,
    pub owner: bool,
    pub arrived_at: Instant,
    pub seen_at: Instant,
    pub limits: OwnLimits,
}

const COLUMNS: &str = "id, email, owner, arrived_at, seen_at, tutor_limit, dictation_limit";

fn person(row: &Row) -> Result<Person> {
    Ok(Person {
        id: row.get(0)?,
        email: row.get(1)?,
        owner: row.get(2)?,
        arrived_at: row.get(3)?,
        seen_at: row.get(4)?,
        limits: OwnLimits { tutor: row.get(5)?, dictation: row.get(6)? },
    })
}

impl Store {
    /// La personne de cette adresse, inscrite à sa première visite.
    pub fn arrive(&self, email: &str, owner: bool, now: Instant) -> Result<Person> {
        let db = self.db();
        let find = || db.query_row(&format!("SELECT {COLUMNS} FROM people WHERE email = ?"), [email], person);
        if let Some(known) = find().optional()?
            && known.owner == owner
            && now - known.seen_at < VISIT
        {
            return Ok(known);
        }
        db.execute(
            "INSERT INTO people (email, owner, arrived_at, seen_at) VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT (email) DO UPDATE SET owner = ?2, seen_at = ?3",
            params![email, owner, now],
        )?;
        find()
    }

    pub fn people(&self) -> Result<Vec<Person>> {
        let db = self.db();
        let mut people = db.prepare(&format!("SELECT {COLUMNS} FROM people ORDER BY owner DESC, arrived_at"))?;
        people.query_map([], person)?.collect()
    }

    /// Les limites de tout le monde.
    pub fn limits(&self) -> Result<Limits> {
        self.db().query_row("SELECT tutor, dictation FROM limits", [], |row| {
            Ok(Limits { tutor: row.get(0)?, dictation: row.get(1)? })
        })
    }

    pub fn set_limits(&self, limits: Limits) -> Result<()> {
        self.db().execute("UPDATE limits SET tutor = ?, dictation = ?", [limits.tutor, limits.dictation])?;
        Ok(())
    }

    /// Faux si cette personne n'existe pas.
    pub fn set_own_limits(&self, person: i64, limits: OwnLimits) -> Result<bool> {
        let changed = self.db().execute(
            "UPDATE people SET tutor_limit = ?, dictation_limit = ? WHERE id = ?",
            params![limits.tutor, limits.dictation, person],
        )?;
        Ok(changed > 0)
    }
}
