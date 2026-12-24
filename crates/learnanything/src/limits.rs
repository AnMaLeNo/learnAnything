//! Ce que chacun peut dépenser par mois : des dollars de tuteur, des minutes de dictée. Le propriétaire n'a pas de limite.

use crate::api::Instant;
use crate::clock;
use crate::store::{Person, Result, Spent, Store};

/// Les dictées d'une personne en vingt-quatre heures. Google en accepte 1 500 par jour, toutes personnes ensemble : une seule ne
/// doit pas pouvoir les prendre toutes. Le plus qu'on en ait vu, dans une grosse journée : 45.
const DICTATIONS_A_DAY: u32 = 200;

/// Quand une personne pourra dicter de nouveau, si elle est à cette borne : dès que la plus ancienne aura un jour.
pub fn silent_until(store: &Store, person: &Person, now: Instant) -> Result<Option<Instant>> {
    if person.owner {
        return Ok(None);
    }
    let oldest = store.dictation_back(person.id, &clock::month(now), DICTATIONS_A_DAY)?;
    Ok(oldest.map(|at| at + clock::DAY).filter(|until| *until > now))
}

/// Où en est une personne ce mois-ci.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Allowance {
    pub spent: Spent,
    /// Ses limites, en dollars et en minutes ; `None` : aucune.
    pub tutor: Option<f64>,
    pub dictation: Option<f64>,
}

impl Allowance {
    pub fn of(store: &Store, person: &Person, now: Instant) -> Result<Self> {
        let spent = store.spent(person.id, &clock::month(now))?;
        if person.owner {
            return Ok(Self { spent, tutor: None, dictation: None });
        }
        let common = store.limits()?;
        Ok(Self {
            spent,
            tutor: Some(person.limits.tutor.unwrap_or(common.tutor)),
            dictation: Some(person.limits.dictation.unwrap_or(common.dictation)),
        })
    }

    pub fn tutor_exhausted(&self) -> bool {
        self.tutor.is_some_and(|limit| self.spent.dollars >= limit)
    }

    pub fn dictation_exhausted(&self) -> bool {
        self.dictation.is_some_and(|limit| self.spent.minutes >= limit)
    }

    /// La part du mois de tuteur déjà prise, de 0 à 1.
    pub fn tutor_used(&self) -> Option<f64> {
        self.tutor.map(|limit| if limit > 0.0 { (self.spent.dollars / limit).min(1.0) } else { 1.0 })
    }
}
