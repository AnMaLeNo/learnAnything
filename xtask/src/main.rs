//! Les tâches de ce dépôt : `cargo xtask <tâche>`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use anyhow::{Context, bail};

const USAGE: &str = "\
cargo xtask web      construit la page
cargo xtask demo     montre learnAnything rempli de données inventées, avec un tuteur qui fait semblant
cargo xtask check    tout ce qui doit être vert : mise en forme, clippy, essais, page";

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("web") => web(),
        Some("demo") => demo(),
        Some("check") => check(),
        _ => bail!("quelle tâche ?\n\n{USAGE}"),
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("la racine du dépôt").to_path_buf()
}

/// Le même cargo que celui qui nous a lancés.
fn cargo(args: &[&str]) -> Command {
    let mut command = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.args(args).current_dir(root());
    command
}

fn npm(args: &[&str]) -> Command {
    let mut command = Command::new("npm");
    command.args(args).current_dir(root().join("web"));
    command
}

fn run(mut command: Command) -> anyhow::Result<()> {
    let words = std::iter::once(command.get_program()).chain(command.get_args());
    let name = words.map(|word| word.to_string_lossy()).collect::<Vec<_>>().join(" ");
    let status = command.status().with_context(|| format!("{name} ne se lance pas"))?;
    if status.success() { Ok(()) } else { bail!("{name} a échoué") }
}

/// Lance tout à la fois, et ne rend la main qu'une fois tout fini.
fn run_all(commands: Vec<Command>) -> anyhow::Result<()> {
    let results: Vec<anyhow::Result<()>> = std::thread::scope(|scope| {
        let running: Vec<_> = commands.into_iter().map(|command| scope.spawn(|| run(command))).collect();
        running.into_iter().map(|thread| thread.join().expect("une tâche")).collect()
    });
    results.into_iter().collect()
}

/// Installe les dépendances de la page, si elles ne sont pas celles que le dépôt demande.
fn node_modules() -> anyhow::Result<()> {
    let written = |file: &str| {
        let file = root().join("web").join(file);
        std::fs::metadata(file).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
    };
    if written("node_modules/.package-lock.json") < written("package-lock.json") {
        run(npm(&["ci", "--no-audit", "--no-fund"]))?;
    }
    Ok(())
}

fn web() -> anyhow::Result<()> {
    node_modules()?;
    run(npm(&["run", "--silent", "build"]))
}

fn demo() -> anyhow::Result<()> {
    web()?;
    run(cargo(&["run", "--quiet", "--package", "sandbox", "--bin", "demo"]))
}

fn check() -> anyhow::Result<()> {
    // Le programme embarque la page.
    web()?;
    run_all(vec![
        cargo(&["fmt", "--all", "--check"]),
        npm(&["run", "--silent", "lint"]),
        npm(&["run", "--silent", "test"]),
    ])?;
    run(cargo(&["clippy", "--quiet", "--workspace", "--all-targets", "--", "-D", "warnings"]))?;
    run(cargo(&["test", "--quiet", "--workspace"]))?;
    // `cargo test` vient de réécrire les types de l'API pour la page.
    let mut types = Command::new("git");
    types.args(["diff", "--exit-code", "--stat", "--", "web/src/api/types.ts"]).current_dir(root());
    run(types).context("le contrat a changé : garde le nouveau web/src/api/types.ts")
}
