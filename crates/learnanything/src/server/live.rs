//! Le flux d'un parcours ouvert.

use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::HeaderName;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::stream;
use serde::Deserialize;
use tokio::sync::oneshot;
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

/// Les flux d'une même personne. Un de plus ferme le plus ancien, au lieu d'être refusé : un téléphone qui perd le réseau en
/// laisse derrière lui, que rien ne distingue d'une page vivante.
const EACH: usize = 20;

/// Les flux ouverts de chacun, du plus ancien au plus récent.
#[derive(Default)]
pub struct Flows(Mutex<HashMap<i64, VecDeque<oneshot::Sender<()>>>>);

impl Flows {
    /// Ouvre un flux de plus. Ce qu'il rend aboutit quand il doit laisser sa place.
    fn open(&self, person: i64) -> oneshot::Receiver<()> {
        let (place, lost) = oneshot::channel();
        let mut open = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let flows = open.entry(person).or_default();
        flows.retain(|flow| !flow.is_closed());
        if flows.len() >= EACH {
            flows.pop_front();
        }
        flows.push_back(place);
        lost
    }
}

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
    let seat = app.classroom.watch(person.id, &id, after)?.ok_or_else(No::no_course)?;
    let (until, lost) = (Instant::now() + LIFETIME, app.flows.open(person.id));
    let start = (Some(seat.opened), seat.next, lost, app.closed.clone());
    let flow = stream::unfold(start, move |(opened, mut next, mut lost, mut closed)| async move {
        let news = match opened {
            Some(opened) => opened,
            None => tokio::select! {
                // Dans cet ordre : à l'arrêt, ce qui attend encore part avant que le flux se ferme.
                biased;
                // Une page trop en retard, un parcours supprimé : la fin du flux la fait se rebrancher.
                news = next.recv() => news.ok()?,
                _ = closed.wait_for(|closed| *closed) => return None,
                _ = &mut lost => return None,
                () = sleep_until(until) => return None,
            },
        };
        Some((event(&news), (None, next, lost, closed)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_flux_de_trop_ferme_le_plus_ancien() {
        let flows = Flows::default();
        let mut open: Vec<_> = (0..EACH).map(|_| flows.open(1)).collect();
        assert!(open.iter_mut().all(|flow| flow.try_recv() == Err(oneshot::error::TryRecvError::Empty)));
        drop(open.remove(3)); // une page fermée laisse sa place
        open.push(flows.open(1));
        flows.open(2);
        assert!(open.iter_mut().all(|flow| flow.try_recv() == Err(oneshot::error::TryRecvError::Empty)));
        open.push(flows.open(1));
        let closed: Vec<bool> =
            open.iter_mut().map(|flow| flow.try_recv() != Err(oneshot::error::TryRecvError::Empty)).collect();
        assert!(closed[0] && !closed[1..].contains(&true), "{closed:?}");
    }
}
