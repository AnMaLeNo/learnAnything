-- Les instants sont en millisecondes depuis 1970, les mois s'écrivent 2026-12.

CREATE TABLE people (
    id              INTEGER PRIMARY KEY,
    email           TEXT NOT NULL UNIQUE,
    owner           INTEGER NOT NULL,
    arrived_at      INTEGER NOT NULL,
    seen_at         INTEGER NOT NULL,
    -- Ses limites par mois ; NULL : celles de tout le monde.
    tutor_limit     REAL,
    dictation_limit REAL
) STRICT;

-- Les limites de tout le monde : une seule ligne.
CREATE TABLE limits (
    id        INTEGER PRIMARY KEY CHECK (id = 1),
    tutor     REAL NOT NULL, -- des dollars
    dictation REAL NOT NULL  -- des minutes
) STRICT;
INSERT INTO limits VALUES (1, 5, 60);

CREATE TABLE courses (
    id         TEXT PRIMARY KEY,
    person     INTEGER NOT NULL REFERENCES people (id),
    name       TEXT NOT NULL,
    goal       TEXT NOT NULL,
    start      TEXT, -- NULL : le tuteur choisit
    language   TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    active_at  INTEGER NOT NULL, -- le dernier message, d'elle ou du tuteur
    -- La session du tuteur chez Claude Code : son nom, sa taille en jetons, la dernière fois qu'on a voulu la résumer.
    session    TEXT,
    context    INTEGER NOT NULL DEFAULT 0,
    rested_at  INTEGER NOT NULL DEFAULT 0,
    -- Claude a refusé une session qui contenait la discussion jusqu'à cet élément : elle ne lui est plus redonnée.
    forgotten  INTEGER NOT NULL DEFAULT 0,
    -- La dernière notion d'un autre parcours dont le tuteur a entendu parler.
    told       INTEGER NOT NULL DEFAULT 0,
    -- Ce que l'appli a à lui dire avec le prochain message.
    note       TEXT,
    -- Il est en train de répondre. Encore vrai au démarrage : la réponse a été emportée avec le programme.
    answering  INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX courses_of ON courses (person);

CREATE TABLE notions (
    id           INTEGER PRIMARY KEY AUTOINCREMENT, -- jamais repris : `told` s'y repère
    course       TEXT NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    rank         INTEGER NOT NULL,
    title        TEXT NOT NULL,
    explanation  TEXT NOT NULL,
    learned_at   INTEGER NOT NULL,
    corrected_at INTEGER,
    UNIQUE (course, rank)
) STRICT;

-- La discussion.
CREATE TABLE entries (
    id       INTEGER PRIMARY KEY AUTOINCREMENT, -- jamais repris : une page demande la suite d'un élément
    course   TEXT NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    at       INTEGER NOT NULL,
    kind     TEXT NOT NULL CHECK (kind IN ('learner', 'tutor', 'learned', 'corrected', 'failure')),
    text     TEXT,
    notion   INTEGER REFERENCES notions (id) ON DELETE CASCADE, -- pour learned et corrected
    key      TEXT,    -- pour learner : la clé choisie par la page
    retry_at INTEGER, -- pour failure
    UNIQUE (course, key)
) STRICT;
CREATE INDEX entries_of ON entries (course, id);
-- Sans lui, supprimer un parcours relirait toute la discussion pour chacune de ses notions.
CREATE INDEX entries_about ON entries (notion) WHERE notion IS NOT NULL;

-- Ce que chacun a dépensé. Ne tient pas au parcours : le supprimer ne rend rien.
CREATE TABLE expenses (
    id      INTEGER PRIMARY KEY,
    person  INTEGER NOT NULL REFERENCES people (id),
    at      INTEGER NOT NULL,
    month   TEXT NOT NULL,
    what    TEXT NOT NULL CHECK (what IN ('lesson', 'summary', 'dictation')),
    dollars REAL NOT NULL DEFAULT 0,
    seconds REAL NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX expenses_of ON expenses (month, person);

-- Chaque dictée : de quoi enquêter sur une transcription bizarre, et comparer d'autres modèles.
CREATE TABLE dictations (
    id        INTEGER PRIMARY KEY,
    course    TEXT NOT NULL REFERENCES courses (id) ON DELETE CASCADE,
    at        INTEGER NOT NULL,
    recording TEXT NOT NULL,    -- le fichier, sous dictees/
    mime      TEXT NOT NULL,
    bytes     INTEGER NOT NULL,
    measured  REAL,             -- la durée d'après la page, en secondes
    heard     REAL,             -- la durée d'après Gemini, en secondes
    waited    REAL,             -- l'attente de sa réponse, en secondes ; NULL : elle n'est jamais venue
    request   TEXT NOT NULL,    -- ce qui lui a été demandé, sans la voix (JSON)
    response  TEXT,             -- sa réponse entière (JSON)
    text      TEXT,
    invented  INTEGER NOT NULL DEFAULT 0, -- un texte trop long pour ce qui a été écouté : la personne n'a rien reçu
    error     TEXT
) STRICT;
CREATE INDEX dictations_at ON dictations (at);

-- Ce qui n'a pas marché, pour le propriétaire.
CREATE TABLE incidents (
    id     INTEGER PRIMARY KEY,
    person INTEGER NOT NULL REFERENCES people (id),
    at     INTEGER NOT NULL,
    what   TEXT NOT NULL CHECK (what IN ('tutor', 'dictation')),
    detail TEXT NOT NULL
) STRICT;
CREATE INDEX incidents_at ON incidents (at);
