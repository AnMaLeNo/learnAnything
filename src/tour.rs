//! Un tour de conversation : la réponse du tuteur à un message, au fil de l'eau.
//!
//! Le tour vit sur le serveur, dans sa propre tâche : il va au bout même si la page disparaît. Ses
//! événements sont gardés dans l'ordre, chacun avec son numéro (son rang), pour qu'une page qui a
//! perdu la liaison puisse en rouvrir une et reprendre à partir du dernier numéro reçu.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::watch;

pub struct Tour {
    etat: Mutex<(Vec<Value>, bool)>,
    /// Le nombre d'événements : sert à réveiller ceux qui suivent le tour.
    signal: watch::Sender<usize>,
}

/// Ce qui est arrivé depuis la dernière fois qu'on a regardé.
pub enum Suite {
    /// De nouveaux événements, avec le numéro du premier.
    Evenements(usize, Vec<Value>),
    /// Rien depuis le délai donné : le tuteur réfléchit.
    Silence,
    /// Le tour est fini, et tout a été rendu.
    Fin,
}

impl Default for Tour {
    fn default() -> Self {
        Self { etat: Mutex::new((Vec::new(), false)), signal: watch::channel(0).0 }
    }
}

impl Tour {
    /// Ajoute un événement ; `fini` : c'est le dernier.
    pub fn ajouter(&self, evenement: Value, fini: bool) {
        let mut etat = self.etat.lock().unwrap();
        etat.0.push(evenement);
        etat.1 |= fini;
        self.signal.send_replace(etat.0.len());
    }

    /// Les événements à partir du numéro `depuis`, en attendant au plus `battement` s'il n'y en a pas encore.
    pub async fn suivre(&self, depuis: usize, battement: Duration) -> Suite {
        let mut signal = self.signal.subscribe();
        loop {
            {
                let etat = self.etat.lock().unwrap();
                if etat.0.len() > depuis {
                    return Suite::Evenements(depuis, etat.0[depuis..].to_vec());
                }
                if etat.1 {
                    return Suite::Fin;
                }
            }
            if tokio::time::timeout(battement, signal.changed()).await.is_err() {
                return Suite::Silence;
            }
        }
    }

    pub fn nombre(&self) -> usize {
        self.etat.lock().unwrap().0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn un_signe_de_vie_quand_rien_n_arrive_et_la_reprise_a_un_numero() {
        let tour = Tour::default();
        let court = Duration::from_millis(10);
        assert!(matches!(tour.suivre(0, court).await, Suite::Silence));
        tour.ajouter(json!({ "type": "texte" }), false);
        tour.ajouter(json!({ "type": "termine" }), true);
        let Suite::Evenements(0, tous) = tour.suivre(0, court).await else { panic!() };
        assert_eq!(tous.len(), 2);
        // Reprendre le fil à un numéro donné : ni perte ni répétition.
        let Suite::Evenements(1, suite) = tour.suivre(1, court).await else { panic!() };
        assert_eq!(suite, [json!({ "type": "termine" })]);
        assert!(matches!(tour.suivre(2, court).await, Suite::Fin));
    }
}
