mod book;
pub mod song;
pub mod theme;

pub use book::{Book, Lang};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Inclusive verse range; a single verse has `start == end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerseRange {
    pub start: u16,
    /// `u16::MAX` runs to the end of the chapter it falls in.
    pub end: u16,
    /// The chapter the range ends in when it crosses chapters ("John 3:16-4:2").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_chapter: Option<u16>,
}

/// A scripture reference: a whole chapter (`verses: None`), verses of one chapter, or a range that
/// ends in a later chapter (`VerseRange::end_chapter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageRef {
    pub book: Book,
    pub chapter: u16,
    pub verses: Option<VerseRange>,
}

impl fmt::Display for PassageRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label(false, Lang::En))
    }
}

impl PassageRef {
    /// "John 3:16" (Yohana 3:16 in Swahili), with the book abbreviated when `short`.
    pub fn label(&self, short: bool, lang: Lang) -> String {
        let book = if short {
            self.book.short_name_in(lang)
        } else {
            self.book.name_in(lang)
        };
        let mut out = format!("{book} {}", self.chapter);
        match self.verses {
            None => {}
            Some(VerseRange {
                start: 1,
                end: u16::MAX,
                end_chapter: Some(c),
            }) => {
                out.push_str(&format!("-{c}"));
            }
            Some(VerseRange {
                start,
                end,
                end_chapter: Some(c),
            }) if end == u16::MAX => {
                out.push_str(&format!(":{start}-{c}"));
            }
            Some(VerseRange {
                start,
                end,
                end_chapter: Some(c),
            }) => {
                out.push_str(&format!(":{start}-{c}:{end}"));
            }
            Some(v) if v.start == v.end => out.push_str(&format!(":{}", v.start)),
            Some(v) => out.push_str(&format!(":{}-{}", v.start, v.end)),
        }
        out
    }
}

/// What a `ServiceItem::Media` plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// A file in the media folder.
    Image,
    /// A file in the media folder; the output plays it with sound.
    Video,
    /// A file in the media folder or a stream URL (radio); plays on the operator's speakers.
    Audio,
    /// A YouTube link or video id, shown in an embedded player.
    Youtube,
    /// Any web page, shown in a frame.
    Web,
    /// The operator's main display, captured a few times a second.
    Screen,
}

/// Where a box's text sits horizontally.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

/// A text box on a slide. Position and size are per-mille of the screen (0..=1000 across and down) and
/// `size` is the font size in per-mille of the screen height, so every output draws the same picture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideBox {
    pub text: String,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub size: u16,
    /// `#rrggbb`; `None`: the theme's text colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub align: Align,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// One slide of a `ServiceItem::Deck`: text, an image, or both (the text over the image). With `boxes`
/// the slide is laid out by hand and `text` is ignored; `color` fills behind the image and text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSlide {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<SlideBox>,
}

pub const MAX_SLIDES: usize = 500;
pub const MAX_BOXES: usize = 20;
const MAX_SLIDE_TEXT: usize = 5000;

impl DeckSlide {
    /// What the outline and search show: the box texts, or the plain text.
    pub fn plain_text(&self) -> String {
        if self.boxes.is_empty() {
            return self.text.clone();
        }
        let texts: Vec<&str> = self
            .boxes
            .iter()
            .map(|b| b.text.as_str())
            .filter(|t| !t.trim().is_empty())
            .collect();
        texts.join("\n")
    }
}

/// Refuses slides an output could not draw safely: colours end up in CSS, so only `#rrggbb` passes.
pub fn validate_slides(slides: &[DeckSlide]) -> Result<(), String> {
    use theme::is_hex_color;
    if slides.len() > MAX_SLIDES {
        return Err(format!("at most {MAX_SLIDES} slides"));
    }
    for s in slides {
        if s.boxes.len() > MAX_BOXES {
            return Err(format!("at most {MAX_BOXES} text boxes per slide"));
        }
        if s.text.len() > MAX_SLIDE_TEXT {
            return Err("a slide's text is too long".into());
        }
        if s.color.as_deref().is_some_and(|c| !is_hex_color(c)) {
            return Err("slide colour must look like #rrggbb".into());
        }
        for b in &s.boxes {
            if b.text.len() > MAX_SLIDE_TEXT {
                return Err("a text box is too long".into());
            }
            if b.color.as_deref().is_some_and(|c| !is_hex_color(c)) {
                return Err("text colour must look like #rrggbb".into());
            }
            let inside = |a: u16, len: u16| len >= 20 && u32::from(a) + u32::from(len) <= 1000;
            if !inside(b.x, b.w) || !inside(b.y, b.h) {
                return Err("a text box must fit inside the slide".into());
            }
            if !(10..=500).contains(&b.size) {
                return Err("text size must be 10-500".into());
            }
        }
    }
    Ok(())
}

/// Upper bound for verses per slide, global or per passage.
pub const MAX_VERSES_PER_SLIDE: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServiceItem {
    /// `title` is a copy of the library song's title so a service can be listed without lookups.
    Song {
        id: i64,
        title: String,
        /// A library theme used instead of the active one while this item is on screen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<i64>,
        /// A cue for the stage monitor while this item is live.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    Passage {
        #[serde(flatten)]
        passage: PassageRef,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<i64>,
        /// Verses per slide for this passage instead of the global setting.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        verses_per_slide: Option<usize>,
        /// Bible translation for this passage instead of the library's chosen one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        translation: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    /// One image, video, sound, web page, YouTube video or screen share. `src` is a path in the media
    /// folder, or a URL for audio streams, YouTube and web pages.
    Media {
        title: String,
        media: MediaKind,
        src: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    /// A custom slide show typed in or imported from PowerPoint or PDF.
    // shortcut: decks live inside the service (not a shared library), so reusing one in another service copies it.
    Deck {
        title: String,
        slides: Vec<DeckSlide>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        theme: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
}

impl ServiceItem {
    pub fn song(id: i64, title: impl Into<String>) -> Self {
        Self::Song {
            id,
            title: title.into(),
            theme: None,
            notes: None,
        }
    }

    pub fn passage(passage: PassageRef) -> Self {
        Self::Passage {
            passage,
            theme: None,
            verses_per_slide: None,
            translation: None,
            notes: None,
        }
    }

    pub fn theme(&self) -> Option<i64> {
        match self {
            Self::Song { theme, .. }
            | Self::Passage { theme, .. }
            | Self::Media { theme, .. }
            | Self::Deck { theme, .. } => *theme,
        }
    }

    pub fn set_theme(&mut self, new: Option<i64>) {
        match self {
            Self::Song { theme, .. }
            | Self::Passage { theme, .. }
            | Self::Media { theme, .. }
            | Self::Deck { theme, .. } => *theme = new,
        }
    }

    pub fn notes(&self) -> Option<&str> {
        match self {
            Self::Song { notes, .. }
            | Self::Passage { notes, .. }
            | Self::Media { notes, .. }
            | Self::Deck { notes, .. } => notes.as_deref(),
        }
    }

    pub fn set_notes(&mut self, new: Option<String>) {
        match self {
            Self::Song { notes, .. }
            | Self::Passage { notes, .. }
            | Self::Media { notes, .. }
            | Self::Deck { notes, .. } => *notes = new,
        }
    }

    /// This passage's own verses per slide; `None` for the global setting, and for songs.
    pub fn verses_per_slide(&self) -> Option<usize> {
        match self {
            Self::Passage {
                verses_per_slide, ..
            } => *verses_per_slide,
            _ => None,
        }
    }

    /// Sets the passage's own verses per slide; false (nothing changed) for a song.
    pub fn set_verses_per_slide(&mut self, new: Option<usize>) -> bool {
        match self {
            Self::Passage {
                verses_per_slide, ..
            } => {
                *verses_per_slide = new;
                true
            }
            _ => false,
        }
    }

    /// This passage's own translation; `None` for the library's choice, and for songs.
    pub fn translation(&self) -> Option<&str> {
        match self {
            Self::Passage { translation, .. } => translation.as_deref(),
            _ => None,
        }
    }

    /// Sets the passage's own translation; false (nothing changed) for a song.
    pub fn set_translation(&mut self, new: Option<String>) -> bool {
        match self {
            Self::Passage { translation, .. } => {
                *translation = new;
                true
            }
            _ => false,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Song { title, .. } | Self::Media { title, .. } | Self::Deck { title, .. } => {
                title.clone()
            }
            Self::Passage { passage, .. } => passage.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Service {
    pub name: String,
    pub items: Vec<ServiceItem>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canon_has_1189_chapters() {
        assert_eq!(
            Book::all().map(|b| u32::from(b.chapters())).sum::<u32>(),
            1189
        );
    }

    #[test]
    fn display_forms() {
        let john = Book::new(43).unwrap();
        let p = |verses| PassageRef {
            book: john,
            chapter: 3,
            verses,
        };
        assert_eq!(p(None).to_string(), "John 3");
        assert_eq!(
            p(Some(VerseRange {
                start: 16,
                end: 16,
                end_chapter: None
            }))
            .to_string(),
            "John 3:16"
        );
        assert_eq!(
            p(Some(VerseRange {
                start: 16,
                end: 18,
                end_chapter: None
            }))
            .to_string(),
            "John 3:16-18"
        );
    }

    #[test]
    fn item_labels() {
        let p = PassageRef {
            book: Book::new(19).unwrap(),
            chapter: 23,
            verses: None,
        };
        assert_eq!(ServiceItem::passage(p).label(), "Psalms 23");
        assert_eq!(
            ServiceItem::song(1, "Amazing Grace").label(),
            "Amazing Grace"
        );
    }

    #[test]
    fn items_saved_before_item_themes_still_load_and_themes_round_trip() {
        let old = r#"{"kind":"passage","book":19,"chapter":23,"verses":null}"#;
        let item: ServiceItem = serde_json::from_str(old).unwrap();
        assert_eq!(item.theme(), None);
        assert_eq!(serde_json::to_string(&item).unwrap(), old);
        let mut item = item;
        item.set_theme(Some(3));
        let json = serde_json::to_string(&item).unwrap();
        assert_eq!(serde_json::from_str::<ServiceItem>(&json).unwrap(), item);
        assert!(json.ends_with(r#""theme":3}"#));
    }

    #[test]
    fn a_passage_keeps_its_own_verses_per_slide_and_songs_have_none() {
        let mut item: ServiceItem = serde_json::from_str(
            r#"{"kind":"passage","book":19,"chapter":23,"verses":null,"theme":3}"#,
        )
        .unwrap();
        assert_eq!(item.verses_per_slide(), None);
        assert!(item.set_verses_per_slide(Some(4)));
        let json = serde_json::to_string(&item).unwrap();
        assert!(
            json.ends_with(r#""theme":3,"verses_per_slide":4}"#),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<ServiceItem>(&json).unwrap(), item);
        let mut song = ServiceItem::song(1, "x");
        assert!(!song.set_verses_per_slide(Some(2)));
        assert_eq!(song.verses_per_slide(), None);
    }

    #[test]
    fn deserializing_an_invalid_book_is_rejected() {
        assert!(serde_json::from_str::<Book>("0").is_err());
        assert!(serde_json::from_str::<Book>("67").is_err());
        assert_eq!(serde_json::from_str::<Book>("43").unwrap().name(), "John");
    }
}
