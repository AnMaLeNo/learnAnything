//! Un monde à part où faire tourner le vrai learnAnything, sans compte Claude, sans portier et sans Google.
//!
//! Il sert deux fois : aux essais de bout en bout (`tests/`), et à la démonstration, un serveur rempli de données inventées
//! où l'on peut regarder et cliquer (`cargo xtask demo`).

pub mod claude_code;
pub mod demo;
pub mod gemini;
pub mod portier;
mod visitor;
mod world;

pub use visitor::{Answer, Live, Visitor};
pub use world::{Gate, TOKEN, TRANSCRIBER, World};
