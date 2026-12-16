use serde::{Deserialize, Serialize};

/// Protestant canon order: (display name, chapter count).
const BOOKS: [(&str, u16); 66] = [
    ("Genesis", 50),
    ("Exodus", 40),
    ("Leviticus", 27),
    ("Numbers", 36),
    ("Deuteronomy", 34),
    ("Joshua", 24),
    ("Judges", 21),
    ("Ruth", 4),
    ("1 Samuel", 31),
    ("2 Samuel", 24),
    ("1 Kings", 22),
    ("2 Kings", 25),
    ("1 Chronicles", 29),
    ("2 Chronicles", 36),
    ("Ezra", 10),
    ("Nehemiah", 13),
    ("Esther", 10),
    ("Job", 42),
    ("Psalms", 150),
    ("Proverbs", 31),
    ("Ecclesiastes", 12),
    ("Song of Solomon", 8),
    ("Isaiah", 66),
    ("Jeremiah", 52),
    ("Lamentations", 5),
    ("Ezekiel", 48),
    ("Daniel", 12),
    ("Hosea", 14),
    ("Joel", 3),
    ("Amos", 9),
    ("Obadiah", 1),
    ("Jonah", 4),
    ("Micah", 7),
    ("Nahum", 3),
    ("Habakkuk", 3),
    ("Zephaniah", 3),
    ("Haggai", 2),
    ("Zechariah", 14),
    ("Malachi", 4),
    ("Matthew", 28),
    ("Mark", 16),
    ("Luke", 24),
    ("John", 21),
    ("Acts", 28),
    ("Romans", 16),
    ("1 Corinthians", 16),
    ("2 Corinthians", 13),
    ("Galatians", 6),
    ("Ephesians", 6),
    ("Philippians", 4),
    ("Colossians", 4),
    ("1 Thessalonians", 5),
    ("2 Thessalonians", 3),
    ("1 Timothy", 6),
    ("2 Timothy", 4),
    ("Titus", 3),
    ("Philemon", 1),
    ("Hebrews", 13),
    ("James", 5),
    ("1 Peter", 5),
    ("2 Peter", 3),
    ("1 John", 5),
    ("2 John", 1),
    ("3 John", 1),
    ("Jude", 1),
    ("Revelation", 22),
];

/// Swahili book names, same order as `BOOKS`.
const SW_NAMES: [&str; 66] = [
    "Mwanzo",
    "Kutoka",
    "Walawi",
    "Hesabu",
    "Kumbukumbu la Torati",
    "Yoshua",
    "Waamuzi",
    "Ruthu",
    "1 Samweli",
    "2 Samweli",
    "1 Wafalme",
    "2 Wafalme",
    "1 Mambo ya Nyakati",
    "2 Mambo ya Nyakati",
    "Ezra",
    "Nehemia",
    "Esta",
    "Ayubu",
    "Zaburi",
    "Methali",
    "Mhubiri",
    "Wimbo Ulio Bora",
    "Isaya",
    "Yeremia",
    "Maombolezo",
    "Ezekieli",
    "Danieli",
    "Hosea",
    "Yoeli",
    "Amosi",
    "Obadia",
    "Yona",
    "Mika",
    "Nahumu",
    "Habakuki",
    "Sefania",
    "Hagai",
    "Zekaria",
    "Malaki",
    "Mathayo",
    "Marko",
    "Luka",
    "Yohana",
    "Matendo ya Mitume",
    "Warumi",
    "1 Wakorintho",
    "2 Wakorintho",
    "Wagalatia",
    "Waefeso",
    "Wafilipi",
    "Wakolosai",
    "1 Wathesalonike",
    "2 Wathesalonike",
    "1 Timotheo",
    "2 Timotheo",
    "Tito",
    "Filemoni",
    "Waebrania",
    "Yakobo",
    "1 Petro",
    "2 Petro",
    "1 Yohana",
    "2 Yohana",
    "3 Yohana",
    "Yuda",
    "Ufunuo wa Yohana",
];

/// Swahili abbreviations, same order as `BOOKS`.
const SW_SHORT: [&str; 66] = [
    "Mw", "Kut", "Wal", "Hes", "Kum", "Yos", "Amu", "Ruth", "1 Sam", "2 Sam", "1 Fal", "2 Fal",
    "1 Nya", "2 Nya", "Ezr", "Neh", "Est", "Ayu", "Zab", "Mit", "Mhu", "Wim", "Isa", "Yer", "Omb",
    "Eze", "Dan", "Hos", "Yoe", "Amo", "Oba", "Yon", "Mik", "Nah", "Hab", "Sef", "Hag", "Zek",
    "Mal", "Mt", "Mk", "Lk", "Yn", "Mdo", "Rum", "1 Kor", "2 Kor", "Gal", "Efe", "Flp", "Kol",
    "1 The", "2 The", "1 Tim", "2 Tim", "Tit", "Flm", "Ebr", "Yak", "1 Pet", "2 Pet", "1 Yn",
    "2 Yn", "3 Yn", "Yud", "Ufu",
];

/// Language of book names. Bible text is stored under English book names whatever its language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    Sw,
}

impl Lang {
    // shortcut: the language is read from the translation name (SW… is Swahili); add a stored per-translation language when another one is bundled.
    pub fn of_translation(name: &str) -> Self {
        if name.to_ascii_uppercase().starts_with("SW") {
            Self::Sw
        } else {
            Self::En
        }
    }
}

/// Common abbreviations, same order as `BOOKS`.
const SHORT: [&str; 66] = [
    "Gen", "Exod", "Lev", "Num", "Deut", "Josh", "Judg", "Ruth", "1 Sam", "2 Sam", "1 Kgs",
    "2 Kgs", "1 Chr", "2 Chr", "Ezra", "Neh", "Esth", "Job", "Ps", "Prov", "Eccl", "Song", "Isa",
    "Jer", "Lam", "Ezek", "Dan", "Hos", "Joel", "Amos", "Obad", "Jonah", "Mic", "Nah", "Hab",
    "Zeph", "Hag", "Zech", "Mal", "Matt", "Mark", "Luke", "John", "Acts", "Rom", "1 Cor", "2 Cor",
    "Gal", "Eph", "Phil", "Col", "1 Thess", "2 Thess", "1 Tim", "2 Tim", "Titus", "Phlm", "Heb",
    "Jas", "1 Pet", "2 Pet", "1 John", "2 John", "3 John", "Jude", "Rev",
];

/// A book of the Bible, 1-based canon position. Invalid numbers cannot be constructed,
/// including via deserialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Book(u8);

impl Book {
    pub const COUNT: u8 = BOOKS.len() as u8;

    pub fn new(number: u8) -> Option<Self> {
        (1..=Self::COUNT).contains(&number).then_some(Self(number))
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (1..=Self::COUNT).map(Self)
    }

    pub fn number(self) -> u8 {
        self.0
    }

    pub fn name(self) -> &'static str {
        BOOKS[usize::from(self.0) - 1].0
    }

    pub fn short_name(self) -> &'static str {
        SHORT[usize::from(self.0) - 1]
    }

    /// The display name in `lang`.
    pub fn name_in(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.name(),
            Lang::Sw => SW_NAMES[usize::from(self.0) - 1],
        }
    }

    /// The abbreviation in `lang`.
    pub fn short_name_in(self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.short_name(),
            Lang::Sw => SW_SHORT[usize::from(self.0) - 1],
        }
    }

    pub fn chapters(self) -> u16 {
        BOOKS[usize::from(self.0) - 1].1
    }
}

impl TryFrom<u8> for Book {
    type Error = &'static str;

    fn try_from(n: u8) -> Result<Self, Self::Error> {
        Self::new(n).ok_or("book number must be 1..=66")
    }
}

impl From<Book> for u8 {
    fn from(b: Book) -> u8 {
        b.0
    }
}
