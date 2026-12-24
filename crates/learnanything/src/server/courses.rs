//! La personne, ses parcours, sa discussion, ses notions.

use std::sync::Arc;

use axum::Json;
use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use serde::Deserialize;

use super::entrance::{Body, Learner};
use super::refusal::{Answer, No};
use super::{App, Shared};
use crate::api::{
    Awaiting, Course, CourseForm, DictationAllowance, DictationState, Explanation, Me, Message, Notion, Page, Reason,
    TutorAllowance,
};
use crate::limits::Allowance;
use crate::store::{Draft, Person};
use crate::titles::tidy;
use crate::{clock, id, limits};

/// Ce qu'on rend d'une discussion en remontant.
const PAGE: u32 = 60;
const LONGEST_NAME: usize = 80;
/// Au-delà, le début de l'objectif n'est plus un nom.
const DERIVED_NAME: usize = 48;
const LONGEST_KEY: usize = 64;

pub async fn me(State(app): Shared, Learner(person): Learner) -> Answer<Json<Me>> {
    let now = clock::now();
    let allowance = Allowance::of(&app.store, &person, now)?;
    let (state, back_at) = match (app.dictation.state(now), limits::silent_until(&app.store, &person, now)?) {
        ((DictationState::Ready, _), _) if allowance.dictation_exhausted() => (DictationState::Exhausted, None),
        ((DictationState::Ready, _), Some(until)) => (DictationState::Paused, Some(until)),
        (state, _) => state,
    };
    Ok(Json(Me {
        email: person.email,
        owner: person.owner,
        sign_out: app.identity.sign_out().map(Into::into),
        tutor: TutorAllowance { used: allowance.tutor_used(), exhausted: allowance.tutor_exhausted() },
        dictation: DictationAllowance { state, back_at, minutes: allowance.spent.minutes, limit: allowance.dictation },
        renews_on: clock::renewal(now).to_string(),
    }))
}

pub async fn list(State(app): Shared, Learner(person): Learner) -> Answer<Json<Vec<Course>>> {
    let mut courses = app.store.courses(person.id)?;
    for course in &mut courses {
        whose_turn(&app, course);
    }
    Ok(Json(courses))
}

pub async fn create(
    State(app): Shared,
    Learner(person): Learner,
    Body(form): Body<CourseForm>,
) -> Answer<(StatusCode, Json<Course>)> {
    let draft = checked(form)?;
    // Un parcours s'ouvre par une réponse du tuteur : sans elle, il resterait vide.
    allowed(&app, &person)?;
    let id = id::short();
    app.classroom.create(person.id, &id, &draft)?;
    Ok((StatusCode::CREATED, Json(find(&app, &person, &id)?)))
}

pub async fn edit(
    State(app): Shared,
    Learner(person): Learner,
    Path(id): Path<String>,
    Body(form): Body<CourseForm>,
) -> Answer<Json<Course>> {
    let draft = checked(form)?;
    if !app.store.edit_course(person.id, &id, &draft)? {
        return Err(No::no_course());
    }
    Ok(Json(find(&app, &person, &id)?))
}

pub async fn remove(State(app): Shared, Learner(person): Learner, Path(id): Path<String>) -> Answer<StatusCode> {
    let recordings = app.classroom.remove(person.id, &id)?.ok_or_else(No::no_course)?;
    app.dictation.erase(&recordings);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Before {
    before: i64,
}

pub async fn entries(
    State(app): Shared,
    Learner(person): Learner,
    Path(id): Path<String>,
    before: Result<Query<Before>, QueryRejection>,
) -> Answer<Json<Page>> {
    let Query(Before { before }) = before?;
    find(&app, &person, &id)?;
    Ok(Json(app.store.page(&id, Some(before), PAGE)?))
}

pub async fn say(
    State(app): Shared,
    Learner(person): Learner,
    Path(id): Path<String>,
    Body(message): Body<Message>,
) -> Answer<StatusCode> {
    find(&app, &person, &id)?;
    let text = message.text.trim();
    if text.is_empty() {
        return Err(No::invalid("Le message est vide."));
    }
    if message.key.is_empty() || message.key.len() > LONGEST_KEY {
        return Err(No::invalid("Ce message n'a pas de clé valable. Recharge la page."));
    }
    // Envoyé deux fois, le même message est accepté deux fois, même s'il a pris le reste du mois.
    if !app.store.has_said(&id, &message.key)? {
        allowed(&app, &person)?;
    }
    app.classroom.say(person.id, &id, text, &message.key)?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn retry(State(app): Shared, Learner(person): Learner, Path(id): Path<String>) -> Answer<StatusCode> {
    find(&app, &person, &id)?;
    allowed(&app, &person)?;
    app.classroom.retry(person.id, &id)?;
    Ok(StatusCode::ACCEPTED)
}

pub async fn notions(State(app): Shared, Learner(person): Learner) -> Answer<Json<Vec<Notion>>> {
    Ok(Json(app.store.notions(person.id)?))
}

pub async fn explanation(
    State(app): Shared,
    Learner(person): Learner,
    id: Result<Path<i64>, PathRejection>,
) -> Answer<Json<Explanation>> {
    let Path(id) = id?;
    let found = app.store.explanation(person.id, id)?;
    found.map(Json).ok_or_else(|| No::not_found("Cette notion n'existe pas, ou plus."))
}

/// Un parcours de cette personne.
pub fn find(app: &App, person: &Person, id: &str) -> Answer<Course> {
    let mut course = app.store.course(person.id, id)?.ok_or_else(No::no_course)?;
    whose_turn(app, &mut course);
    Ok(course)
}

fn whose_turn(app: &App, course: &mut Course) {
    if app.classroom.is_answering(&course.id) {
        course.awaiting = Awaiting::Tutor;
    }
}

/// Refuse si elle a atteint sa limite de tuteur du mois.
fn allowed(app: &Arc<App>, person: &Person) -> Answer<()> {
    let now = clock::now();
    if !Allowance::of(&app.store, person, now)?.tutor_exhausted() {
        return Ok(());
    }
    let day = clock::renewal_day(now);
    let message =
        format!("Tu as utilisé tout ton tuteur de ce mois-ci. Il revient le {day} ; d'ici là, tu peux tout relire.");
    Err(No::new(StatusCode::TOO_MANY_REQUESTS, Reason::TutorLimit, message))
}

fn checked(form: CourseForm) -> Answer<Draft> {
    let goal = form.goal.trim().to_string();
    if goal.is_empty() {
        return Err(No::invalid("Dis d'abord ce que tu veux apprendre."));
    }
    let name = form.name.as_deref().map(tidy).filter(|name| !name.is_empty()).unwrap_or_else(|| named_after(&goal));
    Ok(Draft {
        name: name.chars().take(LONGEST_NAME).collect(),
        goal,
        start: form.start.map(|start| start.trim().to_string()).filter(|start| !start.is_empty()),
        language: form.language,
    })
}

/// Le début de l'objectif, coupé entre deux mots.
fn named_after(goal: &str) -> String {
    let line = goal.lines().map(|line| tidy(line.trim_matches(['#', '*', '-', ' ']))).find(|line| !line.is_empty());
    let line = line.unwrap_or_else(|| tidy(goal));
    let mut name = String::new();
    for word in line.split(' ') {
        if name.chars().count() + word.chars().count() >= DERIVED_NAME {
            let cut = name.trim_end_matches([',', ';', ':', '.']);
            return if cut.is_empty() { line.chars().take(DERIVED_NAME).collect() } else { format!("{cut}…") };
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(word);
    }
    name.trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_parcours_sans_nom_prend_le_debut_de_son_objectif() {
        assert_eq!(named_after("Comprendre les statistiques."), "Comprendre les statistiques");
        assert_eq!(named_after("\n## Machine Learning Engineer\nMissions : …"), "Machine Learning Engineer");
        assert_eq!(
            named_after("Avoir toutes les compétences nécessaires pour réussir l'entretien, alors que je débute"),
            "Avoir toutes les compétences nécessaires pour…"
        );
        assert_eq!(named_after(&"a".repeat(200)).chars().count(), DERIVED_NAME);
        assert_eq!(named_after("---"), "---");
    }
}
