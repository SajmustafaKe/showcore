//! SQLite-backed content library: Bible translations and songs (media later).
//! Also resolves what is on screen into a drawable `Frame`.

use roxmltree::{Document, Node};
mod bundle;
mod songfile;
pub use bundle::Exported;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use showcore_model::{
    Book, DeckSlide, Lang, MAX_VERSES_PER_SLIDE, PassageRef, Service, ServiceItem, VerseRange,
    song::Song,
    theme::{Background, Theme},
    validate_slides,
};
use showcore_protocol::{
    Backdrop, Frame, FrameBlock, FrameLine, FrameMedia, LiveState, Look, OnScreen, Run,
};
use std::{fmt, path::Path};

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    /// The file is not a valid Bible XML, or contradicts the canon.
    Import(String),
    /// Caller-supplied data that cannot be stored (e.g. a song without a title).
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(e) => write!(f, "database error: {e}"),
            Self::Import(m) => write!(f, "import error: {m}"),
            Self::Invalid(m) => write!(f, "invalid input: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verse {
    pub chapter: u16,
    pub number: u16,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ServiceEntry {
    pub id: i64,
    pub name: String,
    pub items: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ThemeEntry {
    pub id: i64,
    pub theme: Theme,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SongSummary {
    pub id: i64,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShowSummary {
    pub id: i64,
    pub title: String,
    pub slides: usize,
}

/// A song found by words in its title or lyrics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SongHit {
    pub id: i64,
    pub title: String,
    /// The first lyric line that has one of the words; empty when only the title matches.
    pub snippet: String,
}

/// A verse found by words in its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VerseHit {
    pub passage: PassageRef,
    pub label: String,
    pub text: String,
}

/// One cell of the slide strip.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SlideSummary {
    /// Verse number, or the song section's name (possibly empty).
    pub label: String,
    pub text: String,
    /// The song translation's slide at the same position; empty when there is none.
    pub second: String,
}

/// A frame plus what the operator needs to know about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub frame: Frame,
    /// Slides in the live item (at least 1).
    pub slide_count: usize,
    /// A passage or song was requested but no text was found for it. The frame is still sendable:
    /// the audience sees the title or reference only, the operator sees the warning.
    pub missing_text: bool,
}

/// Append-only: each entry upgrades `PRAGMA user_version` by one.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE translation (
        id   INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE
    );
    CREATE TABLE verse (
        translation_id INTEGER NOT NULL REFERENCES translation(id) ON DELETE CASCADE,
        book           INTEGER NOT NULL,
        chapter        INTEGER NOT NULL,
        verse          INTEGER NOT NULL,
        text           TEXT NOT NULL,
        PRIMARY KEY (translation_id, book, chapter, verse)
    ) WITHOUT ROWID;
",
    "
    CREATE TABLE song (
        id     INTEGER PRIMARY KEY,
        title  TEXT NOT NULL,
        lyrics TEXT NOT NULL
    );
",
    "
    CREATE TABLE current_service (
        id   INTEGER PRIMARY KEY CHECK (id = 1),
        json TEXT NOT NULL
    );
",
    "
    CREATE TABLE theme (
        id   INTEGER PRIMARY KEY,
        json TEXT NOT NULL
    );
    CREATE TABLE setting (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
",
    "
    CREATE TABLE service (
        id   INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE COLLATE NOCASE,
        json TEXT NOT NULL
    );
    INSERT INTO service (name, json)
        SELECT COALESCE(NULLIF(trim(json_extract(json, '$.name')), ''), 'Service'), json
        FROM current_service WHERE json_valid(json);
    INSERT INTO setting (key, value)
        SELECT 'current_service', CAST(id AS TEXT) FROM service LIMIT 1;
    DROP TABLE current_service;
",
    // Substring index for word search: trigram matching is case-insensitive and finds words inside words.
    "
    CREATE VIRTUAL TABLE verse_fts USING fts5(
        text, translation_id UNINDEXED, book UNINDEXED, chapter UNINDEXED, verse UNINDEXED,
        tokenize = 'trigram'
    );
    INSERT INTO verse_fts (text, translation_id, book, chapter, verse)
        SELECT text, translation_id, book, chapter, verse FROM verse;
",
    "ALTER TABLE song ADD COLUMN translation TEXT NOT NULL DEFAULT '';",
    // Slide shows made in the editor, reusable across services.
    "
    CREATE TABLE show (
        id    INTEGER PRIMARY KEY,
        title TEXT NOT NULL,
        json  TEXT NOT NULL
    );
",
    "ALTER TABLE song ADD COLUMN text_size INTEGER NOT NULL DEFAULT 100;",
];

/// The theme every library has; it can be edited but not deleted.
const DEFAULT_THEME: i64 = 1;

pub struct Library {
    conn: Connection,
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as u32 + 1)?;
            tx.commit()?;
        }
        let default = serde_json::to_string(&Theme::default()).expect("a theme is always JSON");
        conn.execute(
            "INSERT OR IGNORE INTO theme (id, json) VALUES (?1, ?2)",
            params![DEFAULT_THEME, default],
        )?;
        Ok(Self { conn })
    }

    /// Installed translations, by name.
    pub fn translations(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT name FROM translation ORDER BY name")?;
        Ok(stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?)
    }

    /// The translation passages are read from: the chosen one while it is installed, else KJV.
    pub fn translation(&self) -> Result<String> {
        match self.setting("translation")? {
            Some(name) if self.has_translation(&name)? => Ok(name),
            _ => Ok("KJV".into()),
        }
    }

    pub fn set_translation(&self, name: &str) -> Result<()> {
        if !self.has_translation(name)? {
            return Err(Error::Invalid(format!("no translation named {name}")));
        }
        self.set_setting("translation", name)
    }

    pub fn has_translation(&self, name: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM translation WHERE name = ?1)",
            [name],
            |r| r.get(0),
        )?)
    }

    /// Imports `<bible><b n="Genesis"><c n="1"><v n="1">text</v>…` XML (also Zefania `<XMLBIBLE><BIBLEBOOK
    /// bnumber=…><CHAPTER cnumber=…><VERS vnumber=…>` and `<bible><book number=…>` files, so a Bible the church
    /// owns can be brought in), replacing any translation of the same name. All-or-nothing; returns the number of verses stored.
    // shortcut: UTF-8 input only (callers read the file as a string); add charset decoding for Latin-1 files when one turns up.
    pub fn import_bible_xml(&mut self, translation: &str, xml: &str) -> Result<usize> {
        let doc = Document::parse(xml).map_err(|e| Error::Import(e.to_string()))?;
        let root = doc.root_element();
        if !["bible", "XMLBIBLE"].iter().any(|t| root.has_tag_name(*t)) {
            return Err(Error::Import(format!(
                "root element is <{}>, expected <bible>",
                root.tag_name().name()
            )));
        }

        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM verse_fts WHERE translation_id IN (SELECT id FROM translation WHERE name = ?1)",
            [translation],
        )?;
        tx.execute("DELETE FROM translation WHERE name = ?1", [translation])?;
        tx.execute("INSERT INTO translation (name) VALUES (?1)", [translation])?;
        let translation_id = tx.last_insert_rowid();

        let mut count = 0;
        {
            let mut insert = tx.prepare(
                "INSERT INTO verse (translation_id, book, chapter, verse, text) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            let mut index = tx.prepare(
                "INSERT INTO verse_fts (text, translation_id, book, chapter, verse) VALUES (?5, ?1, ?2, ?3, ?4)",
            )?;
            for (book, chapter, verse, text) in bible_verses(root)? {
                let row = params![translation_id, book.number(), chapter, verse, text];
                insert.execute(row)?;
                index.execute(row)?;
                count += 1;
            }
        }
        if count == 0 {
            return Err(Error::Import("file contains no verses".into()));
        }
        tx.commit()?;
        Ok(count)
    }

    /// Verses of `passage` in order; the whole chapter when `passage.verses` is `None`.
    /// Empty if the translation or verses are not installed.
    pub fn verses(&self, translation: &str, passage: &PassageRef) -> Result<Vec<Verse>> {
        let ((c0, v0), (c1, v1)) = bounds(passage);
        let mut stmt = self.conn.prepare_cached(
            "SELECT v.chapter, v.verse, v.text FROM verse v JOIN translation t ON t.id = v.translation_id
             WHERE t.name = ?1 AND v.book = ?2 AND (v.chapter, v.verse) >= (?3, ?4) AND (v.chapter, v.verse) <= (?5, ?6)
             ORDER BY v.chapter, v.verse",
        )?;
        let rows = stmt.query_map(
            params![translation, passage.book.number(), c0, v0, c1, v1],
            |r| {
                Ok(Verse {
                    chapter: r.get(0)?,
                    number: r.get(1)?,
                    text: r.get(2)?,
                })
            },
        )?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stores a song and returns its id. The lyrics must produce at least one slide.
    pub fn add_song(&self, title: &str, lyrics: &str) -> Result<i64> {
        let title = validate_song(title, lyrics)?;
        self.conn.execute(
            "INSERT INTO song (title, lyrics) VALUES (?1, ?2)",
            [title, lyrics],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The song with this title (case-insensitive) and exactly these lyrics, if the library has one.
    pub fn find_song(&self, title: &str, lyrics: &str) -> Result<Option<i64>> {
        let title = title.trim().to_lowercase();
        for known in self
            .songs()?
            .iter()
            .filter(|k| k.title.to_lowercase() == title)
        {
            if self.song(known.id)?.is_some_and(|s| s.lyrics == lyrics) {
                return Ok(Some(known.id));
            }
        }
        Ok(None)
    }

    /// Replaces a song's title and lyrics, with the same checks as `add_song`.
    pub fn update_song(&self, id: i64, title: &str, lyrics: &str) -> Result<()> {
        let title = validate_song(title, lyrics)?;
        let changed = self.conn.execute(
            "UPDATE song SET title = ?2, lyrics = ?3 WHERE id = ?1",
            params![id, title, lyrics],
        )?;
        if changed == 0 {
            return Err(Error::Invalid(format!("no song with id {id}")));
        }
        Ok(())
    }

    /// Sets a song's own text size (40-100, percent of the largest that fits).
    pub fn set_song_text_size(&self, id: i64, size: u8) -> Result<()> {
        if !(40..=100).contains(&size) {
            return Err(Error::Invalid(
                "text size must be between 40 and 100".into(),
            ));
        }
        if self.conn.execute(
            "UPDATE song SET text_size = ?2 WHERE id = ?1",
            params![id, size],
        )? == 0
        {
            return Err(Error::Invalid(format!("no song with id {id}")));
        }
        Ok(())
    }

    /// Sets (or clears, with empty text) the second-language lyrics shown under a song's slides.
    pub fn set_song_translation(&self, id: i64, translation: &str) -> Result<()> {
        if self.conn.execute(
            "UPDATE song SET translation = ?2 WHERE id = ?1",
            params![id, translation.trim()],
        )? == 0
        {
            return Err(Error::Invalid(format!("no song with id {id}")));
        }
        Ok(())
    }

    /// Deleting a missing song is not an error. Service items that point at it stay and show as missing text.
    /// Saved slide shows, by title.
    pub fn shows(&self) -> Result<Vec<ShowSummary>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, title, json FROM show ORDER BY title COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| {
            let json: String = r.get(2)?;
            Ok(ShowSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                slides: serde_json::from_str::<Vec<DeckSlide>>(&json).map_or(0, |v| v.len()),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn show(&self, id: i64) -> Result<Option<(String, Vec<DeckSlide>)>> {
        let row: Option<(String, String)> = self
            .conn
            .query_row("SELECT title, json FROM show WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        row.map(|(title, json)| {
            let slides = serde_json::from_str(&json)
                .map_err(|e| Error::Invalid(format!("saved show is damaged: {e}")))?;
            Ok((title, slides))
        })
        .transpose()
    }

    /// Saves a show over `id`, or as a new one. Returns its id.
    pub fn save_show(&self, id: Option<i64>, title: &str, slides: &[DeckSlide]) -> Result<i64> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Invalid("a show needs a title".into()));
        }
        validate_slides(slides).map_err(Error::Invalid)?;
        let json = serde_json::to_string(slides)
            .map_err(|e| Error::Invalid(format!("cannot save show: {e}")))?;
        match id {
            Some(id) => {
                let n = self.conn.execute(
                    "UPDATE show SET title = ?2, json = ?3 WHERE id = ?1",
                    params![id, title, json],
                )?;
                if n == 0 {
                    return Err(Error::Invalid("that show no longer exists".into()));
                }
                Ok(id)
            }
            None => {
                self.conn.execute(
                    "INSERT INTO show (title, json) VALUES (?1, ?2)",
                    params![title, json],
                )?;
                Ok(self.conn.last_insert_rowid())
            }
        }
    }

    pub fn delete_show(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM show WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn delete_song(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM song WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Saves `service` over the current service (what is live is not saved). Its name is the
    /// service's name, so renaming it renames the saved one.
    pub fn save_service(&self, service: &Service) -> Result<()> {
        let id = self
            .current_service_id()?
            .ok_or_else(|| Error::Invalid("no service is open".into()))?;
        let name = self.free_service_name(&service.name, Some(id))?;
        let service = Service {
            name: name.clone(),
            ..service.clone()
        };
        self.conn.execute(
            "UPDATE service SET name = ?2, json = ?3 WHERE id = ?1",
            params![id, name, service_json(&service)?],
        )?;
        Ok(())
    }

    /// The current service, if one exists; its name is the saved name.
    pub fn load_service(&self) -> Result<Option<Service>> {
        self.current_service_id()?
            .map(|id| self.read_service(id))
            .transpose()
    }

    pub fn services(&self) -> Result<Vec<ServiceEntry>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, name, json FROM service ORDER BY name")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (id, name, json) = row?;
            // An unreadable service still lists (0 items) so it can be deleted.
            let items = parse_service(&json).map_or(0, |s| s.items.len());
            Ok(ServiceEntry { id, name, items })
        })
        .collect()
    }

    pub fn current_service_id(&self) -> Result<Option<i64>> {
        let Some(id) = self
            .setting("current_service")?
            .and_then(|v| v.parse::<i64>().ok())
        else {
            return Ok(None);
        };
        let exists = self
            .conn
            .query_row("SELECT 1 FROM service WHERE id = ?1", [id], |_| Ok(()))
            .optional()?;
        Ok(exists.map(|()| id))
    }

    /// Creates a service holding `items`, makes it the current one and returns it.
    pub fn create_service(&self, name: &str, items: Vec<ServiceItem>) -> Result<Service> {
        let service = Service {
            name: self.free_service_name(name, None)?,
            items,
        };
        self.conn.execute(
            "INSERT INTO service (name, json) VALUES (?1, ?2)",
            params![service.name, service_json(&service)?],
        )?;
        self.set_setting(
            "current_service",
            &self.conn.last_insert_rowid().to_string(),
        )?;
        Ok(service)
    }

    /// Makes service `id` the current one and returns it.
    pub fn open_service(&self, id: i64) -> Result<Service> {
        let service = self.read_service(id)?;
        self.set_setting("current_service", &id.to_string())?;
        Ok(service)
    }

    /// The open service cannot be deleted: something always has to be current.
    pub fn delete_service(&self, id: i64) -> Result<()> {
        if self.current_service_id()? == Some(id) {
            return Err(Error::Invalid(
                "open another service before deleting this one".into(),
            ));
        }
        self.conn
            .execute("DELETE FROM service WHERE id = ?1", [id])?;
        Ok(())
    }

    /// `base`, or `base 2`, `base 3`... when taken; for services made without asking the user.
    pub fn unused_service_name(&self, base: &str) -> Result<String> {
        (1..)
            .map(|n| {
                if n == 1 {
                    base.to_string()
                } else {
                    format!("{base} {n}")
                }
            })
            .find_map(|name| self.free_service_name(&name, None).ok())
            .ok_or_else(|| Error::Invalid("no free service name".into()))
    }

    /// The trimmed `name`, if it is not empty and no other service (than `except`) has it.
    pub fn free_service_name(&self, name: &str, except: Option<i64>) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::Invalid("a service needs a name".into()));
        }
        let taken = self
            .conn
            .query_row(
                "SELECT 1 FROM service WHERE name = ?1 AND id IS NOT ?2",
                params![name, except],
                |_| Ok(()),
            )
            .optional()?;
        if taken.is_some() {
            return Err(Error::Invalid(format!(
                "a service named \"{name}\" already exists"
            )));
        }
        Ok(name.to_string())
    }

    fn read_service(&self, id: i64) -> Result<Service> {
        let (name, json): (String, String) = self
            .conn
            .query_row("SELECT name, json FROM service WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or_else(|| Error::Invalid(format!("no service with id {id}")))?;
        Ok(Service {
            name,
            ..parse_service(&json)?
        })
    }

    pub fn themes(&self) -> Result<Vec<ThemeEntry>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, json FROM theme ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|row| {
            let (id, json) = row?;
            Ok(ThemeEntry {
                id,
                theme: parse_theme(&json)?,
            })
        })
        .collect()
    }

    pub fn theme(&self, id: i64) -> Result<Option<Theme>> {
        let json: Option<String> = self
            .conn
            .query_row("SELECT json FROM theme WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        json.map(|j| parse_theme(&j)).transpose()
    }

    pub fn add_theme(&self, theme: &Theme) -> Result<i64> {
        self.conn
            .execute("INSERT INTO theme (json) VALUES (?1)", [theme_json(theme)?])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_theme(&self, id: i64, theme: &Theme) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE theme SET json = ?2 WHERE id = ?1",
            params![id, theme_json(theme)?],
        )?;
        if changed == 0 {
            return Err(Error::Invalid(format!("no theme with id {id}")));
        }
        Ok(())
    }

    /// If the deleted theme was the active one, the default theme becomes active again.
    pub fn delete_theme(&self, id: i64) -> Result<()> {
        if id == DEFAULT_THEME {
            return Err(Error::Invalid("the default theme cannot be deleted".into()));
        }
        self.conn.execute("DELETE FROM theme WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn set_active_theme(&self, id: i64) -> Result<()> {
        if self.theme(id)?.is_none() {
            return Err(Error::Invalid(format!("no theme with id {id}")));
        }
        self.set_setting("active_theme", &id.to_string())
    }

    fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO setting (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// The output's quick toggles (all off when never saved or unreadable).
    pub fn look(&self) -> Result<Look> {
        Ok(self
            .setting("look")?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    pub fn set_look(&self, look: &Look) -> Result<()> {
        look.validate().map_err(Error::Invalid)?;
        if let Some(name) = &look.second_translation
            && !self.has_translation(name)?
        {
            return Err(Error::Invalid(format!("no translation named {name}")));
        }
        let json = serde_json::to_string(look).map_err(|e| Error::Invalid(e.to_string()))?;
        self.set_setting("look", &json)
    }

    /// How many verses of a passage share one slide (1 when never set).
    pub fn verses_per_slide(&self) -> Result<usize> {
        let stored = self.setting("verses_per_slide")?;
        Ok(stored
            .and_then(|v| v.parse().ok())
            .filter(|n| (1..=MAX_VERSES_PER_SLIDE).contains(n))
            .unwrap_or(1))
    }

    /// Verses per slide for `item`: its own setting if valid, else the global one.
    pub fn item_verses_per_slide(&self, item: &ServiceItem) -> Result<usize> {
        match item
            .verses_per_slide()
            .filter(|n| (1..=MAX_VERSES_PER_SLIDE).contains(n))
        {
            Some(own) => Ok(own),
            None => self.verses_per_slide(),
        }
    }

    pub fn set_verses_per_slide(&self, count: usize) -> Result<()> {
        if !(1..=MAX_VERSES_PER_SLIDE).contains(&count) {
            return Err(Error::Invalid(format!(
                "verses per slide must be 1-{MAX_VERSES_PER_SLIDE}"
            )));
        }
        self.set_setting("verses_per_slide", &count.to_string())
    }

    pub fn active_theme_id(&self) -> Result<i64> {
        let stored = self.setting("active_theme")?;
        let id = stored.and_then(|v| v.parse().ok()).unwrap_or(DEFAULT_THEME);
        Ok(if self.theme(id)?.is_some() {
            id
        } else {
            DEFAULT_THEME
        })
    }

    pub fn active_theme(&self) -> Result<Theme> {
        Ok(self.theme(self.active_theme_id()?)?.unwrap_or_default())
    }

    pub fn song(&self, id: i64) -> Result<Option<Song>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT title, lyrics, translation, text_size FROM song WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map([id], |r| {
            Ok(Song {
                title: r.get(0)?,
                lyrics: r.get(1)?,
                translation: r.get(2)?,
                text_size: r.get(3)?,
            })
        })?;
        Ok(rows.next().transpose()?)
    }

    pub fn songs(&self) -> Result<Vec<SongSummary>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, title FROM song ORDER BY title COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| {
            Ok(SongSummary {
                id: r.get(0)?,
                title: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The first `limit` verses of `translation`, in book order, that contain every word of `query`
    /// (any case; the first 6 words count).
    // shortcut: words under 3 letters cannot use the trigram index and are filtered with LIKE; a query of only such words scans the translation.
    pub fn search_verses(
        &self,
        translation: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<VerseHit>> {
        let words: Vec<&str> = query.split_whitespace().take(6).collect();
        if words.is_empty() {
            return Ok(vec![]);
        }
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut args: Vec<String> = vec![translation.into(), limit.to_string()];
        let mut conditions = String::new();
        let long: Vec<String> = words
            .iter()
            .filter(|w| w.chars().count() >= 3)
            .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
            .collect();
        if !long.is_empty() {
            args.push(long.join(" AND "));
            conditions.push_str(" AND verse_fts MATCH ?3");
        }
        for w in words.iter().filter(|w| w.chars().count() < 3) {
            args.push(format!(
                "%{}%",
                w.replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            ));
            conditions.push_str(&format!(
                " AND verse_fts.text LIKE ?{} ESCAPE '\\'",
                args.len()
            ));
        }
        let sql = format!(
            "SELECT book, chapter, verse, text FROM verse_fts JOIN translation t ON t.id = translation_id
             WHERE t.name = ?1{conditions} ORDER BY book, chapter, verse LIMIT CAST(?2 AS INTEGER)"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let args: Vec<&dyn rusqlite::ToSql> =
            args.iter().map(|a| a as &dyn rusqlite::ToSql).collect();
        let rows = stmt.query_map(args.as_slice(), |r| {
            Ok((
                r.get::<_, u8>(0)?,
                r.get::<_, u16>(1)?,
                r.get::<_, u16>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut hits = Vec::new();
        for row in rows {
            let (book, chapter, verse, text) = row?;
            let Some(book) = Book::new(book) else {
                continue;
            };
            let passage = PassageRef {
                book,
                chapter,
                verses: Some(VerseRange {
                    start: verse,
                    end: verse,
                    end_chapter: None,
                }),
            };
            hits.push(VerseHit {
                label: passage.to_string(),
                passage,
                text,
            });
        }
        Ok(hits)
    }

    /// Songs whose title or lyrics contain every word of `query` (any case), title matches first.
    // shortcut: scans every song in memory, fine for a church library; index it past ~10k songs.
    pub fn search_songs(&self, query: &str) -> Result<Vec<SongHit>> {
        let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, title, lyrics || char(10) || translation FROM song ORDER BY title COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut hits = Vec::new();
        for row in rows {
            let (id, title, lyrics) = row?;
            let (t, l) = (title.to_lowercase(), lyrics.to_lowercase());
            if !terms.iter().all(|w| t.contains(w) || l.contains(w)) {
                continue;
            }
            let in_title = terms.iter().all(|w| t.contains(w));
            let snippet = lyrics
                .lines()
                .map(str::trim)
                .filter(|line| !line.starts_with('['))
                .find(|line| {
                    let line = line.to_lowercase();
                    terms.iter().any(|w| line.contains(w))
                })
                .unwrap_or("")
                .to_string();
            hits.push((!in_title, SongHit { id, title, snippet }));
        }
        hits.sort_by_key(|(lyrics_only, _)| *lyrics_only); // stable: title order is kept within each group
        Ok(hits.into_iter().map(|(_, h)| h).collect())
    }

    /// Slides in `item`: one per `verses_per_slide` verses of a passage, one per lyric slide of a song, otherwise
    /// (or when nothing is installed) one.
    pub fn slide_count(&self, translation: &str, item: &ServiceItem) -> Result<usize> {
        match item {
            ServiceItem::Song { id, .. } => {
                Ok(self.song(*id)?.map_or(1, |s| s.slides().len()).max(1))
            }
            ServiceItem::Media { .. } => Ok(1),
            ServiceItem::Deck { slides, .. } => Ok(slides.len().max(1)),
            ServiceItem::Passage { passage: p, .. } => {
                let ((c0, v0), (c1, v1)) = bounds(p);
                let count: u32 = self.conn.query_row(
                    "SELECT COUNT(*) FROM verse v JOIN translation t ON t.id = v.translation_id
                     WHERE t.name = ?1 AND v.book = ?2 AND (v.chapter, v.verse) >= (?3, ?4) AND (v.chapter, v.verse) <= (?5, ?6)",
                    params![
                        self.item_translation(item, translation)?,
                        p.book.number(),
                        c0,
                        v0,
                        c1,
                        v1
                    ],
                    |r| r.get(0),
                )?;
                Ok((count as usize)
                    .div_ceil(self.item_verses_per_slide(item)?)
                    .max(1))
            }
        }
    }

    /// The translation `item` is read in: its own while installed, else the library's `global` one.
    fn item_translation<'a>(&self, item: &'a ServiceItem, global: &'a str) -> Result<&'a str> {
        match item.translation() {
            Some(own) if self.has_translation(own)? => Ok(own),
            _ => Ok(global),
        }
    }

    /// What the audience should see for `live`: one slide at a time (a few verses, or one lyric slide).
    pub fn resolve(
        &self,
        translation: &str,
        service: &Service,
        live: &LiveState,
    ) -> Result<Resolved> {
        let look = self.look()?;
        let mut resolved = self.resolve_content(translation, service, live, &look)?;
        let own = live_item(service, live).and_then(|item| item.theme());
        resolved.frame.theme = match own.map(|id| self.theme(id)).transpose()?.flatten() {
            Some(theme) => theme,
            None => self.active_theme()?, // no override, or its theme was deleted
        };
        let frame = &mut resolved.frame;
        if let Some(ServiceItem::Song { id, .. }) = live_item(service, live)
            && let Some(song) = self.song(id)?
        {
            frame.theme.text_size =
                (u16::from(frame.theme.text_size) * u16::from(song.text_size) / 100) as u8;
        }
        frame.lower_third = look.lower_third;
        match look.backdrop {
            Backdrop::Theme => {}
            Backdrop::Green => frame.theme.background = Background::Color("#00ff00".into()),
            Backdrop::Color(c) => frame.theme.background = Background::Color(c),
            Backdrop::Transparent => frame.transparent = true,
        }
        Ok(resolved)
    }

    /// The frame's text, with the default theme (`resolve` applies the active one).
    fn resolve_content(
        &self,
        translation: &str,
        service: &Service,
        live: &LiveState,
        look: &Look,
    ) -> Result<Resolved> {
        let countdown_to = match live.on_screen {
            OnScreen::Countdown { ends_at_ms } => Some(ends_at_ms),
            _ => None,
        };
        let timer = match live.on_screen {
            OnScreen::Timer(t) => Some(t),
            _ => None,
        };
        let Some(item) = live_item(service, live) else {
            return Ok(Resolved {
                frame: Frame {
                    title: countdown_to
                        .map(|_| "Countdown".to_string())
                        .or(timer.map(|t| if t.up { "Timer" } else { "Countdown" }.to_string())),
                    countdown_to,
                    timer,
                    ..Frame::default()
                },
                slide_count: 1,
                missing_text: false,
            });
        };
        match item {
            ServiceItem::Passage { passage, .. } => {
                let per_slide = self.item_verses_per_slide(&item)?;
                self.passage_frame(
                    self.item_translation(&item, translation)?,
                    &passage,
                    per_slide,
                    live.slide,
                    look,
                )
            }
            ServiceItem::Song { id, title, .. } => self.song_frame(id, &title, live.slide, look),
            ServiceItem::Media {
                title, media, src, ..
            } => Ok(Resolved {
                frame: Frame {
                    title: Some(title),
                    media: embeddable(media, &src).then_some(FrameMedia {
                        kind: media,
                        src,
                        paused: false,
                        seq: 0,
                    }),
                    ..Frame::default()
                },
                slide_count: 1,
                missing_text: false,
            }),
            ServiceItem::Deck { slides, .. } => {
                let slide = slides.get(live.slide.min(slides.len().saturating_sub(1)));
                Ok(Resolved {
                    frame: Frame {
                        // Also the text of a laid-out slide, for the stage monitor and the phone.
                        lines: slide.map_or_else(Vec::new, |s| {
                            s.plain_text()
                                .lines()
                                .map(|text| FrameLine {
                                    number: None,
                                    text: text.to_string(),
                                    runs: vec![],
                                })
                                .collect()
                        }),
                        boxes: slide.map_or_else(Vec::new, |s| s.boxes.clone()),
                        fill: slide.and_then(|s| s.color.clone()),
                        media: slide.and_then(|s| s.image.clone()).map(|src| FrameMedia {
                            kind: showcore_model::MediaKind::Image,
                            src,
                            paused: false,
                            seq: 0,
                        }),
                        ..Frame::default()
                    },
                    slide_count: slides.len().max(1),
                    missing_text: false,
                })
            }
        }
    }

    /// One entry per slide of what is live, for the operator's slide strip. Empty when the screen is
    /// blank or the item has no text, so the strip only ever lists slides that can be jumped to.
    pub fn outline(
        &self,
        translation: &str,
        service: &Service,
        live: &LiveState,
    ) -> Result<Vec<SlideSummary>> {
        let Some(item) = live_item(service, live) else {
            return Ok(vec![]);
        };
        Ok(match &item {
            ServiceItem::Media { .. } => vec![],
            ServiceItem::Deck { slides, .. } => slides
                .iter()
                .enumerate()
                .map(|(i, s)| SlideSummary {
                    label: (i + 1).to_string(),
                    text: if s.plain_text().trim().is_empty() {
                        "[image]".to_string()
                    } else {
                        s.plain_text().lines().collect::<Vec<_>>().join(" / ")
                    },
                    second: String::new(),
                })
                .collect(),
            ServiceItem::Passage { passage: p, .. } => {
                let verses = self.verses(self.item_translation(&item, translation)?, p)?;
                let crosses = p.verses.is_some_and(|v| v.end_chapter.is_some());
                verses
                    .chunks(self.item_verses_per_slide(&item)?)
                    .map(|chunk| {
                        let (first, last) = (&chunk[0], &chunk[chunk.len() - 1]);
                        // Across chapters a bare verse number is ambiguous, so the label carries the chapter.
                        let cite = |v: &Verse| {
                            if crosses {
                                format!("{}:{}", v.chapter, v.number)
                            } else {
                                v.number.to_string()
                            }
                        };
                        SlideSummary {
                            label: if first == last {
                                cite(first)
                            } else {
                                format!("{}-{}", cite(first), cite(last))
                            },
                            text: chunk
                                .iter()
                                .map(|v| v.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" "),
                            second: String::new(),
                        }
                    })
                    .collect()
            }
            ServiceItem::Song { id, .. } => {
                let song = self.song(*id)?;
                let translated = song
                    .as_ref()
                    .map(|s| showcore_model::song::slides(&s.translation))
                    .unwrap_or_default();
                song.map(|s| s.slides())
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .map(|(i, slide)| SlideSummary {
                        label: slide.label,
                        text: slide
                            .lines
                            .iter()
                            .map(|l| showcore_model::song::plain(l))
                            .collect::<Vec<_>>()
                            .join(" / "),
                        second: translated.get(i).map_or_else(String::new, |t| {
                            t.lines
                                .iter()
                                .map(|l| showcore_model::song::plain(l))
                                .collect::<Vec<_>>()
                                .join(" / ")
                        }),
                    })
                    .collect()
            }
        })
    }

    fn passage_frame(
        &self,
        translation: &str,
        passage: &PassageRef,
        per_slide: usize,
        slide: usize,
        look: &Look,
    ) -> Result<Resolved> {
        let verses = self.verses(translation, passage)?;
        let chunks: Vec<&[Verse]> = verses.chunks(per_slide).collect();
        let Some(chunk) = chunks.get(slide.min(chunks.len().saturating_sub(1))) else {
            let frame = Frame {
                title: Some(title(passage, translation, look)),
                lines: vec![],
                ..Frame::default()
            };
            return Ok(Resolved {
                frame,
                slide_count: 1,
                missing_text: true,
            });
        };
        let (first, last) = (&chunk[0], &chunk[chunk.len() - 1]);
        let reference = PassageRef {
            chapter: first.chapter,
            verses: Some(VerseRange {
                start: first.number,
                end: last.number,
                end_chapter: (last.chapter != first.chapter).then_some(last.chapter),
            }),
            ..*passage
        };
        let second = match &look.second_translation {
            Some(other) if other != translation => {
                let lines: Vec<FrameLine> = self
                    .verses(other, &reference)?
                    .into_iter()
                    .map(|v| FrameLine {
                        number: Some(v.number),
                        text: v.text,
                        runs: vec![],
                    })
                    .collect();
                (!lines.is_empty()).then(|| FrameBlock {
                    title: title(&reference, other, look),
                    lines,
                })
            }
            _ => None,
        };
        let frame = Frame {
            second,
            title: Some(title(&reference, translation, look)),
            lines: chunk
                .iter()
                .map(|v| FrameLine {
                    number: Some(v.number),
                    text: v.text.clone(),
                    runs: vec![],
                })
                .collect(),
            ..Frame::default()
        };
        Ok(Resolved {
            frame,
            slide_count: chunks.len(),
            missing_text: false,
        })
    }

    /// `fallback_title` is the service item's copy, used when the song was deleted from the library.
    fn song_frame(
        &self,
        id: i64,
        fallback_title: &str,
        slide: usize,
        look: &Look,
    ) -> Result<Resolved> {
        let song = self.song(id)?;
        let slides = song.as_ref().map(Song::slides).unwrap_or_default();
        let Some(current) = slides.get(slide.min(slides.len().saturating_sub(1))) else {
            let frame = Frame {
                title: Some(fallback_title.to_string()),
                lines: vec![],
                ..Frame::default()
            };
            return Ok(Resolved {
                frame,
                slide_count: 1,
                missing_text: true,
            });
        };
        let index = slide.min(slides.len() - 1);
        let lines = |texts: &[String]| -> Vec<FrameLine> {
            texts
                .iter()
                .map(|text| {
                    let mut runs = showcore_model::song::runs(text);
                    if look.upper_songs {
                        for (t, _) in &mut runs {
                            *t = t.to_uppercase();
                        }
                    }
                    let coloured = runs.iter().any(|(_, c)| c.is_some());
                    FrameLine {
                        number: None,
                        text: runs.iter().map(|(t, _)| t.as_str()).collect(),
                        runs: if coloured {
                            runs.into_iter()
                                .map(|(text, color)| Run { text, color })
                                .collect()
                        } else {
                            vec![]
                        },
                    }
                })
                .collect()
        };
        let second = song
            .as_ref()
            .filter(|_| !look.hide_song_translation)
            .and_then(|s| {
                showcore_model::song::slides(&s.translation)
                    .into_iter()
                    .nth(index)
            })
            .map(|t| FrameBlock {
                title: String::new(),
                lines: lines(&t.lines),
            });
        let frame = Frame {
            title: song.map(|s| s.title),
            lines: lines(&current.lines),
            second,
            ..Frame::default()
        };
        Ok(Resolved {
            frame,
            slide_count: slides.len(),
            missing_text: false,
        })
    }
}

/// "John 3:16 (KJV)", shortened or trimmed by the look.
fn title(passage: &PassageRef, translation: &str, look: &Look) -> String {
    let label = passage.label(look.short_book_names, Lang::of_translation(translation));
    if look.hide_version {
        label
    } else {
        format!("{label} ({translation})")
    }
}

fn service_json(service: &Service) -> Result<String> {
    serde_json::to_string(service).map_err(|e| Error::Invalid(e.to_string()))
}

fn parse_service(json: &str) -> Result<Service> {
    serde_json::from_str(json)
        .map_err(|e| Error::Invalid(format!("saved service is unreadable: {e}")))
}

fn theme_json(theme: &Theme) -> Result<String> {
    theme.validate().map_err(Error::Invalid)?;
    serde_json::to_string(theme).map_err(|e| Error::Invalid(e.to_string()))
}

fn parse_theme(json: &str) -> Result<Theme> {
    serde_json::from_str(json)
        .map_err(|e| Error::Invalid(format!("saved theme is unreadable: {e}")))
}

/// The service item the screen is showing, if any.
fn live_item(service: &Service, live: &LiveState) -> Option<ServiceItem> {
    match &live.on_screen {
        OnScreen::Blank | OnScreen::Countdown { .. } | OnScreen::Timer(_) => None,
        OnScreen::Passage(p) => Some(ServiceItem::passage(*p)),
        OnScreen::Item { index } => service.items.get(*index).cloned(),
    }
}

/// The trimmed title, if the song could be shown: it has a title and at least one lyric slide.
fn validate_song<'a>(title: &'a str, lyrics: &str) -> Result<&'a str> {
    let title = title.trim();
    if title.is_empty() {
        return Err(Error::Invalid("a song needs a title".into()));
    }
    if showcore_model::song::slides(lyrics).is_empty() {
        return Err(Error::Invalid("the lyrics have no text".into()));
    }
    Ok(title)
}

/// Inclusive (chapter, verse) bounds of a passage; the whole chapter when it has no verse range.
fn bounds(p: &PassageRef) -> ((u16, u16), (u16, u16)) {
    match p.verses {
        None => ((p.chapter, 0), (p.chapter, u16::MAX)),
        Some(v) => (
            (p.chapter, v.start),
            (v.end_chapter.unwrap_or(p.chapter), v.end),
        ),
    }
}

/// Every verse of a Bible file as (book, chapter, verse, text). Books are named (`n="John"`) or numbered
/// in canon order (`bnumber`/`number`); chapters and verses are numbered.
fn bible_verses(root: Node) -> Result<Vec<(Book, u16, u16, String)>> {
    fn find<'a, 'i>(parent: Node<'a, 'i>, tags: &[&str]) -> Vec<Node<'a, 'i>> {
        parent
            .descendants()
            .filter(|n| tags.iter().any(|t| n.has_tag_name(*t)))
            .collect()
    }
    let n = |node: Node, names: &[&str]| -> Result<u16> {
        let name = names
            .iter()
            .find(|k| node.attribute(**k).is_some())
            .ok_or_else(|| Error::Import(format!("<{}> has no number", node.tag_name().name())))?;
        number(node, name)
    };
    let mut out = vec![];
    for b in find(root, &["b", "book", "BIBLEBOOK"]) {
        let book = match b.attribute("n").filter(|v| v.parse::<u16>().is_err()) {
            Some(name) => Book::all()
                .find(|book| book.name() == name)
                .ok_or_else(|| Error::Import(format!("unknown book {name:?}")))?,
            None => u8::try_from(n(b, &["n", "number", "bnumber"])?)
                .ok()
                .and_then(Book::new)
                .ok_or_else(|| Error::Import("book number is not 1-66".into()))?,
        };
        for c in find(b, &["c", "chapter", "CHAPTER"]) {
            let chapter = n(c, &["n", "number", "cnumber"])?;
            if chapter == 0 || chapter > book.chapters() {
                return Err(Error::Import(format!(
                    "{} has no chapter {chapter}",
                    book.name()
                )));
            }
            for v in find(c, &["v", "verse", "VERS"]) {
                let verse = n(v, &["n", "number", "vnumber"])?;
                let text = v
                    .descendants()
                    .filter(Node::is_text)
                    .filter_map(|t| t.text())
                    .collect::<String>();
                out.push((
                    book,
                    chapter,
                    verse,
                    text.split_whitespace().collect::<Vec<_>>().join(" "),
                ));
            }
        }
    }
    Ok(out)
}

fn attr<'a>(node: Node<'a, '_>, name: &str) -> Result<&'a str> {
    node.attribute(name).ok_or_else(|| {
        Error::Import(format!(
            "<{}> is missing attribute {name:?}",
            node.tag_name().name()
        ))
    })
}

fn number(node: Node, name: &str) -> Result<u16> {
    let raw = attr(node, name)?;
    raw.trim().parse().map_err(|_| {
        Error::Import(format!(
            "<{}> {name}={raw:?} is not a number",
            node.tag_name().name()
        ))
    })
}

/// Whether an output may load `src`. Service files can be imported, so a web address that is not
/// plain http(s), or a "YouTube" address that is not a YouTube embed, never reaches an iframe.
fn embeddable(kind: showcore_model::MediaKind, src: &str) -> bool {
    use showcore_model::MediaKind::*;
    match kind {
        Web => src.starts_with("https://") || src.starts_with("http://"),
        Youtube => [
            "https://www.youtube.com/embed/",
            "https://www.youtube-nocookie.com/embed/",
        ]
        .iter()
        .any(|p| src.starts_with(p)),
        Image | Video | Audio | Screen => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use showcore_model::VerseRange;

    const XML: &str = r#"<?xml version="1.0"?>
<bible>
  <b n="John"><c n="3">
    <v n="16">For God so loved the world,
       that he gave his only begotten Son.</v>
    <v n="17">For God sent not his Son &amp; so on.</v>
    <v n="18">He that believeth.</v>
  </c></b>
  <b n="Psalms"><c n="23"><v n="1">The LORD is my shepherd.</v><v n="2">He maketh me.</v></c></b>
</bible>"#;

    fn library() -> Library {
        let mut lib = Library::open_in_memory().unwrap();
        assert_eq!(lib.import_bible_xml("TST", XML).unwrap(), 5);
        lib
    }

    fn john(verses: Option<(u16, u16)>) -> PassageRef {
        PassageRef {
            book: Book::new(43).unwrap(),
            chapter: 3,
            verses: verses.map(|(start, end)| VerseRange {
                start,
                end,
                end_chapter: None,
            }),
        }
    }

    #[test]
    fn a_0_1_3_library_upgrades() {
        // Migrations are append-only. 0.1.3 shipped 8 of them (everything but text_size), so a
        // library it made is at version 8 and must only run what came after.
        let conn = Connection::open_in_memory().unwrap();
        for sql in MIGRATIONS.iter().filter(|m| !m.contains("text_size")) {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 8u32).unwrap();
        let lib = Library::init(conn).unwrap();
        lib.conn.prepare("SELECT text_size FROM song").unwrap();
    }

    #[test]
    fn single_verse_range_and_chapter_queries() {
        let lib = library();
        let one = lib.verses("TST", &john(Some((16, 16)))).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(
            one[0].text,
            "For God so loved the world, that he gave his only begotten Son."
        );
        let numbers = |p| {
            lib.verses("TST", &p)
                .unwrap()
                .iter()
                .map(|v| v.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers(john(Some((17, 18)))), [17, 18]);
        assert_eq!(numbers(john(None)), [16, 17, 18]);
        assert_eq!(
            lib.verses("TST", &john(Some((17, 17)))).unwrap()[0].text,
            "For God sent not his Son & so on."
        );
    }

    #[test]
    fn missing_translation_chapter_or_verse_is_empty_not_an_error() {
        let lib = library();
        assert!(lib.verses("NOPE", &john(None)).unwrap().is_empty());
        assert!(lib.verses("TST", &john(Some((99, 99)))).unwrap().is_empty());
        let other_chapter = PassageRef {
            chapter: 4,
            ..john(None)
        };
        assert!(lib.verses("TST", &other_chapter).unwrap().is_empty());
    }

    #[test]
    fn a_range_across_chapters_reads_slides_and_titles_through_the_boundary() {
        let mut lib = library();
        let xml = r#"<bible><b n="John"><c n="3"><v n="35">a</v><v n="36">b</v></c><c n="4"><v n="1">c</v><v n="2">d</v><v n="3">e</v></c></b></bible>"#;
        lib.import_bible_xml("X", xml).unwrap();
        let range = |end_chapter, start, end| PassageRef {
            verses: Some(VerseRange {
                start,
                end,
                end_chapter,
            }),
            ..john(None)
        };
        let across = range(Some(4), 36, 2);
        let texts: Vec<_> = lib
            .verses("X", &across)
            .unwrap()
            .into_iter()
            .map(|v| v.text)
            .collect();
        assert_eq!(texts, ["b", "c", "d"]);
        let item = ServiceItem::passage(across);
        assert_eq!(lib.slide_count("X", &item).unwrap(), 3);
        let service = Service {
            name: "s".into(),
            items: vec![item],
        };
        let live = live(OnScreen::Item { index: 0 }, 1);
        let frame = lib.resolve("X", &service, &live).unwrap().frame;
        assert_eq!(frame.title.as_deref(), Some("John 4:1 (X)"));
        let labels: Vec<_> = lib
            .outline("X", &service, &live)
            .unwrap()
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(labels, ["3:36", "4:1", "4:2"]);
        // whole chapters 3 to 4
        let whole = range(Some(4), 1, u16::MAX);
        assert_eq!(lib.verses("X", &whole).unwrap().len(), 5);
        assert_eq!(whole.to_string(), "John 3-4");
    }

    #[test]
    fn zefania_and_numbered_files_import_too() {
        let mut lib = library();
        let zefania = r#"<XMLBIBLE><BIBLEBOOK bnumber="43"><CHAPTER cnumber="3"><VERS vnumber="16">Zef <NOTE>n</NOTE>text.</VERS></CHAPTER></BIBLEBOOK></XMLBIBLE>"#;
        assert_eq!(lib.import_bible_xml("ZEF", zefania).unwrap(), 1);
        assert_eq!(
            lib.verses("ZEF", &john(Some((16, 16)))).unwrap()[0].text,
            "Zef ntext."
        );
        let numbered = r#"<bible><testament><book number="43"><chapter number="3"><verse number="16">Num.</verse></chapter></book></testament></bible>"#;
        assert_eq!(lib.import_bible_xml("NUM", numbered).unwrap(), 1);
        assert_eq!(
            lib.verses("NUM", &john(Some((16, 16)))).unwrap()[0].text,
            "Num."
        );
        let bad_book = r#"<bible><book number="67"><chapter number="1"><verse number="1">x</verse></chapter></book></bible>"#;
        assert!(lib.import_bible_xml("BAD", bad_book).is_err());
    }

    #[test]
    fn reimport_replaces_the_translation() {
        let mut lib = library();
        let small = r#"<bible><b n="John"><c n="3"><v n="16">New text.</v></c></b></bible>"#;
        assert_eq!(lib.import_bible_xml("TST", small).unwrap(), 1);
        assert_eq!(lib.verses("TST", &john(None)).unwrap().len(), 1);
        assert!(lib.has_translation("TST").unwrap());
        assert!(!lib.has_translation("OTHER").unwrap());
    }

    #[test]
    fn a_bad_import_leaves_the_existing_translation_intact() {
        let mut lib = library();
        for bad in [
            r#"<bible><b n="Johnn"><c n="1"><v n="1">x</v></c></b></bible>"#,
            r#"<bible><b n="John"><c n="22"><v n="1">x</v></c></b></bible>"#,
            r#"<bible><b n="John"><c n="3"><v n="x">x</v></c></b></bible>"#,
            r#"<bible><b n="John"><c n="3"><v n="1">a</v><v n="1">dup</v></c></b></bible>"#,
            r#"<bible></bible>"#,
            r#"<notbible/>"#,
            "not xml",
        ] {
            assert!(lib.import_bible_xml("TST", bad).is_err(), "{bad}");
        }
        assert_eq!(lib.verses("TST", &john(None)).unwrap().len(), 3);
    }

    fn live(on_screen: OnScreen, slide: usize) -> LiveState {
        LiveState { on_screen, slide }
    }

    const LYRICS: &str = "[Verse 1]\nAmazing grace\nHow sweet the sound\n\n[Chorus]\nMy chains are gone\n\n[Chorus]\n";

    /// Item 0 is a two-verse passage, item 1 a 3-slide song (verse, chorus, chorus repeat).
    fn songs_and_passage(lib: &Library) -> Service {
        let id = lib.add_song("Amazing Grace", LYRICS).unwrap();
        Service {
            name: "s".into(),
            items: vec![
                ServiceItem::passage(john(Some((16, 17)))),
                ServiceItem::song(id, "Amazing Grace"),
            ],
        }
    }

    #[test]
    fn a_songs_own_size_and_word_colours_reach_the_frame() {
        let lib = library();
        let id = lib
            .add_song("Colours", "[Verse 1]\nplain {#ff0000}red{/} end\nsecond")
            .unwrap();
        let service = Service {
            name: "s".into(),
            items: vec![ServiceItem::song(id, "Colours")],
        };
        let on = live(OnScreen::Item { index: 0 }, 0);
        assert_eq!(lib.song(id).unwrap().unwrap().text_size, 100);
        lib.set_song_text_size(id, 70).unwrap();
        assert!(lib.set_song_text_size(id, 39).is_err());
        let frame = lib.resolve("TST", &service, &on).unwrap().frame;
        assert_eq!(frame.theme.text_size, 70);
        assert_eq!(frame.lines[0].text, "plain red end");
        let red = |t: &str| Run {
            text: t.into(),
            color: Some("#ff0000".into()),
        };
        assert_eq!(frame.lines[0].runs[1], red("red"));
        assert!(frame.lines[1].runs.is_empty());
    }

    #[test]
    fn a_translation_is_paired_slide_by_slide_and_can_be_hidden() {
        let lib = library();
        let service = songs_and_passage(&lib);
        let ServiceItem::Song { id, .. } = &service.items[1] else {
            unreachable!()
        };
        lib.set_song_translation(
            *id,
            "[Verse 1]\nNeema ya ajabu\nTamu sana\n\n[Chorus]\nMinyororo imekwisha",
        )
        .unwrap();
        let at = |slide, look: &Look| {
            lib.resolve_content(
                "TST",
                &service,
                &live(OnScreen::Item { index: 1 }, slide),
                look,
            )
            .unwrap()
            .frame
        };
        let shown = Look::default();
        let texts = |b: &Option<FrameBlock>| {
            b.as_ref()
                .map(|b| b.lines.iter().map(|l| l.text.clone()).collect::<Vec<_>>())
        };
        assert_eq!(
            texts(&at(0, &shown).second),
            Some(vec!["Neema ya ajabu".into(), "Tamu sana".into()])
        );
        assert_eq!(
            texts(&at(1, &shown).second),
            Some(vec!["Minyororo imekwisha".into()])
        );
        // The chorus repeat has no translated slide of its own: unpaired, not an error.
        assert_eq!(at(2, &shown).second, None);
        let hidden = Look {
            hide_song_translation: true,
            ..Look::default()
        };
        assert_eq!(at(0, &hidden).second, None);
        // Words in the translation find the song.
        assert_eq!(lib.search_songs("tamu").unwrap().len(), 1);
    }

    #[test]
    fn each_slide_is_one_verse_titled_with_its_own_reference() {
        let lib = library();
        let service = songs_and_passage(&lib);
        let item0 = |slide| {
            lib.resolve("TST", &service, &live(OnScreen::Item { index: 0 }, slide))
                .unwrap()
        };

        let first = item0(0);
        assert_eq!(first.frame.title.as_deref(), Some("John 3:16 (TST)"));
        assert_eq!(first.frame.lines.len(), 1);
        assert_eq!(first.frame.lines[0].number, Some(16));
        assert_eq!(first.slide_count, 2);
        assert!(!first.missing_text);

        let second = item0(1);
        assert_eq!(second.frame.title.as_deref(), Some("John 3:17 (TST)"));
        assert_eq!(
            second.frame.lines[0].text,
            "For God sent not his Son & so on."
        );

        // A stale slide index (translation reinstalled with fewer verses) clamps instead of blanking.
        assert_eq!(item0(9).frame, second.frame);
    }

    #[test]
    fn resolve_adhoc_song_and_blank() {
        let lib = library();
        let service = songs_and_passage(&lib);

        let r = lib
            .resolve("TST", &service, &live(OnScreen::Passage(john(None)), 2))
            .unwrap();
        assert_eq!(r.frame.lines[0].text, "He that believeth.");
        assert_eq!(r.slide_count, 3);

        for on_screen in [OnScreen::Blank, OnScreen::Item { index: 9 }] {
            let r = lib.resolve("TST", &service, &live(on_screen, 0)).unwrap();
            assert_eq!(r.frame, Frame::default());
        }
    }

    #[test]
    fn a_song_resolves_to_one_lyric_slide_with_unnumbered_lines() {
        let lib = library();
        let service = songs_and_passage(&lib);
        let slide = |n| {
            lib.resolve("TST", &service, &live(OnScreen::Item { index: 1 }, n))
                .unwrap()
        };

        let first = slide(0);
        assert_eq!(first.frame.title.as_deref(), Some("Amazing Grace"));
        let lines: Vec<_> = first
            .frame
            .lines
            .iter()
            .map(|l| (l.number, l.text.as_str()))
            .collect();
        assert_eq!(
            lines,
            [(None, "Amazing grace"), (None, "How sweet the sound")]
        );
        assert_eq!(first.slide_count, 3);
        assert!(!first.missing_text);
        assert_eq!(slide(1).frame.lines[0].text, "My chains are gone");
        assert_eq!(slide(2).frame, slide(1).frame);
        assert_eq!(slide(99).frame, slide(2).frame);
    }

    #[test]
    fn a_deleted_song_shows_its_title_and_flags_missing_text() {
        let lib = library();
        let mut service = songs_and_passage(&lib);
        service.items[1] = ServiceItem::song(999, "Gone");
        let r = lib
            .resolve("TST", &service, &live(OnScreen::Item { index: 1 }, 0))
            .unwrap();
        assert!(r.missing_text);
        assert_eq!(r.frame.title.as_deref(), Some("Gone"));
        assert!(r.frame.lines.is_empty());
        assert_eq!(lib.slide_count("TST", &service.items[1]).unwrap(), 1);
    }

    #[test]
    fn the_current_service_round_trips_and_the_latest_save_wins() {
        let lib = library();
        assert_eq!(lib.load_service().unwrap(), None);
        assert!(matches!(
            lib.save_service(&Service::default()),
            Err(Error::Invalid(_))
        ));
        let items = songs_and_passage(&lib).items;
        let mut service = lib.create_service("Sunday", items).unwrap();
        assert_eq!(lib.load_service().unwrap().as_ref(), Some(&service));
        service.items.pop();
        lib.save_service(&service).unwrap();
        assert_eq!(lib.load_service().unwrap(), Some(service));
    }

    #[test]
    fn services_are_named_opened_renamed_and_deleted() {
        let lib = library();
        let items = songs_and_passage(&lib).items;
        let sunday = lib.create_service("  Sunday ", items.clone()).unwrap();
        assert_eq!(sunday.name, "Sunday");
        let sunday_id = lib.current_service_id().unwrap().unwrap();
        let midweek = lib.create_service("Midweek", vec![]).unwrap();
        let midweek_id = lib.current_service_id().unwrap().unwrap();
        assert_ne!(sunday_id, midweek_id);

        // Names are unique ignoring case, and never empty.
        assert!(matches!(
            lib.create_service("sunday", vec![]),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            lib.create_service("   ", vec![]),
            Err(Error::Invalid(_))
        ));
        assert_eq!(
            lib.free_service_name("Midweek", Some(midweek_id)).unwrap(),
            "Midweek"
        );
        assert_eq!(lib.unused_service_name("Sunday").unwrap(), "Sunday 2");

        let listed: Vec<_> = lib
            .services()
            .unwrap()
            .into_iter()
            .map(|s| (s.name, s.items))
            .collect();
        assert_eq!(
            listed,
            [("Midweek".into(), 0), ("Sunday".into(), items.len())]
        );

        // Saving goes to the current service only; renaming renames it, and a clash is refused.
        let renamed = Service {
            name: "Youth".into(),
            ..midweek
        };
        lib.save_service(&renamed).unwrap();
        assert_eq!(lib.open_service(sunday_id).unwrap(), sunday);
        assert_eq!(lib.load_service().unwrap(), Some(sunday.clone()));
        assert!(matches!(
            lib.save_service(&Service {
                name: "YOUTH".into(),
                ..sunday.clone()
            }),
            Err(Error::Invalid(_))
        ));
        assert_eq!(lib.open_service(midweek_id).unwrap(), renamed);

        // The open service stays; others can go.
        assert!(matches!(
            lib.delete_service(midweek_id),
            Err(Error::Invalid(_))
        ));
        lib.delete_service(sunday_id).unwrap();
        lib.delete_service(sunday_id).unwrap();
        assert!(matches!(
            lib.open_service(sunday_id),
            Err(Error::Invalid(_))
        ));
        assert_eq!(lib.services().unwrap().len(), 1);
    }

    #[test]
    fn the_single_saved_service_of_older_versions_becomes_the_current_named_one() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4u32).unwrap();
        conn.execute(
            "INSERT INTO current_service (id, json) VALUES (1, ?1)",
            [r#"{"name":"Old Sunday","items":[{"kind":"song","id":3,"title":"Grace"}]}"#],
        )
        .unwrap();
        let lib = Library::init(conn).unwrap();
        let service = lib.load_service().unwrap().unwrap();
        assert_eq!(service.name, "Old Sunday");
        assert_eq!(service.items.len(), 1);
        assert_eq!(lib.services().unwrap().len(), 1);
    }

    #[test]
    fn an_unreadable_saved_service_is_an_error_not_a_panic() {
        let lib = library();
        lib.create_service("Sunday", vec![]).unwrap();
        lib.conn
            .execute("UPDATE service SET json = '{nope'", [])
            .unwrap();
        assert!(matches!(lib.load_service(), Err(Error::Invalid(_))));
        assert_eq!(lib.services().unwrap().len(), 1);
        // The app starts a fresh service beside it.
        let fresh = lib
            .create_service(&lib.unused_service_name("New service").unwrap(), vec![])
            .unwrap();
        assert_eq!(lib.load_service().unwrap(), Some(fresh));
    }

    #[test]
    fn an_item_theme_overrides_the_active_one_only_while_that_item_is_live() {
        let lib = library();
        let big = Theme {
            name: "Big".into(),
            dim: 40,
            ..Theme::default()
        };
        let big_id = lib.add_theme(&big).unwrap();
        let mut service = songs_and_passage(&lib);
        let name_at = |lib: &Library, service: &Service, on_screen| {
            lib.resolve("TST", service, &live(on_screen, 0))
                .unwrap()
                .frame
                .theme
                .name
        };
        let item = |index| OnScreen::Item { index };
        service.items[1].set_theme(Some(big_id));
        assert_eq!(name_at(&lib, &service, item(1)), "Big");
        assert_eq!(name_at(&lib, &service, item(0)), "Default");
        assert_eq!(name_at(&lib, &service, OnScreen::Blank), "Default");
        // The override beats whatever is active.
        let other = lib
            .add_theme(&Theme {
                name: "Other".into(),
                ..Theme::default()
            })
            .unwrap();
        lib.set_active_theme(other).unwrap();
        assert_eq!(name_at(&lib, &service, item(1)), "Big");
        assert_eq!(name_at(&lib, &service, item(0)), "Other");
        // A deleted theme falls back to the active one instead of failing.
        lib.delete_theme(big_id).unwrap();
        assert_eq!(name_at(&lib, &service, item(1)), "Other");
    }

    #[test]
    fn a_passage_with_its_own_verses_per_slide_ignores_the_global_setting() {
        let lib = library();
        let mut service = songs_and_passage(&lib);
        lib.set_verses_per_slide(2).unwrap();
        let on_item0 = |lib: &Library, service: &Service| {
            let live = live(OnScreen::Item { index: 0 }, 0);
            (
                lib.slide_count("TST", &service.items[0]).unwrap(),
                lib.resolve("TST", service, &live)
                    .unwrap()
                    .frame
                    .lines
                    .len(),
                lib.outline("TST", service, &live).unwrap().len(),
            )
        };
        // John 3:16-17 is two verses: one slide holding both when grouped by two...
        assert_eq!(on_item0(&lib, &service), (1, 2, 1));
        // ...and two single-verse slides with its own setting, while the global one stays 2.
        service.items[0].set_verses_per_slide(Some(1));
        assert_eq!(on_item0(&lib, &service), (2, 1, 2));
        assert_eq!(lib.verses_per_slide().unwrap(), 2);
        // An out-of-range stored value is ignored rather than trusted.
        service.items[0].set_verses_per_slide(Some(0));
        assert_eq!(on_item0(&lib, &service), (1, 2, 1));
    }

    #[test]
    fn songs_are_stored_listed_and_validated() {
        let lib = library();
        let b = lib.add_song("beta", "[Verse 1]\nb").unwrap();
        let a = lib.add_song("  Alpha ", "a").unwrap();
        let titles: Vec<_> = lib
            .songs()
            .unwrap()
            .into_iter()
            .map(|s| (s.id, s.title))
            .collect();
        assert_eq!(titles, [(a, "Alpha".to_string()), (b, "beta".to_string())]);
        assert_eq!(lib.song(a).unwrap().unwrap().lyrics, "a");
        assert!(lib.song(12345).unwrap().is_none());
        assert!(matches!(lib.add_song("  ", "x"), Err(Error::Invalid(_))));
        assert!(matches!(
            lib.add_song("t", "\n [Chorus]\n"),
            Err(Error::Invalid(_))
        ));
        assert_eq!(lib.songs().unwrap().len(), 2);
    }

    #[test]
    fn outline_lists_one_cell_per_slide_and_matches_slide_count() {
        let lib = library();
        let service = songs_and_passage(&lib);
        let outline = |on_screen| lib.outline("TST", &service, &live(on_screen, 0)).unwrap();

        let verses = outline(OnScreen::Item { index: 0 });
        assert_eq!(verses.len(), 2);
        assert_eq!(verses[0].label, "16");
        assert_eq!(verses[1].label, "17");

        let song = outline(OnScreen::Item { index: 1 });
        let cells: Vec<_> = song
            .iter()
            .map(|c| (c.label.as_str(), c.text.as_str()))
            .collect();
        assert_eq!(
            cells,
            [
                ("Verse 1", "Amazing grace / How sweet the sound"),
                ("Chorus", "My chains are gone"),
                ("Chorus", "My chains are gone"),
            ]
        );
        assert_eq!(
            song.len(),
            lib.slide_count("TST", &service.items[1]).unwrap()
        );

        assert_eq!(outline(OnScreen::Passage(john(None))).len(), 3);
        assert!(outline(OnScreen::Blank).is_empty());
        assert!(outline(OnScreen::Item { index: 9 }).is_empty());
    }

    fn night_theme() -> Theme {
        Theme {
            name: "Night".into(),
            text_color: "#ffee99".into(),
            background: Background::Image("/m/bg.png".into()),
            dim: 40,
            ..Theme::default()
        }
    }

    #[test]
    fn every_library_has_a_default_theme_that_cannot_be_deleted() {
        let lib = library();
        let themes = lib.themes().unwrap();
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].theme, Theme::default());
        assert_eq!(lib.active_theme_id().unwrap(), themes[0].id);
        assert!(matches!(
            lib.delete_theme(themes[0].id),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn themes_are_added_validated_updated_and_the_active_one_reaches_every_frame() {
        let lib = library();
        let service = songs_and_passage(&lib);
        let id = lib.add_theme(&night_theme()).unwrap();
        assert_eq!(lib.theme(id).unwrap(), Some(night_theme()));
        let mut bad = night_theme();
        bad.text_color = "red".into();
        assert!(matches!(lib.add_theme(&bad), Err(Error::Invalid(_))));
        assert!(matches!(lib.update_theme(id, &bad), Err(Error::Invalid(_))));
        assert!(matches!(
            lib.update_theme(999, &night_theme()),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(lib.set_active_theme(999), Err(Error::Invalid(_))));

        // Passage, song and blank frames all carry the active theme.
        lib.set_active_theme(id).unwrap();
        for on_screen in [
            OnScreen::Item { index: 0 },
            OnScreen::Item { index: 1 },
            OnScreen::Blank,
        ] {
            let frame = lib
                .resolve("TST", &service, &live(on_screen, 0))
                .unwrap()
                .frame;
            assert_eq!(frame.theme, night_theme());
        }

        let mut renamed = night_theme();
        renamed.dim = 10;
        lib.update_theme(id, &renamed).unwrap();
        assert_eq!(lib.active_theme().unwrap().dim, 10);
    }

    #[test]
    fn deleting_the_active_theme_falls_back_to_the_default() {
        let lib = library();
        let id = lib.add_theme(&night_theme()).unwrap();
        lib.set_active_theme(id).unwrap();
        lib.delete_theme(id).unwrap();
        assert_eq!(lib.active_theme_id().unwrap(), 1);
        assert_eq!(lib.active_theme().unwrap(), Theme::default());
        lib.delete_theme(id).unwrap();
    }

    #[test]
    fn several_verses_share_a_slide_in_frames_counts_and_outline() {
        let lib = library();
        let service = songs_and_passage(&lib);
        // The whole of the test chapter, John 3 (three verses).
        let at = |slide| {
            lib.resolve("TST", &service, &live(OnScreen::Passage(john(None)), slide))
                .unwrap()
        };
        assert_eq!(lib.verses_per_slide().unwrap(), 1);
        assert_eq!(at(0).slide_count, 3);

        lib.set_verses_per_slide(2).unwrap();
        let first = at(0);
        assert_eq!(first.slide_count, 2);
        assert_eq!(first.frame.title.as_deref(), Some("John 3:16-17 (TST)"));
        let numbers: Vec<_> = first.frame.lines.iter().map(|l| l.number).collect();
        assert_eq!(numbers, [Some(16), Some(17)]);
        // The last slide holds the remainder; an overshooting slide index clamps to it.
        for slide in [1, 9] {
            let last = at(slide);
            assert_eq!(last.frame.title.as_deref(), Some("John 3:18 (TST)"));
            assert_eq!(last.frame.lines.len(), 1);
        }
        let labels: Vec<_> = lib
            .outline("TST", &service, &live(OnScreen::Passage(john(None)), 0))
            .unwrap()
            .into_iter()
            .map(|c| c.label)
            .collect();
        assert_eq!(labels, ["16-17", "18"]);
        assert_eq!(
            lib.slide_count("TST", &ServiceItem::passage(john(None)))
                .unwrap(),
            2
        );

        // Songs are unaffected.
        assert_eq!(lib.slide_count("TST", &service.items[1]).unwrap(), 3);
    }

    #[test]
    fn verses_per_slide_is_validated_and_defaults_to_one() {
        let lib = library();
        for bad in [0, MAX_VERSES_PER_SLIDE + 1] {
            assert!(matches!(
                lib.set_verses_per_slide(bad),
                Err(Error::Invalid(_))
            ));
        }
        lib.set_verses_per_slide(MAX_VERSES_PER_SLIDE).unwrap();
        assert_eq!(lib.verses_per_slide().unwrap(), MAX_VERSES_PER_SLIDE);
        // A corrupt stored value reads as the default rather than breaking every frame.
        lib.set_setting("verses_per_slide", "banana").unwrap();
        assert_eq!(lib.verses_per_slide().unwrap(), 1);
    }

    #[test]
    fn songs_can_be_updated_and_deleted() {
        let lib = library();
        let id = lib.add_song("Old", "one").unwrap();
        lib.update_song(id, " New ", "two\n\nthree").unwrap();
        let song = lib.song(id).unwrap().unwrap();
        assert_eq!(
            (song.title.as_str(), song.lyrics.as_str()),
            ("New", "two\n\nthree")
        );
        assert!(matches!(
            lib.update_song(id, "", "x"),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            lib.update_song(id, "t", " "),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            lib.update_song(999, "t", "x"),
            Err(Error::Invalid(_))
        ));
        assert_eq!(lib.song(id).unwrap().unwrap().title, "New");

        lib.delete_song(id).unwrap();
        lib.delete_song(id).unwrap();
        assert!(lib.song(id).unwrap().is_none());
    }

    #[test]
    fn slide_count_is_one_per_verse_and_at_least_one() {
        let lib = library();
        let passage = ServiceItem::passage;
        assert_eq!(lib.slide_count("TST", &passage(john(None))).unwrap(), 3);
        assert_eq!(
            lib.slide_count("TST", &passage(john(Some((17, 18)))))
                .unwrap(),
            2
        );
        assert_eq!(lib.slide_count("NOPE", &passage(john(None))).unwrap(), 1);
        let service = songs_and_passage(&lib);
        assert_eq!(lib.slide_count("TST", &service.items[1]).unwrap(), 3);
    }

    #[test]
    fn resolve_flags_missing_text_but_still_shows_the_reference() {
        let lib = library();
        let on_screen = OnScreen::Passage(john(Some((16, 16))));
        let r = lib
            .resolve("KJV", &Service::default(), &live(on_screen, 0))
            .unwrap();
        assert!(r.missing_text);
        assert_eq!(r.frame.title.as_deref(), Some("John 3:16 (KJV)"));
        assert!(r.frame.lines.is_empty());
        assert_eq!(r.slide_count, 1);
    }

    #[test]
    fn migrations_are_idempotent_on_reopen() {
        let dir = std::env::temp_dir().join(format!("showcore-store-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("lib.db");
        Library::open(&path)
            .unwrap()
            .import_bible_xml("TST", XML)
            .unwrap();
        let reopened = Library::open(&path).unwrap();
        assert!(reopened.has_translation("TST").unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn swahili_translations_get_swahili_book_names() {
        let p = PassageRef {
            book: Book::new(43).unwrap(),
            chapter: 3,
            verses: Some(VerseRange {
                start: 16,
                end: 16,
                end_chapter: None,
            }),
        };
        assert_eq!(title(&p, "SWH", &Look::default()), "Yohana 3:16 (SWH)");
        assert_eq!(title(&p, "KJV", &Look::default()), "John 3:16 (KJV)");
        let short = Look {
            short_book_names: true,
            hide_version: true,
            ..Look::default()
        };
        assert_eq!(title(&p, "SWH", &short), "Yn 3:16");
    }

    #[test]
    fn the_look_dresses_every_frame_and_is_saved() {
        let mut lib = library();
        lib.import_bible_xml(
            "ALT",
            r#"<bible><b n="John"><c n="3"><v n="16">Maana Mungu aliupenda ulimwengu.</v></c></b></bible>"#,
        )
        .unwrap();
        let service = songs_and_passage(&lib);
        let passage = live(OnScreen::Item { index: 0 }, 0);
        let song = live(OnScreen::Item { index: 1 }, 0);

        let plain = lib.resolve("TST", &service, &passage).unwrap().frame;
        assert_eq!(plain.title.as_deref(), Some("John 3:16 (TST)"));
        assert!(!plain.lower_third && !plain.transparent && plain.second.is_none());

        lib.set_look(&Look {
            lower_third: true,
            backdrop: Backdrop::Green,
            second_translation: Some("ALT".into()),
            short_book_names: true,
            hide_version: true,
            upper_songs: true,
            hide_song_translation: false,
        })
        .unwrap();
        let dressed = lib.resolve("TST", &service, &passage).unwrap().frame;
        assert_eq!(dressed.title.as_deref(), Some("John 3:16"));
        assert!(dressed.lower_third);
        assert_eq!(
            dressed.theme.background,
            Background::Color("#00ff00".into())
        );
        let second = dressed.second.unwrap();
        assert_eq!(second.title, "John 3:16");
        assert_eq!(second.lines[0].text, "Maana Mungu aliupenda ulimwengu.");
        // Verse 17 has no text in the second translation: no block rather than an empty one.
        assert!(
            lib.resolve("TST", &service, &live(OnScreen::Item { index: 0 }, 1))
                .unwrap()
                .frame
                .second
                .is_none()
        );
        assert_eq!(
            lib.resolve("TST", &service, &song).unwrap().frame.lines[0].text,
            "AMAZING GRACE"
        );

        lib.set_look(&Look {
            backdrop: Backdrop::Transparent,
            ..Look::default()
        })
        .unwrap();
        assert!(
            lib.resolve("TST", &service, &passage)
                .unwrap()
                .frame
                .transparent
        );
        assert_eq!(lib.look().unwrap().backdrop, Backdrop::Transparent);

        assert!(
            lib.set_look(&Look {
                second_translation: Some("NOPE".into()),
                ..Look::default()
            })
            .is_err()
        );
        assert!(
            lib.set_look(&Look {
                backdrop: Backdrop::Color("red".into()),
                ..Look::default()
            })
            .is_err()
        );
    }

    #[test]
    fn shows_save_update_list_and_refuse_bad_slides() {
        use showcore_model::{Align, SlideBox};
        let lib = Library::open_in_memory().unwrap();
        let boxed = DeckSlide {
            boxes: vec![SlideBox {
                text: "Welcome".into(),
                x: 100,
                y: 100,
                w: 800,
                h: 200,
                size: 80,
                color: Some("#ff0000".into()),
                align: Align::Left,
                bold: true,
                italic: false,
            }],
            ..DeckSlide::default()
        };
        let id = lib
            .save_show(None, " Intro ", std::slice::from_ref(&boxed))
            .unwrap();
        assert_eq!(
            lib.show(id).unwrap(),
            Some(("Intro".into(), vec![boxed.clone()]))
        );
        lib.save_show(Some(id), "Intro 2", &[boxed.clone(), DeckSlide::default()])
            .unwrap();
        assert_eq!(lib.shows().unwrap()[0].slides, 2);
        let mut bad = boxed;
        bad.boxes[0].color = Some("red;}</style>".into());
        assert!(lib.save_show(None, "x", &[bad.clone()]).is_err());
        bad.boxes[0].color = None;
        bad.boxes[0].x = 900; // 900 + 800 leaves the slide
        assert!(lib.save_show(None, "x", &[bad]).is_err());
        assert!(lib.save_show(None, " ", &[]).is_err());
        assert!(lib.save_show(Some(999), "x", &[]).is_err());
        lib.delete_show(id).unwrap();
        assert!(lib.shows().unwrap().is_empty());
    }

    #[test]
    fn a_laid_out_slide_resolves_to_boxes_and_their_text() {
        use showcore_model::SlideBox;
        let lib = Library::open_in_memory().unwrap();
        let slide = DeckSlide {
            text: "ignored".into(),
            color: Some("#112233".into()),
            boxes: vec![SlideBox {
                text: "Hi".into(),
                x: 0,
                y: 0,
                w: 1000,
                h: 1000,
                size: 100,
                color: None,
                align: Default::default(),
                bold: false,
                italic: false,
            }],
            ..DeckSlide::default()
        };
        let item = ServiceItem::Deck {
            title: "T".into(),
            slides: vec![slide],
            theme: None,
            notes: None,
        };
        let service = Service {
            name: "s".into(),
            items: vec![item],
        };
        let live = LiveState {
            on_screen: OnScreen::Item { index: 0 },
            slide: 0,
        };
        let r = lib.resolve("", &service, &live).unwrap();
        assert_eq!(r.frame.lines[0].text, "Hi");
        assert_eq!(r.frame.boxes.len(), 1);
        assert_eq!(r.frame.fill.as_deref(), Some("#112233"));
        let outline = lib.outline("", &service, &live).unwrap();
        assert_eq!(outline[0].text, "Hi");
    }

    #[test]
    fn decks_and_media_resolve_and_outline() {
        use showcore_model::{DeckSlide, MediaKind};
        let lib = library();
        let deck = ServiceItem::Deck {
            title: "Notices".into(),
            slides: vec![
                DeckSlide {
                    text: "Welcome\nAll".into(),
                    ..DeckSlide::default()
                },
                DeckSlide {
                    image: Some("/m/a.png".into()),
                    ..DeckSlide::default()
                },
            ],
            theme: None,
            notes: None,
        };
        let media = |kind, src: &str| ServiceItem::Media {
            title: "Clip".into(),
            media: kind,
            src: src.into(),
            theme: None,
            notes: None,
        };
        let service = Service {
            name: "s".into(),
            items: vec![
                deck,
                media(MediaKind::Video, "/m/v.mp4"),
                media(MediaKind::Web, "javascript:alert(1)"),
                media(MediaKind::Youtube, "https://evil.example/x"),
                media(MediaKind::Youtube, "https://www.youtube.com/embed/abc"),
            ],
        };
        let at = |index, slide| {
            lib.resolve("TST", &service, &live(OnScreen::Item { index }, slide))
                .unwrap()
        };
        let first = at(0, 0);
        assert_eq!(first.slide_count, 2);
        assert_eq!(first.frame.lines.len(), 2);
        let second = at(0, 1);
        assert_eq!(second.frame.media.unwrap().src, "/m/a.png");
        let outline = lib
            .outline("TST", &service, &live(OnScreen::Item { index: 0 }, 0))
            .unwrap();
        assert_eq!(outline[0].text, "Welcome / All");
        assert_eq!(outline[1].text, "[image]");

        assert_eq!(at(1, 0).frame.media.unwrap().kind, MediaKind::Video);
        assert!(at(2, 0).frame.media.is_none());
        assert!(at(3, 0).frame.media.is_none());
        assert!(at(4, 0).frame.media.is_some());
    }

    #[test]
    fn a_timer_on_screen_is_a_titled_frame_with_the_timer() {
        let lib = library();
        let service = Service {
            name: "s".into(),
            items: vec![],
        };
        let timer = showcore_protocol::Timer {
            up: true,
            total_ms: 0,
            started_at_ms: 5,
            paused_ms: None,
        };
        let r = lib
            .resolve("TST", &service, &live(OnScreen::Timer(timer), 0))
            .unwrap();
        assert_eq!(r.frame.timer, Some(timer));
        assert_eq!(r.frame.title.as_deref(), Some("Timer"));
    }
}
