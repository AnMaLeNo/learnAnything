//! La salle de classe : les réponses en cours, et ce que voient les pages qui ont un parcours ouvert.
//!
//! Un parcours a une *pièce* tant qu'il s'y passe quelque chose, ou qu'une page le regarde. Tout ce qui s'ajoute à la
//! discussion passe par elle, sous un seul verrou : une page qui arrive reçoit un état, puis exactement ce qui le suit.
//!
//! Ce que le tuteur est en train d'écrire n'est qu'un aperçu : son message entre dans la base une fois fini, d'un bloc.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::{Notify, Semaphore, broadcast};

use crate::api::{AccountUsage, Content, Entry, Instant, Live, Notion, Page, Trouble, Turn};
use crate::config::Rest;
use crate::speech::Speech;
use crate::store::{self, Draft, Expense, Lesson, Refused, Removed, Store};
use crate::tutor::prompts::{self, Ask};
use crate::tutor::{Cause, End, Event, Failure, Launch, Outcome, Session, Tutor};
use crate::{cards, clock, id};

/// Ce qu'une page reçoit d'abord d'une discussion ; le reste vient en remontant.
const FIRST_PAGE: u32 = 60;
/// Ce qu'on rappelle de la discussion à une session neuve.
const REMEMBERED: u32 = 14;
/// Les messages du tuteur où l'on cherche l'explication d'une notion.
const REREAD: u32 = 30;
/// Les tours en même temps, sur toute la machine : chacun lance un Claude Code de quelques centaines de mégaoctets.
const SEATS: usize = 6;
/// Les tours en même temps pour une même personne. Ce qu'un tour coûte ne se sait qu'à la fin : sans cette borne, cent demandes
/// d'un coup passeraient toutes sous la limite du mois.
const EACH: usize = 2;
/// Au-delà, Claude n'a plus la session en cache : la résumer ne rapporte plus rien.
const CACHED: Duration = Duration::from_secs(55 * 60);
/// Une page qui a autant de retard sur le flux se rebranche et repart d'un état.
const BACKLOG: usize = 1024;

pub struct Classroom {
    store: Arc<Store>,
    tutor: Tutor,
    rest: Rest,
    rooms: Mutex<Rooms>,
    /// Jeton d'un tour → son parcours.
    passes: Mutex<HashMap<String, String>>,
    seats: Semaphore,
    account: Mutex<Option<AccountUsage>>,
    /// Un travail vient de finir.
    quieter: Notify,
}

#[derive(Default)]
struct Rooms {
    open: HashMap<String, Room>,
    /// Les tours en cours, par personne. Celui d'un parcours supprimé compte jusqu'à sa fin.
    learners: HashMap<i64, usize>,
    /// Les sessions qu'on efface.
    erasing: usize,
    /// Le programme s'arrête : plus aucun tour ne commence.
    closing: bool,
}

struct Room {
    turn: Option<Turn>,
    /// Le message que le tuteur est en train d'écrire.
    speech: Speech,
    /// Les notions qu'il vient d'enregistrer ou de corriger par un outil, dans l'ordre : elles se montrent quand il lit que
    /// c'est fait, donc après ce qu'il a écrit avant.
    kept: VecDeque<(Notion, Kept)>,
    /// La base a refusé une partie de sa réponse.
    spoiled: Option<store::Error>,
    pages: broadcast::Sender<Live>,
    /// Qui se sert de la session du tuteur : un tour, ou un résumé.
    session: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kept {
    New,
    Corrected,
}

/// Pourquoi un tour ne commence pas.
#[derive(Debug, PartialEq)]
pub enum Denied {
    /// Le tuteur répond déjà.
    Busy,
    /// Il répond déjà à cette personne dans d'autres parcours.
    Elsewhere,
    /// Il n'y a pas de réponse à relancer.
    Nothing,
    /// Le programme s'arrête.
    Closing,
    Store(store::Error),
}

impl From<store::Error> for Denied {
    fn from(error: store::Error) -> Self {
        Self::Store(error)
    }
}

/// Une page branchée sur un parcours.
pub struct Seat {
    pub opened: Live,
    pub next: broadcast::Receiver<Live>,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            turn: None,
            speech: Speech::default(),
            kept: VecDeque::new(),
            spoiled: None,
            pages: broadcast::channel(BACKLOG).0,
            session: Arc::default(),
        }
    }
}

impl Room {
    fn tell(&self, news: Live) {
        // Sans page ouverte, personne n'écoute, et c'est normal.
        let _ = self.pages.send(news);
    }

    fn deserted(&self) -> bool {
        self.turn.is_none() && self.pages.receiver_count() == 0 && Arc::strong_count(&self.session) == 1
    }

    /// Efface l'aperçu du message en cours.
    fn clear_preview(&mut self) {
        self.speech = Speech::default();
        let Some(turn) = self.turn.as_mut().filter(|turn| !turn.text.is_empty()) else { return };
        turn.text.clear();
        let turn = Some(turn.clone());
        self.tell(Live::Turn { turn });
    }
}

impl Rooms {
    fn enter(&mut self, course: &str) -> &mut Room {
        self.open.retain(|_, room| !room.deserted());
        self.open.entry(course.to_string()).or_default()
    }

    /// Un tour peut commencer dans ce parcours, pour cette personne.
    fn available(&self, person: i64, course: &str) -> Result<(), Denied> {
        if self.closing {
            return Err(Denied::Closing);
        }
        if self.open.get(course).is_some_and(|room| room.turn.is_some()) {
            return Err(Denied::Busy);
        }
        if self.learners.get(&person).is_some_and(|turns| *turns >= EACH) {
            return Err(Denied::Elsewhere);
        }
        Ok(())
    }

    fn leave(&mut self, person: i64) {
        if let Some(turns) = self.learners.get_mut(&person) {
            *turns -= 1;
        }
        self.learners.retain(|_, turns| *turns > 0);
    }
}

impl Classroom {
    pub fn new(store: Arc<Store>, tutor: Tutor, rest: Rest) -> Arc<Self> {
        Arc::new(Self {
            store,
            tutor,
            rest,
            rooms: Mutex::default(),
            passes: Mutex::default(),
            seats: Semaphore::new(SEATS),
            account: Mutex::default(),
            quieter: Notify::new(),
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Où en est le compte Claude, d'après son dernier tour.
    pub fn account(&self) -> Option<AccountUsage> {
        locked(&self.account).clone()
    }

    fn rooms(&self) -> MutexGuard<'_, Rooms> {
        locked(&self.rooms)
    }

    /// Au démarrage : les réponses emportées par un arrêt brutal deviennent des échecs, qu'on peut relancer.
    pub fn recover(&self) -> store::Result<()> {
        for course in self.store.interrupted()? {
            let failure = Failure::broken("le programme s'est arrêté pendant la réponse");
            let mut rooms = self.rooms();
            self.fail(rooms.enter(&course), &course, &failure);
            self.store.set_answering(&course, false)?;
        }
        Ok(())
    }

    // Les pages.

    /// Branche une page : l'état de la discussion depuis l'élément `after` (ou ses derniers éléments), puis ce qui arrive.
    /// `None` s'il n'est pas à cette personne.
    pub fn watch(&self, person: i64, course: &str, after: Option<i64>) -> store::Result<Option<Seat>> {
        let mut rooms = self.rooms();
        if self.store.course(person, course)?.is_none() {
            return Ok(None);
        }
        let next = after.map(|after| self.store.since(course, after)).transpose()?.flatten();
        let follows = next.is_some();
        let page = match next {
            Some(entries) => Page { entries, earlier: true },
            // Rien de donné, ou un élément qui n'est plus là : la page repart de la fin.
            None => self.store.page(course, None, FIRST_PAGE)?,
        };
        let room = rooms.enter(course);
        let opened = Live::Opened { page, follows, turn: room.turn.clone() };
        Ok(Some(Seat { opened, next: room.pages.subscribe() }))
    }

    pub fn is_answering(&self, course: &str) -> bool {
        self.rooms().open.get(course).is_some_and(|room| room.turn.is_some())
    }

    // Les tours.

    /// Crée un parcours, que le tuteur ouvre aussitôt. L'un ne va pas sans l'autre : refusé, il n'en reste rien.
    pub fn create(self: &Arc<Self>, person: i64, course: &str, draft: &Draft) -> Result<(), Denied> {
        let mut rooms = self.rooms();
        rooms.available(person, course)?;
        self.store.create_course(person, course, draft, clock::now())?;
        self.begin(&mut rooms, person, course, Ask::Opening)
    }

    /// Donne un message au tuteur. Le même, reçu deux fois sous la même clé, n'est donné qu'une.
    pub fn say(self: &Arc<Self>, person: i64, course: &str, text: &str, key: &str) -> Result<(), Denied> {
        let mut rooms = self.rooms();
        if self.store.has_said(course, key)? {
            return Ok(());
        }
        rooms.available(person, course)?;
        self.drop_failure(&mut rooms, course)?;
        let entry = self.store.say(course, text, key, clock::now())?;
        rooms.enter(course).tell(Live::Entry { entry });
        self.begin(&mut rooms, person, course, Ask::Answer(self.store.unanswered(course)?))
    }

    /// Relance une réponse qui a échoué.
    pub fn retry(self: &Arc<Self>, person: i64, course: &str) -> Result<(), Denied> {
        let mut rooms = self.rooms();
        rooms.available(person, course)?;
        let failed = self.drop_failure(&mut rooms, course)?;
        let unanswered = self.store.unanswered(course)?;
        let ask = if !unanswered.is_empty() {
            Ask::Answer(unanswered)
        } else if failed {
            self.resume(course)?
        } else {
            return Err(Denied::Nothing);
        };
        self.begin(&mut rooms, person, course, ask)
    }

    /// Reprend une réponse coupée, d'après ce que la personne en a lu depuis son dernier message. Rien : elle est toute à faire.
    fn resume(&self, course: &str) -> store::Result<Ask> {
        let forgotten = self.store.lesson(course)?.map_or(0, |lesson| lesson.forgotten);
        let entries = self.store.page(course, None, REMEMBERED)?.entries;
        let since =
            entries.iter().rposition(|entry| matches!(entry.content, Content::Learner { .. })).map_or(0, |at| at + 1);
        let read =
            entries[since..].iter().filter(|entry| entry.id > forgotten).filter_map(|entry| match &entry.content {
                Content::Tutor { text } => Some(text.clone()),
                Content::Learned { title, .. } => Some(format!("(« {title} » est enregistrée.)")),
                _ => None,
            });
        let read = read.collect::<Vec<_>>().join("\n\n");
        Ok(if read.is_empty() { Ask::Opening } else { Ask::Resume(read) })
    }

    /// Retire de la discussion une réponse échouée que la suite remplace.
    fn drop_failure(&self, rooms: &mut Rooms, course: &str) -> store::Result<bool> {
        let failed = self.store.drop_failure(course)?;
        if let Some(entry) = failed {
            rooms.enter(course).tell(Live::Dropped { entry });
        }
        Ok(failed.is_some())
    }

    /// Le tour vit dans sa propre tâche : il va au bout même si toutes les pages se ferment, ou si le parcours est supprimé.
    fn begin(self: &Arc<Self>, rooms: &mut Rooms, person: i64, course: &str, ask: Ask) -> Result<(), Denied> {
        self.store.set_answering(course, true)?;
        *rooms.learners.entry(person).or_default() += 1;
        let room = rooms.enter(course);
        let turn = Turn { since: clock::now(), text: String::new() };
        room.turn = Some(turn.clone());
        room.tell(Live::Turn { turn: Some(turn) });
        let (classroom, course) = (self.clone(), course.to_string());
        tokio::spawn(async move {
            let lesson = tokio::spawn({
                let (classroom, course) = (classroom.clone(), course.clone());
                async move { classroom.teach(&course, &ask).await }
            });
            // Une panique dans un tour ne doit pas laisser le parcours « en train de répondre » pour toujours.
            let outcome =
                lesson.await.unwrap_or_else(|e| Err(Failure::broken(format!("le programme a paniqué : {e}"))));
            classroom.finish(person, &course, outcome);
        });
        Ok(())
    }

    async fn teach(&self, course: &str, ask: &Ask) -> Result<(), Failure> {
        // Un résumé en cours d'abord : on ne reprend pas une session que Claude Code est en train de réécrire.
        let session = self.session(course);
        let _session = session.lock().await;
        let _seat = self.seats.acquire().await.map_err(|e| Failure::broken(e.to_string()))?;
        let Some(lesson) = self.store.lesson(course).map_err(broken)? else { return Ok(()) };
        let system = prompts::system(&lesson);
        let pass = Pass::issue(&self.passes, course);

        let mut known = lesson.session.clone();
        loop {
            let (text, told) = self.compose(&lesson, ask, known.is_none()).map_err(broken)?;
            let name = known.clone().unwrap_or_else(id::uuid);
            let session = if known.is_some() {
                Session::Resume(&name)
            } else if self.store.open_session(course, &name).map_err(broken)? {
                Session::New(&name)
            } else {
                return Ok(()); // le parcours vient d'être supprimé
            };
            let launch = Launch { system: &system, session, pass: &pass.secret };
            let mut spoke = false;
            let Outcome { end, dollars, context } = self
                .tutor
                .answer(&launch, &text, |event| {
                    spoke |= matches!(event, Event::Message(_));
                    self.hear(course, event);
                })
                .await;
            self.settle(&lesson, Expense::Lesson(dollars), context);
            if spoke || end == End::Finished {
                self.store.set_told(course, told, lesson.note.as_deref()).map_err(broken)?;
            }
            match end {
                End::Finished if spoke => return Ok(()),
                End::Finished => return Err(Failure::broken("le tuteur a fini son tour sans rien écrire")),
                End::Failed(failure) => {
                    if failure.cause == Cause::Refused {
                        // La reprendre donnerait le même refus : la prochaine réponse partira d'une session neuve, sans rien
                        // de ce que celle-ci contenait.
                        self.store.leave_session(course).map_err(broken)?;
                        self.tutor.forget(&name);
                    }
                    return Err(failure);
                }
                End::SessionLost if known.is_some() => {
                    tracing::warn!("la session du parcours {course} n'existe plus : une autre prend la suite");
                    known = None;
                }
                End::SessionLost => return Err(Failure::broken("une session neuve ne s'ouvre pas")),
            }
        }
    }

    /// Le message tel que le tuteur le reçoit, et la dernière notion d'ailleurs qu'il connaîtra ensuite.
    fn compose(&self, lesson: &Lesson, ask: &Ask, fresh: bool) -> store::Result<(String, i64)> {
        let (course, note) = (&lesson.course, lesson.note.as_deref());
        let (news, told) = self.store.learned_elsewhere(course, if fresh { 0 } else { lesson.told })?;
        let here = if fresh { self.store.notions_of(course)? } else { Vec::new() };
        if !fresh || (*ask == Ask::Opening && here.is_empty()) {
            return Ok((prompts::message(ask, &news, note), told));
        }
        let mut recent = self.store.page(course, None, REMEMBERED)?.entries;
        // Ce à quoi il répond vient à part, à la fin.
        while matches!(recent.last(), Some(Entry { content: Content::Learner { .. }, .. })) {
            recent.pop();
        }
        recent.retain(|entry| entry.id > lesson.forgotten);
        Ok((prompts::recovery(ask, &here, &news, &recent, note), told))
    }

    fn hear(&self, course: &str, event: Event) {
        if let Event::Account(usage) = event {
            *locked(&self.account) = Some(usage);
            return;
        }
        let mut rooms = self.rooms();
        // Sans pièce, le parcours a été supprimé : le tour finit sans personne.
        let Some(room) = rooms.open.get_mut(course) else { return };
        match event {
            Event::Begin => room.clear_preview(),
            Event::Text(text) => {
                let declared = room.speech.hear(&text);
                if let Some(turn) = &mut room.turn {
                    turn.text.push_str(&text);
                }
                room.tell(Live::Text { text });
                self.record(room, course, declared);
            }
            Event::Message(whole) => {
                let declared = room.speech.end(&whole);
                if let Some(turn) = &mut room.turn {
                    turn.text.clear();
                }
                self.add(room, course, Content::Tutor { text: whole });
                self.record(room, course, declared);
            }
            Event::Done => {
                if let Some((notion, kept)) = room.kept.pop_front() {
                    self.show(room, course, notion, kept);
                }
            }
            Event::Account(_) => {}
        }
    }

    /// Enregistre les notions que le tuteur déclare apprises dans son message, avec ce qu'il en a écrit.
    fn record(&self, room: &mut Room, course: &str, declared: Vec<String>) {
        for title in declared {
            match self.declare(course, &title) {
                Ok(Some(notion)) => room.tell(Live::Notion { notion }),
                Ok(None) => {}
                Err(e) => room.spoiled = Some(e),
            }
        }
    }

    /// Il ne lit pas la réponse : si la fiche ne peut pas se faire, il l'apprendra avec le prochain message.
    fn declare(&self, course: &str, title: &str) -> store::Result<Option<Notion>> {
        let taught = self.store.taught(course, REREAD)?;
        let messages: Vec<&str> = taught.iter().rev().map(String::as_str).collect();
        match cards::explanation(&messages, title) {
            // Déjà enregistrée : il l'a déclarée deux fois, et il n'y a rien à dire.
            Some(explanation) => Ok(self.store.learn(course, title, &explanation, clock::now())?.ok()),
            None if self.store.has_notion(course, title)? => Ok(None),
            None => self.store.leave_note(course, &prompts::unexplained(title)).map(|()| None),
        }
    }

    /// Montre une notion enregistrée ou corrigée par un outil.
    fn show(&self, room: &mut Room, course: &str, notion: Notion, kept: Kept) {
        let (id, title) = (notion.id, notion.title.clone());
        room.tell(Live::Notion { notion });
        let content = match kept {
            Kept::New => Content::Learned { notion: id, title },
            Kept::Corrected => Content::Corrected { notion: id, title },
        };
        self.add(room, course, content);
    }

    fn add(&self, room: &mut Room, course: &str, content: Content) {
        match self.store.add_entry(course, content, clock::now()) {
            Ok(entry) => room.tell(Live::Entry { entry }),
            Err(e) => room.spoiled = Some(e),
        }
    }

    fn finish(&self, person: i64, course: &str, outcome: Result<(), Failure>) {
        let mut rooms = self.rooms();
        rooms.leave(person);
        if let Some(room) = rooms.open.get_mut(course) {
            while let Some((notion, kept)) = room.kept.pop_front() {
                self.show(room, course, notion, kept);
            }
            let spoiled = room.spoiled.take().map(broken);
            if let Some(failure) = outcome.err().or(spoiled) {
                self.fail(room, course, &failure);
            }
            room.speech = Speech::default();
            room.turn = None;
            room.tell(Live::Turn { turn: None });
            if let Err(e) = self.store.set_answering(course, false) {
                tracing::error!("parcours {course} : {e}");
            }
        }
        drop(rooms);
        self.quieter.notify_waiters();
    }

    /// Dit à la personne que la réponse n'est pas venue, et au propriétaire pourquoi.
    fn fail(&self, room: &mut Room, course: &str, failure: &Failure) {
        let now = clock::now();
        self.report(course, &failure.detail, now);
        self.add(room, course, said(failure, now));
        if let Some(e) = room.spoiled.take() {
            // La page proposera quand même de réessayer : le dernier message est resté sans réponse.
            tracing::error!("parcours {course} : l'échec ne s'écrit pas non plus : {e}");
        }
    }

    fn report(&self, course: &str, detail: &str, now: Instant) {
        tracing::warn!("parcours {course} : {detail}");
        let noted = self.store.lesson(course).and_then(|lesson| match lesson {
            Some(lesson) => self.store.note_incident(lesson.person, Trouble::Tutor, detail, now),
            None => Ok(()),
        });
        if let Err(e) = noted {
            tracing::error!("un incident n'a pas pu être noté : {e}");
        }
    }

    fn settle(&self, lesson: &Lesson, expense: Expense, context: Option<u64>) {
        let now = clock::now();
        let spent = match expense {
            Expense::Lesson(0.0) | Expense::Summary(0.0) => Ok(()),
            _ => self.store.spend(lesson.person, expense, &clock::month(now), now),
        };
        let sized = context.map_or(Ok(()), |tokens| self.store.set_context(&lesson.course, tokens));
        if let Err(e) = spent.and(sized) {
            tracing::error!("parcours {} : les comptes du tour sont perdus : {e}", lesson.course);
        }
    }

    // Les outils du tuteur.

    /// Le parcours qu'ouvre un jeton, tant que son tour dure.
    pub fn taught_with(&self, pass: &str) -> Option<String> {
        locked(&self.passes).get(pass).cloned()
    }

    pub fn learn(&self, course: &str, title: &str, explanation: &str) -> store::Result<Result<Notion, Refused>> {
        let mut rooms = self.rooms();
        let learned = self.store.learn(course, title, explanation, clock::now())?;
        Self::keep(&mut rooms, course, &learned, Kept::New);
        Ok(learned)
    }

    pub fn correct(
        &self,
        course: &str,
        rank: u32,
        title: Option<&str>,
        explanation: &str,
    ) -> store::Result<Result<Notion, Refused>> {
        let mut rooms = self.rooms();
        let corrected = self.store.correct(course, rank, title, explanation, clock::now())?;
        Self::keep(&mut rooms, course, &corrected, Kept::Corrected);
        Ok(corrected)
    }

    fn keep(rooms: &mut Rooms, course: &str, notion: &Result<Notion, Refused>, kept: Kept) {
        if let (Ok(notion), Some(room)) = (notion, rooms.open.get_mut(course)) {
            room.kept.push_back((notion.clone(), kept));
        }
    }

    // Le repos.

    fn session(&self, course: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.rooms().enter(course).session.clone()
    }

    /// Fait résumer les grosses sessions laissées au repos, tant que Claude les a en cache. Ne finit jamais.
    pub async fn rest(self: Arc<Self>) {
        let every = (self.rest.after / 10).clamp(Duration::from_millis(20), Duration::from_secs(60));
        loop {
            tokio::time::sleep(every).await;
            for course in self.at_rest() {
                self.summarize(&course).await;
            }
        }
    }

    fn at_rest(&self) -> Vec<String> {
        let now = clock::now();
        let ago = |time: Duration| now - i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        let courses = self.store.at_rest(ago(CACHED), ago(self.rest.after), self.rest.above);
        courses.unwrap_or_else(|e| {
            tracing::error!("les parcours au repos ne se lisent pas : {e}");
            Vec::new()
        })
    }

    async fn summarize(&self, course: &str) {
        let session = self.session(course);
        // Un tour a repris entre-temps, ou la liste a vieilli pendant le résumé d'avant : il n'est plus au repos.
        let Ok(_session) = session.try_lock() else { return };
        if self.rooms().closing || !self.at_rest().iter().any(|resting| resting == course) {
            return;
        }
        // Noté d'abord : un résumé qui échoue ne se retente pas toutes les minutes.
        if self.store.set_rested(course, clock::now()).is_err() {
            return;
        }
        let Ok(Some(lesson)) = self.store.lesson(course) else { return };
        let Some(name) = &lesson.session else { return };
        let (system, pass) = (prompts::system(&lesson), Pass::issue(&self.passes, course));
        let launch = Launch { system: &system, session: Session::Resume(name), pass: &pass.secret };
        let Outcome { end, dollars, context } = self.tutor.summarize(&launch).await;
        self.settle(&lesson, Expense::Summary(dollars), context);
        match end {
            End::Finished => tracing::info!("parcours {course} : session résumée, {context:?} jetons"),
            // Le prochain message ouvrira une session neuve : rien n'est cassé.
            End::SessionLost => {}
            End::Failed(failure) => self.report(course, &format!("résumé : {}", failure.detail), clock::now()),
        }
    }

    // La fin.

    /// Supprime un parcours : ses pages se débranchent, sa session s'efface. Une réponse ou un résumé en cours va à son terme sans
    /// personne, pour que ce qu'il coûte soit compté ; la session attend cette fin pour disparaître. Rend les voix à effacer, ou
    /// `None` s'il n'est pas à cette personne.
    pub fn remove(self: &Arc<Self>, person: i64, course: &str) -> store::Result<Option<Vec<String>>> {
        // Sous le même verrou que tout ce qui s'y ajoute : personne n'y écrit, ni ne s'y branche, pendant qu'il disparaît.
        let mut rooms = self.rooms();
        let Some(Removed { session, recordings }) = self.store.remove_course(person, course)? else { return Ok(None) };
        let room = rooms.open.remove(course);
        if let Some(session) = session {
            self.erase(&mut rooms, session, room);
        }
        Ok(Some(recordings))
    }

    /// Efface la session d'un parcours supprimé, une fois que plus rien ne s'en sert.
    fn erase(self: &Arc<Self>, rooms: &mut Rooms, session: String, room: Option<Room>) {
        let Some(Room { session: held, .. }) = room else { return self.tutor.forget(&session) };
        rooms.erasing += 1;
        let classroom = self.clone();
        tokio::spawn(async move {
            drop(held.lock().await);
            classroom.tutor.forget(&session);
            classroom.rooms().erasing -= 1;
            classroom.quieter.notify_waiters();
        });
    }

    /// N'accepte plus de tour, et attend la fin de ceux qui courent.
    pub async fn wind_down(&self) {
        self.rooms().closing = true;
        loop {
            let quieter = self.quieter.notified();
            tokio::pin!(quieter);
            quieter.as_mut().enable();
            {
                let rooms = self.rooms();
                if rooms.learners.is_empty() && rooms.erasing == 0 {
                    return;
                }
            }
            quieter.await;
        }
    }
}

/// Le jeton d'un tour : il ne vaut plus rien dès que le tour finit, quelle que soit la façon.
struct Pass<'a> {
    passes: &'a Mutex<HashMap<String, String>>,
    secret: String,
}

impl<'a> Pass<'a> {
    fn issue(passes: &'a Mutex<HashMap<String, String>>, course: &str) -> Self {
        let secret = id::secret();
        locked(passes).insert(secret.clone(), course.to_string());
        Self { passes, secret }
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        locked(self.passes).remove(&self.secret);
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn broken(error: store::Error) -> Failure {
    Failure::broken(format!("la base : {error}"))
}

/// Ce qu'on dit à la personne d'un échec. L'heure du retour, quand on la sait, est à part : écrite dans la phrase, elle serait
/// fausse le lendemain.
fn said(failure: &Failure, now: Instant) -> Content {
    let (text, retry_at) = match failure.cause {
        Cause::AccountLimit(until) => (
            "Le tuteur a beaucoup travaillé : le compte Claude qui le fait parler a atteint sa limite.",
            until.filter(|until| *until > now),
        ),
        Cause::SignedOut => (
            "Le tuteur n'arrive plus à se connecter à Claude. Préviens la personne qui t'a donné accès au site : c'est à elle \
             d'y remédier.",
            None,
        ),
        Cause::Refused => ("Le tuteur ne peut pas répondre à ça. Dis-le autrement, ou parle-lui d'autre chose.", None),
        Cause::Broken => ("Le tuteur n'a pas réussi à répondre.", None),
    };
    Content::Failure { text: text.into(), retry_at }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_echec_se_dit_sans_jargon() {
        let now = clock::now();
        let hour = 3_600_000;
        let say = |cause| match said(&Failure { cause, detail: "HTTP 429 rate_limit_error".into() }, now) {
            Content::Failure { text, retry_at } => (text, retry_at),
            other => panic!("{other:?}"),
        };
        for cause in [Cause::AccountLimit(None), Cause::SignedOut, Cause::Refused, Cause::Broken] {
            let (text, retry_at) = say(cause);
            assert!(!text.contains("429") && !text.contains("jeton"), "{text}");
            assert_eq!(retry_at, None);
        }
        assert_eq!(say(Cause::AccountLimit(Some(now + hour))).1, Some(now + hour));
        assert_eq!(say(Cause::AccountLimit(Some(now - 1))).1, None, "une heure passée ne se promet pas");
    }

    #[test]
    fn un_jeton_ne_survit_pas_a_son_tour() {
        let passes = Mutex::default();
        let pass = Pass::issue(&passes, "c");
        assert_eq!(locked(&passes).get(&pass.secret).map(String::as_str), Some("c"));
        drop(pass);
        assert!(locked(&passes).is_empty());
    }
}
