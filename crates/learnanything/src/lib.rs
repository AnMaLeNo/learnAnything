//! learnAnything : apprendre n'importe quoi en partant de presque zéro.
//!
//! `docs/architecture.md` dit comment l'ensemble tient ; chaque module dit sa part.

pub mod api;
mod cards;
mod classroom;
mod clock;
pub mod config;
mod dictation;
mod id;
mod identity;
mod language;
mod limits;
mod markdown;
mod server;
mod speech;
pub mod store;
mod titles;
mod tutor;

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

use classroom::Classroom;
use config::Config;
use dictation::Dictation;
use identity::Identity;
use server::App;
use store::Store;
use tutor::Tutor;

/// Le nom de la base, dans le dossier des données.
pub const DATABASE: &str = "learnanything.db";
/// Celui des voix.
pub const RECORDINGS: &str = "dictees";
/// Celui où travaille le tuteur : ses sessions sont rangées d'après son chemin.
pub const DESK: &str = "tuteur";

/// Ce qu'on laisse aux réponses en cours quand le programme s'arrête.
const LAST_WORDS: Duration = Duration::from_secs(100);
/// Puis aux pages, pour finir de recevoir.
const FAREWELL: Duration = Duration::from_secs(3);

/// Un identifiant pour un nouveau parcours : son adresse dans la page.
pub fn new_course_id() -> String {
    id::short()
}

/// Sert l'appli sur cette écoute, jusqu'à ce que `stop` arrive : les réponses en cours vont alors au bout.
pub async fn run(
    config: Config,
    listener: TcpListener,
    stop: impl Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(&config.data).with_context(|| format!("les données, dans {}", config.data.display()))?;
    let data = config.data.canonicalize()?;
    let store = Arc::new(Store::open(&data.join(DATABASE)).context("la base")?);

    let tools = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.context("les outils du tuteur")?;
    let tutor = Tutor::new(config.claude, data.join(DESK), tools.local_addr()?.port())?;
    let classroom = Classroom::new(Arc::clone(&store), tutor, config.rest);
    classroom.recover().context("les réponses interrompues")?;
    let tools = tokio::spawn(axum::serve(tools, tutor::tools::router(classroom.clone())).into_future());
    let rest = tokio::spawn(classroom.clone().rest());

    let (closing, closed) = watch::channel(false);
    let app = App {
        store,
        classroom: classroom.clone(),
        dictation: Arc::new(Dictation::new(config.gemini, data.join(RECORDINGS))?),
        identity: Identity::new(config.portier)?,
        closed: closed.clone(),
    };
    // Pendant les derniers mots, le serveur sert encore : les pages voient la réponse finir.
    let stopped = async move {
        stop.await;
        tracing::info!("arrêt demandé : les réponses en cours vont au bout");
        if timeout(LAST_WORDS, classroom.wind_down()).await.is_err() {
            tracing::warn!("des réponses n'ont pas fini à temps");
        }
        closing.send_replace(true);
    };
    let mut farewell = closed;
    let served = axum::serve(listener, server::router(app)).with_graceful_shutdown(stopped);
    tokio::select! {
        served = served.into_future() => served?,
        () = async {
            // Une page qui ne lit plus ne retient pas le programme.
            let _ = farewell.wait_for(|closed| *closed).await;
            sleep(FAREWELL).await;
        } => {}
    }
    rest.abort();
    tools.abort();
    Ok(())
}
