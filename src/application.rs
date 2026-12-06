//! L'appli en marche : les parcours, les personnes, et les tours de conversation en cours.
//!
//! Chaque message de l'élève ouvre un tour, qui vit dans sa propre tâche : il va au bout même si le
//! navigateur se ferme en route, et la conversation enregistrée reste complète.
//!
//! Quand un parcours reste `repos` sans message et que la session de son tuteur est grosse, le back
//! la fait compacter (voir `tuteur.rs`) : elle est encore dans le cache de Claude, qui se perd au
//! bout d'une heure, et la reprise coûtera ainsi bien moins cher.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::{mpsc, watch};

use crate::depot::Depot;
use crate::dictee::Dictee;
use crate::enregistrements::Enregistrements;
use crate::identite::{Identite, Injoignable};
use crate::outils::horloge;
use crate::personnes::{Limite, Personne, Personnes, mois_courant, reprise};
use crate::tour::Tour;
use crate::tuteur::{COMPACTAGE_AU_REPOS, Evenement, Tuteur};

/// Le temps sans message avant de compacter une grosse session.
pub const REPOS: Duration = Duration::from_secs(45 * 60);
/// Au-delà, la session n'est plus dans le cache de Claude : la compacter ne rapporte plus rien.
const CACHE: f64 = 55.0 * 60.0;

/// Ce qu'il faut pour ouvrir l'appli.
pub struct Reglages {
    /// Le dossier des données.
    pub donnees: PathBuf,
    /// Le dossier du front, tel que son outil de build le produit.
    pub front: PathBuf,
    pub tuteur: Tuteur,
    /// `None` : pas de dictée sur cette installation.
    pub dictee: Option<Dictee>,
    pub identite: Identite,
    pub repos: Duration,
    /// La taille de session (en jetons) au-delà de laquelle on compacte au repos.
    pub seuil: u64,
}

impl Reglages {
    /// Les réglages par défaut d'un serveur à une seule personne, sans dictée.
    pub fn simples(donnees: PathBuf, front: PathBuf, tuteur: Tuteur) -> Self {
        Self { donnees, front, tuteur, dictee: None, identite: Identite::Seule, repos: REPOS, seuil: COMPACTAGE_AU_REPOS }
    }
}

#[derive(Default)]
struct Etat {
    /// Parcours en train de répondre → son tour.
    tours: HashMap<String, Arc<Tour>>,
    /// Parcours → le numéro du minuteur qui le compactera s'il reste au repos. Un minuteur qui se
    /// réveille sans y trouver son numéro a été remplacé : il ne fait rien.
    minuteurs: HashMap<String, u64>,
    dernier_minuteur: u64,
    /// Parcours en train d'être compacté → de quoi attendre que ce soit fini.
    compactages: HashMap<String, watch::Receiver<bool>>,
    /// Les parcours d'avant les comptes : ils reviendront au propriétaire, à sa première visite.
    sans_personne: Vec<String>,
}

pub struct Application {
    pub depot: Depot,
    pub personnes: Personnes,
    pub identite: Identite,
    pub tuteur: Tuteur,
    pub dictee: Option<Dictee>,
    pub enregistrements: Enregistrements,
    pub front: PathBuf,
    repos: Duration,
    seuil: u64,
    etat: Mutex<Etat>,
}

pub fn message_limite() -> String {
    format!("Tu as atteint ta limite de ce mois-ci. Le tuteur revient le {} ; d'ici là, tu peux tout relire.", reprise())
}

pub fn message_dictee() -> String {
    format!("Tu as utilisé tes minutes de dictée de ce mois-ci. Le micro revient le {} ; d'ici là, tu peux écrire.", reprise())
}

impl Application {
    pub fn ouvrir(reglages: Reglages) -> std::io::Result<Arc<Self>> {
        let depot = Depot::ouvrir(&reglages.donnees)?;
        let sans_personne = depot.proprietaires().into_iter().filter(|(_, a_qui)| a_qui.is_none()).map(|(i, _)| i).collect();
        let app = Arc::new(Self {
            personnes: Personnes::ouvrir(&reglages.donnees),
            depot,
            identite: reglages.identite,
            tuteur: reglages.tuteur,
            dictee: reglages.dictee,
            enregistrements: Enregistrements::ouvrir(&reglages.donnees),
            front: reglages.front,
            repos: reglages.repos,
            seuil: reglages.seuil,
            etat: Mutex::new(Etat { sans_personne, ..Etat::default() }),
        });
        // Au démarrage, les parcours quittés depuis peu retrouvent leur minuteur.
        for (identifiant, _) in app.depot.proprietaires() {
            let dernier = app.depot.meta(&identifiant).ok().and_then(|m| m["dernier_tour"].as_f64()).unwrap_or(0.0);
            let ecoule = horloge() - dernier;
            if ecoule < CACHE {
                app.attendre_le_repos(&identifiant, app.repos.saturating_sub(Duration::from_secs_f64(ecoule.max(0.0))));
            }
        }
        Ok(app)
    }

    /// La personne à qui appartient une requête, d'après son en-tête `Cookie` ; `None` s'il n'y a personne.
    pub async fn personne(&self, cookie: &str) -> Result<Option<Personne>, Injoignable> {
        let Some(qui) = self.identite.qui(cookie).await? else { return Ok(None) };
        let personne = self.personnes.venir(&qui.email, qui.proprietaire);
        if personne.proprietaire {
            let a_rattacher = std::mem::take(&mut self.etat.lock().unwrap().sans_personne);
            for identifiant in a_rattacher {
                self.depot.noter(&identifiant, json!({ "personne": personne.id }));
            }
        }
        Ok(Some(personne))
    }

    /// Ce que la page sait de la personne connectée, et de ce qu'elle peut encore faire ce mois-ci.
    pub fn moi(&self, personne: &Personne) -> Value {
        let bloquee = self.personnes.bloquee(personne);
        let sans_dictee = self.dictee.is_some() && self.personnes.sans_dictee(personne);
        json!({
            "email": personne.email,
            "proprietaire": personne.proprietaire,
            "bloquee": bloquee,
            "message": bloquee.then(message_limite),
            "deconnexion": self.identite.deconnexion(),
            // Le micro : il faut que la dictée soit réglée sur ce serveur, et qu'il reste des minutes ce mois-ci.
            "dictee": self.dictee.is_some() && !sans_dictee,
            "message_dictee": sans_dictee.then(message_dictee),
        })
    }

    /// Ce que voit le propriétaire : chaque personne, ce qu'elle a consommé ce mois-ci et ses limites.
    pub async fn gestion(&self) -> Value {
        let parcours = self.depot.proprietaires();
        let mut personnes = self.personnes.toutes();
        personnes.sort_by_key(|p| (!p.proprietaire, p.arrivee_le.clone()));
        let personnes: Vec<Value> = personnes
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "email": p.email,
                    "proprietaire": p.proprietaire,
                    "arrivee_le": p.arrivee_le,
                    "parcours": parcours.iter().filter(|(_, a_qui)| a_qui.as_deref() == Some(p.id.as_str())).count(),
                    "dollars": (self.personnes.dollars(&p.id) * 100.0).round() / 100.0,
                    "bloquee": self.personnes.bloquee(p),
                    "limite": p.limite,
                    "minutes": (self.personnes.minutes(&p.id) * 10.0).round() / 10.0,
                    "sans_dictee": self.personnes.sans_dictee(p),
                    "limite_dictee": p.limite_dictee,
                })
            })
            .collect();
        json!({
            "mois": mois_courant(),
            "reprise": reprise(),
            "limite": self.personnes.par_defaut(Limite::Tuteur),
            "limite_dictee": self.personnes.par_defaut(Limite::Dictee),
            "personnes": personnes,
            "portail": self.identite.portail().await,
        })
    }

    pub fn en_cours(&self, identifiant: &str) -> bool {
        self.etat.lock().unwrap().tours.contains_key(identifiant)
    }

    /// Le tour en cours sur ce parcours, ou `None` si le tuteur ne répond pas.
    pub fn tour(&self, identifiant: &str) -> Option<Arc<Tour>> {
        self.etat.lock().unwrap().tours.get(identifiant).cloned()
    }

    /// Lance un tour et le rend, ou `None` si le tuteur répond déjà sur ce parcours.
    pub fn envoyer(self: &Arc<Self>, identifiant: &str, texte: &str) -> Option<Arc<Tour>> {
        let tour = Arc::new(Tour::default());
        let compactage = {
            let mut etat = self.etat.lock().unwrap();
            if etat.tours.contains_key(identifiant) {
                return None;
            }
            etat.tours.insert(identifiant.to_string(), tour.clone());
            etat.minuteurs.remove(identifiant);
            etat.compactages.get(identifiant).cloned()
        };
        self.depot.ajouter_message(identifiant, json!({ "role": "eleve", "texte": texte }));
        let (app, identifiant, texte, rendu) = (self.clone(), identifiant.to_string(), texte.to_string(), tour.clone());
        tokio::spawn(async move {
            // Le tour est joué dans une tâche à lui : si elle casse, le parcours ne reste pas bloqué « en cours ».
            let jeu = tokio::spawn(app.clone().jouer(identifiant.clone(), texte, tour.clone(), compactage));
            if let Err(panne) = jeu.await {
                let message = format!("Erreur interne : {panne}");
                app.depot.ajouter_message(&identifiant, json!({ "role": "erreur", "texte": message }));
                tour.ajouter(json!({ "type": "erreur", "message": message }), false);
            }
            app.etat.lock().unwrap().tours.remove(&identifiant);
            tour.ajouter(json!({ "type": "termine" }), true);
            app.depot.noter(&identifiant, json!({ "dernier_tour": horloge() }));
            app.attendre_le_repos(&identifiant, app.repos);
        });
        Some(rendu)
    }

    /// Fait répondre le tuteur, et tient à mesure la conversation enregistrée et les compteurs.
    async fn jouer(self: Arc<Self>, identifiant: String, texte: String, tour: Arc<Tour>, compactage: Option<watch::Receiver<bool>>) {
        if let Some(mut compactage) = compactage {
            // La session est en train d'être résumée : le message passe juste après.
            let _ = compactage.wait_for(|fini| *fini).await;
        }
        let (Ok(dossier), Ok(meta)) = (self.depot.dossier(&identifiant, None), self.depot.meta(&identifiant)) else { return };
        let (sortie, mut evenements) = mpsc::unbounded_channel();
        let production = async {
            self.tuteur.repondre(&dossier, &meta, &texte, &sortie).await;
            drop(sortie);
        };
        let suivi = async {
            while let Some(evenement) = evenements.recv().await {
                match evenement {
                    Evenement::Session(session) => self.depot.noter(&identifiant, json!({ "session": session })),
                    Evenement::Contexte(jetons) => self.depot.noter(&identifiant, json!({ "contexte": jetons })),
                    Evenement::Cout(dollars) => self.personnes.compter(meta["personne"].as_str(), "tuteur", &identifiant, dollars, 0.0),
                    Evenement::Texte(morceau) => tour.ajouter(json!({ "type": "texte", "texte": morceau }), false),
                    Evenement::Message(message) => {
                        self.depot.ajouter_message(&identifiant, json!({ "role": "tuteur", "texte": message }));
                        tour.ajouter(json!({ "type": "message", "texte": message }), false);
                    }
                    Evenement::Outil { outil, entree } => {
                        self.depot.ajouter_message(&identifiant, json!({ "role": "outil", "outil": outil, "entree": entree }));
                        tour.ajouter(json!({ "type": "outil", "outil": outil, "entree": entree, "noeuds": self.depot.noeuds(&identifiant) }), false);
                    }
                    Evenement::Erreur(message) => {
                        self.depot.ajouter_message(&identifiant, json!({ "role": "erreur", "texte": message }));
                        tour.ajouter(json!({ "type": "erreur", "message": message }), false);
                    }
                    Evenement::Fin => tour.ajouter(json!({ "type": "fin" }), false),
                }
            }
        };
        tokio::join!(production, suivi);
    }

    /// Arme le minuteur qui compactera ce parcours s'il reste `delai` sans message.
    fn attendre_le_repos(self: &Arc<Self>, identifiant: &str, delai: Duration) {
        if self.depot.meta(identifiant).is_err() {
            return;
        }
        let numero = {
            let mut etat = self.etat.lock().unwrap();
            etat.dernier_minuteur += 1;
            let numero = etat.dernier_minuteur;
            etat.minuteurs.insert(identifiant.to_string(), numero);
            numero
        };
        let (app, identifiant) = (self.clone(), identifiant.to_string());
        tokio::spawn(async move {
            tokio::time::sleep(delai).await;
            app.compacter_au_repos(&identifiant, numero).await;
        });
    }

    /// La personne s'est arrêtée : si la session du tuteur est grosse, on la fait résumer tant qu'elle est en cache.
    async fn compacter_au_repos(&self, identifiant: &str, numero: u64) {
        let fini = {
            let mut etat = self.etat.lock().unwrap();
            if etat.minuteurs.get(identifiant) != Some(&numero) {
                return; // un message est arrivé entre-temps, ou un autre minuteur a pris le relais
            }
            etat.minuteurs.remove(identifiant);
            if etat.tours.contains_key(identifiant) || etat.compactages.contains_key(identifiant) {
                return;
            }
            let (fini, suivi) = watch::channel(false);
            etat.compactages.insert(identifiant.to_string(), suivi);
            fini
        };
        if let (Ok(dossier), Ok(meta)) = (self.depot.dossier(identifiant, None), self.depot.meta(identifiant))
            && let Some(avant) = meta["contexte"].as_u64().filter(|c| *c > self.seuil)
        {
            let (jetons, dollars) = self.tuteur.compacter(&dossier, &meta).await;
            if let Some(jetons) = jetons {
                self.depot.noter(identifiant, json!({ "contexte": jetons }));
            }
            self.personnes.compter(meta["personne"].as_str(), "compactage", identifiant, dollars, 0.0);
            eprintln!("compactage au repos de {identifiant} : {avant} -> {} jetons", jetons.map_or("?".into(), |j| j.to_string()));
        }
        self.etat.lock().unwrap().compactages.remove(identifiant);
        fini.send_replace(true);
    }
}
