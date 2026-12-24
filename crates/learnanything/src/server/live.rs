//! Le flux d'un parcours ouvert.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::HeaderName;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::stream;
use serde::Deserialize;
use tokio::time::{Instant, sleep_until};

use super::Shared;
use super::entrance::Learner;
use super::refusal::{Answer, No};
use crate::api::Live;

/// Le silence au bout duquel le serveur donne un signe de vie : c'est à son absence que la page reconnaît une liaison morte.
const PULSE: Duration = Duration::from_secs(5);
/// Un flux ne vaut que pour la personne qui l'a ouvert : au bout de ce temps, la page se rebranche et montre de nouveau qui
/// elle est.
const LIFETIME: Duration = Duration::from_secs(15 * 60);

#[derive(Deserialize)]
pub struct From {
    after: Option<i64>,
}

pub async fn live(
    State(app): Shared,
    Learner(person): Learner,
    Path(id): Path<String>,
    from: Result<Query<From>, axum::extract::rejection::QueryRejection>,
) -> Answer<impl IntoResponse> {
    let Query(From { after }) = from?;
    app.store.course(person.id, &id)?.ok_or_else(No::no_course)?;
    let seat = app.classroom.watch(&id, after)?;
    let until = Instant::now() + LIFETIME;
    let flow =
        stream::unfold((Some(seat.opened), seat.next, Arc::clone(&app)), move |(opened, mut next, app)| async move {
            let news = match opened {
                Some(opened) => opened,
                None => {
                    let mut closed = app.closed.clone();
                    tokio::select! {
                        // Dans cet ordre : à l'arrêt, ce qui attend encore part avant que le flux se ferme.
                        biased;
                        // Une page trop en retard, un parcours supprimé : la fin du flux la fait se rebrancher.
                        news = next.recv() => news.ok()?,
                        _ = closed.wait_for(|closed| *closed) => return None,
                        () = sleep_until(until) => return None,
                    }
                }
            };
            Some((event(&news), (None, next, app)))
        });
    // Un proxy qui garderait le flux pour le rendre d'un coup le rendrait inutile.
    let unbuffered = [(HeaderName::from_static("x-accel-buffering"), "no")];
    Ok((unbuffered, Sse::new(flow).keep_alive(KeepAlive::new().interval(PULSE))))
}

fn event(news: &Live) -> Result<Event, Infallible> {
    Ok(Event::default().json_data(news).unwrap_or_else(|e| {
        tracing::error!("un évènement ne s'écrit pas : {e}");
        Event::default().comment("")
    }))
}
