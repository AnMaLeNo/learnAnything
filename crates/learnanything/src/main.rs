//! Le programme.

use anyhow::Context;
use learnanything::config::{self, Config};
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().len() > 1 {
        println!("{}", config::USAGE);
        return Ok(());
    }
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,rmcp=warn"));
    tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_writer(std::io::stderr).init();

    let config = Config::from_env()?;
    let address = config::address()?;
    let listener = TcpListener::bind(address).await.with_context(|| format!("impossible d'écouter sur {address}"))?;
    tracing::info!(
        "learnAnything sur http://{address} (données : {} ; {} ; {})",
        config.data.display(),
        config.portier.as_ref().map_or("une seule personne".into(), |p| format!("portier, pour {}", p.host)),
        config.gemini.as_ref().map_or("sans dictée".into(), |g| format!("dictée par {}", g.model)),
    );
    let (mut interrupted, mut terminated) = (signal(SignalKind::interrupt())?, signal(SignalKind::terminate())?);
    let stop = async move {
        tokio::select! {
            _ = interrupted.recv() => {}
            _ = terminated.recv() => {}
        }
    };
    learnanything::run(config, listener, stop).await
}
