//! Un monde à part : le vrai serveur, dans ce processus, entouré de ses doublures, et tout ce qu'il écrit dans un dossier qui
//! disparaît avec lui.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant};

use learnanything::config::{self, Config, Rest};
use tempfile::TempDir;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tracing_subscriber::EnvFilter;

use crate::claude_code::Double;
use crate::claude_code::script::Step;
use crate::gemini::{self, Gemini};
use crate::portier::{self, Portier};
use crate::visitor::{Address, PATIENCE, Visitor};

pub const TRANSCRIBER: &str = "gemini-transcribe-1";
/// Le jeton du compte Claude.
pub const TOKEN: &str = "jeton-d-essai";

pub struct World {
    pub claude: Double,
    pub portier: Portier,
    pub gemini: Gemini,
    /// Les réglages du serveur : les changer vaut pour son prochain démarrage.
    pub config: Config,
    /// Où il écoute. Par défaut, un port libre, un autre à chaque démarrage.
    pub listen: SocketAddr,
    address: Address,
    server: Option<Server>,
    folder: TempDir,
}

/// Le serveur a ses propres fils : on peut l'arrêter net, comme une machine qui s'éteint.
struct Server {
    runtime: Runtime,
    stop: Option<oneshot::Sender<()>>,
    done: JoinHandle<anyhow::Result<()>>,
}

/// Une porte fermée : le faux Claude qui la rencontre attend que l'essai l'ouvre.
pub struct Gate(PathBuf);

impl Gate {
    pub fn step(&self) -> Step {
        Step::WaitFor(self.0.clone())
    }

    pub fn open(&self) {
        std::fs::write(&self.0, "").unwrap();
    }
}

impl World {
    /// Un monde neuf, son serveur en marche.
    pub async fn open(claude: &Path, settle: impl FnOnce(&mut Config)) -> Self {
        let mut world = Self::new(claude, settle).await;
        world.start();
        world
    }

    /// Un monde neuf, sans serveur encore. `claude` : le programme qui joue Claude Code, et qu'on appelle ici de ce nom.
    /// `settle` : ce qu'on change aux réglages.
    pub async fn new(claude: &Path, settle: impl FnOnce(&mut Config)) -> Self {
        static LOG: Once = Once::new();
        LOG.call_once(|| {
            let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("off"));
            tracing_subscriber::fmt().with_env_filter(filter).with_target(false).with_test_writer().init();
        });
        let folder = tempfile::Builder::new().prefix("learnanything-").tempdir().unwrap();
        let (portier, gemini) = (Portier::listen(folder.path()), Gemini::listen().await);
        let double = Double { home: folder.path().join("sessions") };
        let program = folder.path().join("claude");
        std::os::unix::fs::symlink(claude, &program).unwrap();
        let mut config = Config {
            data: folder.path().join("donnees"),
            claude: config::Claude {
                program,
                model: "opus".into(),
                effort: None,
                home: Some(double.home.clone()),
                token: Some(TOKEN.into()),
            },
            portier: Some(config::Portier { socket: portier.socket.clone(), host: portier::HOST.into() }),
            gemini: Some(config::Gemini {
                key: gemini::KEY.into(),
                url: gemini.url.clone(),
                model: TRANSCRIBER.into(),
            }),
            rest: Rest::default(),
        };
        settle(&mut config);
        Self {
            claude: double,
            portier,
            gemini,
            config,
            listen: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            address: Address::default(),
            server: None,
            folder,
        }
    }

    // --- Le serveur ---------------------------------------------------------------------------------------------------------------

    /// Le lance, sur les données qu'il a déjà.
    pub fn start(&mut self) {
        assert!(self.server.is_none(), "le serveur tourne déjà");
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let listener = std::net::TcpListener::bind(self.listen).unwrap_or_else(|why| panic!("{} : {why}", self.listen));
        listener.set_nonblocking(true).unwrap();
        self.address.set(format!("http://{}", listener.local_addr().unwrap()));
        let (stop, stopped) = oneshot::channel();
        let config = self.config.clone();
        let done = runtime.spawn(async move {
            let listener = tokio::net::TcpListener::from_std(listener)?;
            let stopped = async {
                let _ = stopped.await;
            };
            learnanything::run(config, listener, stopped).await
        });
        self.server = Some(Server { runtime, stop: Some(stop), done });
    }

    /// Lui demande de s'arrêter, comme systemd ou Docker, sans attendre qu'il l'ait fait.
    pub fn ask_to_stop(&mut self) {
        let server = self.server.as_mut().expect("le serveur tourne");
        server.stop.take().expect("on le lui a déjà demandé").send(()).expect("le serveur écoute");
    }

    /// Attend qu'il se soit arrêté de lui-même.
    pub async fn stopped(&mut self) {
        let Server { runtime, done, .. } = self.server.take().expect("le serveur tourne");
        let end = tokio::time::timeout(PATIENCE, done).await.expect("le serveur ne s'arrête pas");
        end.expect("le serveur a paniqué").expect("le serveur finit bien");
        runtime.shutdown_background();
    }

    pub async fn stop(&mut self) {
        self.ask_to_stop();
        self.stopped().await;
    }

    pub async fn restart(&mut self) {
        self.stop().await;
        self.start();
    }

    /// L'arrête net : rien ne finit, ce qui courait est perdu.
    pub fn cut(&mut self) {
        let Some(Server { runtime, .. }) = self.server.take() else { return };
        // Depuis un autre fil : un runtime ne s'éteint pas de l'intérieur d'un autre. Au retour, tous ses Claude sont tués.
        let _ = std::thread::spawn(move || runtime.shutdown_timeout(PATIENCE)).join();
    }

    // --- Autour ---------------------------------------------------------------------------------------------------------------------

    /// La personne de ce prénom, connectée.
    pub fn visitor(&self, name: &str) -> Visitor {
        Visitor::new(self.address.clone(), Some(name))
    }

    pub fn owner(&self) -> Visitor {
        self.visitor(portier::OWNER)
    }

    /// Quelqu'un qui n'est pas connecté.
    pub fn stranger(&self) -> Visitor {
        Visitor::new(self.address.clone(), None)
    }

    pub fn gate(&self, name: &str) -> Gate {
        Gate(self.folder.path().join(name))
    }

    /// La base du serveur, à lire à côté de lui.
    pub fn database(&self) -> rusqlite::Connection {
        let database = rusqlite::Connection::open(self.config.data.join(learnanything::DATABASE)).unwrap();
        database.busy_timeout(Duration::from_secs(5)).unwrap();
        database
    }

    /// Les voix gardées.
    pub fn recordings(&self) -> Vec<PathBuf> {
        let list =
            |folder: PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
        list(self.config.data.join(learnanything::RECORDINGS)).flat_map(list).collect()
    }

    /// Attend qu'une chose qui ne passe pas par le flux soit vraie.
    pub async fn until(&self, what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + PATIENCE;
        while !done() {
            assert!(Instant::now() < end, "toujours pas : {what}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.cut();
        // Un Claude tué met un instant à mourir. S'il écrivait encore, le dossier ne s'effacerait pas en entier.
        let end = Instant::now() + Duration::from_secs(1);
        while self.claude.running() > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
        if std::thread::panicking() {
            for (rank, call) in self.claude.calls().iter().enumerate() {
                let how = if call.options.resume { "--resume" } else { "--session-id" };
                eprintln!("--- Claude, lancement {} ({how} {}) ---\n{}", rank + 1, call.options.session, call.message);
            }
        }
    }
}
