//! Imports the real KJV file shipped in `data/bibles` and spot-checks it.

use showcore_model::{Book, PassageRef, Service, ServiceItem, VerseRange};
use showcore_protocol::{LiveState, OnScreen};
use showcore_store::Library;
use std::path::Path;

#[test]
fn kjv_word_search_finds_verses_in_book_order() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bibles/KJV.xml");
    let mut lib = Library::open_in_memory().unwrap();
    lib.import_bible_xml("KJV", &std::fs::read_to_string(path).unwrap())
        .unwrap();
    let hits = lib.search_verses("KJV", "WHOSOEVER believeth", 30).unwrap();
    let labels: Vec<_> = hits.iter().map(|h| h.label.as_str()).collect();
    assert!(labels.contains(&"John 3:16"), "{labels:?}");
    assert!(labels.windows(2).all(|w| w[0] != w[1]));
    assert_eq!(lib.search_verses("KJV", "believeth", 2).unwrap().len(), 2);
    assert!(lib.search_verses("KJV", "100%_", 5).unwrap().is_empty());
    assert!(lib.search_verses("KJV", "  ", 5).unwrap().is_empty());
}

#[test]
fn kjv_imports_completely_and_resolves_known_verses() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bibles/KJV.xml");
    let xml = std::fs::read_to_string(path).unwrap();
    let mut lib = Library::open_in_memory().unwrap();
    assert_eq!(lib.import_bible_xml("KJV", &xml).unwrap(), 31_102);

    let verse = |book, chapter, v| PassageRef {
        book: Book::new(book).unwrap(),
        chapter,
        verses: Some(VerseRange {
            start: v,
            end: v,
            end_chapter: None,
        }),
    };
    let text = |p| lib.verses("KJV", &p).unwrap().remove(0).text;
    assert_eq!(
        text(verse(43, 3, 16)),
        "For God so loved the world, that he gave his only begotten Son, that whosoever believeth in him should not perish, but have everlasting life."
    );
    assert!(text(verse(1, 1, 1)).starts_with("In the beginning God created"));
    assert!(text(verse(66, 22, 21)).starts_with("The grace of our Lord Jesus Christ"));

    let psalm_119 = PassageRef {
        book: Book::new(19).unwrap(),
        chapter: 119,
        verses: None,
    };
    assert_eq!(lib.verses("KJV", &psalm_119).unwrap().len(), 176);
    assert_eq!(
        lib.slide_count("KJV", &ServiceItem::passage(psalm_119))
            .unwrap(),
        176
    );
}

#[test]
fn web_imports_completely_and_the_translation_choice_sticks() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bibles");
    let mut lib = Library::open_in_memory().unwrap();
    for name in ["KJV", "WEB"] {
        let xml = std::fs::read_to_string(dir.join(format!("{name}.xml"))).unwrap();
        assert_eq!(lib.import_bible_xml(name, &xml).unwrap(), 31_102, "{name}");
    }
    assert_eq!(lib.translations().unwrap(), ["KJV", "WEB"]);
    assert_eq!(lib.translation().unwrap(), "KJV");

    lib.set_translation("WEB").unwrap();
    assert_eq!(lib.translation().unwrap(), "WEB");
    assert!(lib.set_translation("NIV").is_err());
    assert_eq!(lib.translation().unwrap(), "WEB");

    let john_3_16 = PassageRef {
        book: Book::new(43).unwrap(),
        chapter: 3,
        verses: Some(VerseRange {
            start: 16,
            end: 16,
            end_chapter: None,
        }),
    };
    assert!(
        lib.verses("WEB", &john_3_16).unwrap()[0]
            .text
            .starts_with("For God so loved the world")
    );
}

#[test]
fn a_passage_with_its_own_translation_ignores_the_library_one() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bibles");
    let mut lib = Library::open_in_memory().unwrap();
    for name in ["KJV", "WEB"] {
        let xml = std::fs::read_to_string(dir.join(format!("{name}.xml"))).unwrap();
        lib.import_bible_xml(name, &xml).unwrap();
    }
    let john = PassageRef {
        book: Book::new(43).unwrap(),
        chapter: 3,
        verses: Some(VerseRange {
            start: 16,
            end: 16,
            end_chapter: None,
        }),
    };
    let mut item = ServiceItem::passage(john);
    let service = |item: &ServiceItem| Service {
        name: "s".into(),
        items: vec![item.clone()],
    };
    let live = LiveState {
        on_screen: OnScreen::Item { index: 0 },
        slide: 0,
    };
    let shown = |item: &ServiceItem| {
        format!(
            "{:?}",
            lib.resolve("KJV", &service(item), &live).unwrap().frame
        )
    };
    assert!(shown(&item).contains("so loved"));
    assert!(!shown(&item).contains("one and only"));
    item.set_translation(Some("WEB".into()));
    assert!(shown(&item).contains("one and only"));
    item.set_translation(Some("NIV".into())); // not installed: the library's choice
    assert!(!shown(&item).contains("one and only"));
}

#[test]
fn indexed_word_search_matches_substrings_short_words_and_survives_reimport() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/bibles/KJV.xml");
    let xml = std::fs::read_to_string(path).unwrap();
    let mut lib = Library::open_in_memory().unwrap();
    lib.import_bible_xml("KJV", &xml).unwrap();
    fn labels(lib: &Library, q: &str) -> Vec<String> {
        lib.search_verses("KJV", q, 50_000)
            .unwrap()
            .into_iter()
            .map(|h| h.label)
            .collect()
    }
    // Inside a longer word, like the old LIKE scan.
    assert!(labels(&lib, "love").len() > labels(&lib, "loved").len());
    assert!(
        labels(&lib, "beloved")
            .iter()
            .all(|l| labels(&lib, "love").contains(l))
    );
    // A 2-letter word narrows a 3+-letter one; a query of only short words still works.
    let with_short = labels(&lib, "is a lamp");
    assert!(!with_short.is_empty() && with_short.len() <= labels(&lib, "lamp").len());
    assert!(!labels(&lib, "is").is_empty());
    // Quotes and operators are text, not FTS syntax.
    assert!(labels(&lib, "\"Jesus").len() <= labels(&lib, "Jesus").len());
    assert!(labels(&lib, "OR NOT AND*").is_empty());
    // Re-importing replaces the index rows instead of doubling them.
    let before = labels(&lib, "whosoever believeth");
    lib.import_bible_xml("KJV", &xml).unwrap();
    assert_eq!(labels(&lib, "whosoever believeth"), before);
    let start = std::time::Instant::now();
    for _ in 0..10 {
        lib.search_verses("KJV", "faith hope", 30).unwrap();
    }
    eprintln!("indexed search: {:?} per query", start.elapsed() / 10);
}
