//! Spoken and typed names per book, indexed by canon position - 1.
//! Lowercase, punctuation-free. Numbered books are written with a leading digit ("1 john");
//! the parser rewrites "first", "1st", "i" etc. to that digit before lookup.
//! Deliberately absent: "song", "is", "am", "jud", "es" (common words or ambiguous).

use showcore_model::Book;
use std::{collections::HashMap, sync::LazyLock};

/// Longest alias in words ("song of solomon").
pub(crate) const MAX_WORDS: usize = 3;

const ALIASES: [&[&str]; 66] = [
    &["genesis", "gen", "gn"],
    &["exodus", "exod", "exo", "ex"],
    &["leviticus", "lev", "lv"],
    &["numbers", "num"],
    &["deuteronomy", "deut", "dt"],
    &["joshua", "josh"],
    &["judges", "judg", "jdg"],
    &["ruth", "rth"],
    &["1 samuel", "1 sam", "1 sa"],
    &["2 samuel", "2 sam", "2 sa"],
    &["1 kings", "1 kgs", "1 ki"],
    &["2 kings", "2 kgs", "2 ki"],
    &["1 chronicles", "1 chron", "1 chr"],
    &["2 chronicles", "2 chron", "2 chr"],
    &["ezra"],
    &["nehemiah", "neh"],
    &["esther", "esth", "est"],
    &["job"],
    &["psalms", "psalm", "ps", "psa", "pss"],
    &["proverbs", "prov", "pro", "prv"],
    &["ecclesiastes", "eccles", "eccl", "ecc"],
    &[
        "song of solomon",
        "song of songs",
        "songs of solomon",
        "song of sol",
    ],
    &["isaiah", "isa"],
    &["jeremiah", "jer"],
    &["lamentations", "lam"],
    &["ezekiel", "ezek", "eze"],
    &["daniel", "dan"],
    &["hosea", "hos"],
    &["joel"],
    &["amos"],
    &["obadiah", "obad"],
    &["jonah", "jon"],
    &["micah", "mic"],
    &["nahum", "nah"],
    &["habakkuk", "hab"],
    &["zephaniah", "zeph", "zep"],
    &["haggai", "hag"],
    &["zechariah", "zech", "zec"],
    &["malachi", "mal"],
    &["matthew", "mathew", "matt", "mt"],
    &["mark", "mrk", "mk"],
    &["luke", "luk", "lk"],
    &["john", "jn"],
    &["acts", "act"],
    &["romans", "rom"],
    &["1 corinthians", "1 cor"],
    &["2 corinthians", "2 cor"],
    &["galatians", "gal"],
    &["ephesians", "eph"],
    &["philippians", "phil", "php"],
    &["colossians", "col"],
    &["1 thessalonians", "1 thess", "1 thes"],
    &["2 thessalonians", "2 thess", "2 thes"],
    &["1 timothy", "1 tim"],
    &["2 timothy", "2 tim"],
    &["titus", "tit"],
    &["philemon", "philem", "phm"],
    &["hebrews", "heb"],
    &["james", "jas"],
    &["1 peter", "1 pet"],
    &["2 peter", "2 pet"],
    &["1 john", "1 jn"],
    &["2 john", "2 jn"],
    &["3 john", "3 jn"],
    &["jude"],
    &["revelation", "revelations", "rev"],
];

/// Swahili names and abbreviations, same order. Names already in `ALIASES` ("ezra") are left out.
const SW_ALIASES: [&[&str]; 66] = [
    &["mwanzo", "mw"],
    &["kutoka", "kut"],
    &["walawi", "wal"],
    &["hesabu", "hes"],
    &["kumbukumbu la torati", "kumbukumbu", "kum"],
    &["yoshua", "yos"],
    &["waamuzi", "amu"],
    &["ruthu"],
    &["1 samweli"],
    &["2 samweli"],
    &["1 wafalme", "1 fal"],
    &["2 wafalme", "2 fal"],
    &["1 mambo ya nyakati", "1 nya"],
    &["2 mambo ya nyakati", "2 nya"],
    &[],
    &["nehemia"],
    &["esta", "ester"],
    &["ayubu", "ayu"],
    &["zaburi", "zab"],
    &["methali", "mit"],
    &["mhubiri", "mhu"],
    &["wimbo ulio bora", "wimbo", "wim"],
    &["isaya"],
    &["yeremia", "yer"],
    &["maombolezo", "omb"],
    &["ezekieli"],
    &["danieli"],
    &[],
    &["yoeli", "yoe"],
    &["amosi", "amo"],
    &["obadia", "oba"],
    &["yona", "yon"],
    &["mika", "mik"],
    &["nahumu"],
    &["habakuki"],
    &["sefania", "sef"],
    &["hagai"],
    &["zekaria", "zek"],
    &["malaki"],
    &["mathayo"],
    &["marko"],
    &["luka"],
    &["yohana", "yn"],
    &["matendo ya mitume", "matendo", "mdo"],
    &["warumi", "rum"],
    &["1 wakorintho", "1 kor"],
    &["2 wakorintho", "2 kor"],
    &["wagalatia"],
    &["waefeso", "efe"],
    &["wafilipi", "flp"],
    &["wakolosai", "kol"],
    &["1 wathesalonike", "1 the"],
    &["2 wathesalonike", "2 the"],
    &["1 timotheo"],
    &["2 timotheo"],
    &["tito"],
    &["filemoni", "flm"],
    &["waebrania", "ebr"],
    &["yakobo", "yak"],
    &["1 petro"],
    &["2 petro"],
    &["1 yohana", "1 yn"],
    &["2 yohana", "2 yn"],
    &["3 yohana", "3 yn"],
    &["yuda", "yud"],
    &["ufunuo wa yohana", "ufunuo", "ufu"],
];

static INDEX: LazyLock<HashMap<&'static str, u8>> = LazyLock::new(|| {
    ALIASES
        .iter()
        .chain(&SW_ALIASES)
        .zip((1u8..=66).cycle())
        .flat_map(|(names, n)| names.iter().map(move |&name| (name, n)))
        .collect()
});

pub(crate) fn lookup(key: &str) -> Option<Book> {
    INDEX.get(key).and_then(|&n| Book::new(n))
}

#[cfg(test)]
pub(crate) fn all() -> impl Iterator<Item = (&'static str, usize)> {
    ALIASES
        .iter()
        .chain(&SW_ALIASES)
        .enumerate()
        .map(|(i, names)| (i % 66, names))
        .flat_map(|(i, names)| names.iter().map(move |&n| (n, i)))
}
