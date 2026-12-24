//! La gestion, pour le propriétaire.

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Deserialize;

use super::Shared;
use super::entrance::{Body, Owner};
use super::refusal::{Answer, No};
use crate::api::{Admin, DictationHealth, Limits, OwnLimits};
use crate::clock;

const DAY: i64 = 24 * 60 * 60 * 1000;
/// Le plus qu'on puisse régler : au-delà, c'est une faute de frappe.
const MOST: f64 = 100_000.0;

#[derive(Deserialize)]
pub struct Month {
    month: Option<String>,
}

pub async fn admin(State(app): Shared, _: Owner, month: Result<Query<Month>, QueryRejection>) -> Answer<Json<Admin>> {
    let now = clock::now();
    let current = clock::month(now);
    let Query(Month { month }) = month?;
    let month = month.unwrap_or_else(|| current.clone());
    let (from, to) = clock::bounds(&month).ok_or_else(|| No::invalid("Ce mois n'existe pas."))?;
    let mut months = app.store.months()?;
    if !months.contains(&current) {
        months.insert(0, current);
    }
    let (state, back_at) = app.dictation.state(now);
    let (today, failed) = app.store.dictations_since(now - DAY)?;
    Ok(Json(Admin {
        people: app.store.consumption(&month)?,
        incidents: app.store.incidents(from, to)?,
        limits: app.store.limits()?,
        dictation: DictationHealth { state, back_at, today, failed },
        account: app.classroom.account(),
        portal: app.identity.portal().await,
        month,
        months,
    }))
}

pub async fn set_limits(State(app): Shared, _: Owner, Body(limits): Body<Limits>) -> Answer<StatusCode> {
    app.store.set_limits(Limits { tutor: checked(limits.tutor)?, dictation: checked(limits.dictation)? })?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn set_own_limits(
    State(app): Shared,
    _: Owner,
    person: Result<Path<i64>, PathRejection>,
    Body(limits): Body<OwnLimits>,
) -> Answer<StatusCode> {
    let Path(person) = person?;
    let limits = OwnLimits {
        tutor: limits.tutor.map(checked).transpose()?,
        dictation: limits.dictation.map(checked).transpose()?,
    };
    if app.store.set_own_limits(person, limits)? {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(No::not_found("Cette personne n'existe pas."))
    }
}

fn checked(limit: f64) -> Answer<f64> {
    if (0.0..=MOST).contains(&limit) {
        Ok(limit)
    } else {
        Err(No::invalid("Une limite est un nombre entre 0 et 100 000."))
    }
}
