//! Wire types shared by every client of the engine (UI, remote, MIDI/OSC/REST, voice).

use serde::{Deserialize, Serialize};
use showcore_model::{
    DeckSlide, MediaKind, PassageRef, Service, ServiceItem, SlideBox, theme::Theme,
};

/// What the audience output is showing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OnScreen {
    #[default]
    Blank,
    /// Index into the current service's items.
    Item { index: usize },
    /// A passage shown outside the service order (e.g. confirmed from voice detection).
    Passage(PassageRef),
    /// A countdown to this Unix time (ms); the output draws the ticking clock.
    Countdown { ends_at_ms: u64 },
    /// A countdown or stopwatch the operator can pause.
    Timer(Timer),
}

/// A timer both ways: `up` counts elapsed time, otherwise `total_ms` counts down to zero. Outputs
/// work out the time shown from `started_at_ms` (or `paused_ms`, the elapsed time at the pause).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    pub up: bool,
    pub total_ms: u64,
    pub started_at_ms: u64,
    pub paused_ms: Option<u64>,
}

impl Timer {
    pub fn elapsed_ms(&self, now_ms: u64) -> u64 {
        self.paused_ms
            .unwrap_or_else(|| now_ms.saturating_sub(self.started_at_ms))
    }

    pub fn paused(self, now_ms: u64) -> Self {
        Self {
            paused_ms: Some(self.elapsed_ms(now_ms)),
            ..self
        }
    }

    pub fn resumed(self, now_ms: u64) -> Self {
        Self {
            started_at_ms: now_ms.saturating_sub(self.elapsed_ms(now_ms)),
            paused_ms: None,
            ..self
        }
    }
}

/// What an output plays or shows besides text. Outputs draw it from `src` and the playback fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameMedia {
    pub kind: MediaKind,
    pub src: String,
    /// Video and audio: playback is paused. Flipped by the operator's play/pause button.
    pub paused: bool,
    /// Bumped by "restart" so an output seeks to the start.
    pub seq: u32,
}

/// An audience poll with the tally so far.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollView {
    pub question: String,
    pub options: Vec<(String, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveState {
    pub on_screen: OnScreen,
    /// Which slide of `on_screen` is showing (one verse of a passage); 0 for single-slide items.
    pub slide: usize,
}

/// One line of audience-facing text; `number` is a verse number for scripture.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameLine {
    pub number: Option<u16>,
    /// The whole line as plain text, whatever its colours.
    pub text: String,
    /// The same text cut into coloured runs; empty when the line is all in the theme's colour.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Run>,
}

/// A stretch of a line in its own `#rrggbb` colour (`None`: the theme's).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    pub color: Option<String>,
}

/// One pen stroke drawn over the output. Points are per-mille of the screen (0..=1000 across and
/// down) so any output size draws the same picture; `width` is per-mille of the screen width.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stroke {
    pub color: String,
    pub width: u16,
    pub points: Vec<[u16; 2]>,
}

/// A second Bible translation of the passage on screen (or a song's translated lines), drawn under the first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameBlock {
    pub title: String,
    pub lines: Vec<FrameLine>,
}

/// What fills the screen behind the text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Backdrop {
    /// The active theme's background.
    #[default]
    Theme,
    /// Chroma-key green, for a switcher that keys it out.
    Green,
    /// Nothing: a transparent page, for an OBS browser source.
    Transparent,
    /// A plain `#rrggbb`.
    Color(String),
}

/// How the audience output is dressed, whatever is live. The operator's quick toggles; saved in the library.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Text sits in the bottom third instead of filling the screen.
    pub lower_third: bool,
    pub backdrop: Backdrop,
    /// A second translation shown under the first for the same verses.
    pub second_translation: Option<String>,
    /// "Gen 1:1" instead of "Genesis 1:1".
    pub short_book_names: bool,
    /// Leave "(KJV)" off the reference.
    pub hide_version: bool,
    /// Song lyrics in capitals.
    pub upper_songs: bool,
    /// Leave a song's translation off the screen.
    pub hide_song_translation: bool,
}

impl Look {
    pub fn validate(&self) -> Result<(), String> {
        if let Backdrop::Color(c) = &self.backdrop
            && !(c.len() == 7
                && c.starts_with('#')
                && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("backdrop colour must look like #rrggbb".into());
        }
        Ok(())
    }
}

/// Resolved, ready-to-draw content for an output. `Frame::default()` is no text on the default theme.
/// Produced by the host from `LiveState` plus library content; outputs need nothing else.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub title: Option<String>,
    pub lines: Vec<FrameLine>,
    /// Always present: a blank frame still shows the theme's background.
    pub theme: Theme,
    /// Unix time (ms) a countdown ends at; outputs draw the remaining time instead of text.
    pub countdown_to: Option<u64>,
    /// A line drawn over the bottom of every output (e.g. a nursery call), whatever is live.
    pub alert: Option<String>,
    /// Draw the text in the bottom third (see `Look::lower_third`).
    pub lower_third: bool,
    /// Draw no background at all (see `Backdrop::Transparent`).
    pub transparent: bool,
    pub second: Option<FrameBlock>,
    /// Operator annotations, drawn over everything else.
    pub ink: Vec<Stroke>,
    pub media: Option<FrameMedia>,
    /// A slide laid out by hand: outputs draw these instead of `lines` (which hold their text).
    pub boxes: Vec<SlideBox>,
    /// A plain `#rrggbb` behind everything, instead of the theme's background.
    pub fill: Option<String>,
    pub timer: Option<Timer>,
    pub poll: Option<PollView>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    SetService(Service),
    /// Appends to the running order without touching what is on screen.
    AddItem(ServiceItem),
    RemoveItem {
        index: usize,
    },
    /// `to` is the item's index after the move. What is live keeps following the same item.
    MoveItem {
        from: usize,
        to: usize,
    },
    /// Shows the item with this library theme instead of the active one (`None`: the active one).
    /// An id that no longer exists falls back to the active theme when drawn.
    SetItemTheme {
        index: usize,
        theme: Option<i64>,
    },
    /// Gives a passage its own verses per slide (`None`: the global setting). The index must hold a passage.
    SetItemVersesPerSlide {
        index: usize,
        count: Option<usize>,
    },
    /// Gives a passage its own Bible translation (`None`: the library's choice). The index must hold a passage.
    SetItemTranslation {
        index: usize,
        translation: Option<String>,
    },
    /// Replaces the title and slides of a deck (the slide editor's save). The index must hold a deck.
    SetDeck {
        index: usize,
        title: String,
        slides: Vec<DeckSlide>,
    },
    /// Sets the stage-monitor cue of an item; blank text clears it.
    SetItemNotes {
        index: usize,
        notes: String,
    },
    /// Renames the service (surrounding whitespace is dropped; an empty name is refused).
    RenameService {
        name: String,
    },
    /// Empties the running order; an ad-hoc passage on screen stays up.
    ClearService,
    /// Takes back the latest edit to the service (add, remove, clear, move, theme, verses per slide, rename). Nothing to undo: no-op.
    Undo,
    /// Updates the cached title of every service item for this library song.
    RenameSong {
        id: i64,
        title: String,
    },
    Goto {
        index: usize,
    },
    /// Jumps to a slide of the item that is on screen.
    GotoSlide {
        slide: usize,
    },
    Next,
    Prev,
    Clear,
    ShowPassage(PassageRef),
    ShowCountdown {
        ends_at_ms: u64,
    },
    ShowTimer(Timer),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    ServiceChanged(Service),
    LiveChanged(LiveState),
}

#[cfg(test)]
mod tests {
    use super::*;
    use showcore_model::{Book, VerseRange};

    #[test]
    fn command_json_shape_is_stable() {
        let cmd = Command::ShowPassage(PassageRef {
            book: Book::new(43).unwrap(),
            chapter: 3,
            verses: Some(VerseRange {
                start: 16,
                end: 16,
                end_chapter: None,
            }),
        });
        let json = serde_json::to_string(&cmd).unwrap();
        assert_eq!(
            json,
            r#"{"type":"show_passage","book":43,"chapter":3,"verses":{"start":16,"end":16}}"#
        );
        assert_eq!(serde_json::from_str::<Command>(&json).unwrap(), cmd);
        assert_eq!(
            serde_json::from_str::<Command>(r#"{"type":"next"}"#).unwrap(),
            Command::Next
        );
    }

    #[test]
    fn item_commands_use_flat_snake_case_json() {
        for (cmd, json) in [
            (
                Command::AddItem(ServiceItem::song(7, "Grace")),
                r#"{"type":"add_item","kind":"song","id":7,"title":"Grace"}"#,
            ),
            (
                Command::RemoveItem { index: 2 },
                r#"{"type":"remove_item","index":2}"#,
            ),
            (
                Command::MoveItem { from: 0, to: 3 },
                r#"{"type":"move_item","from":0,"to":3}"#,
            ),
            (Command::ClearService, r#"{"type":"clear_service"}"#),
            (Command::Undo, r#"{"type":"undo"}"#),
            (
                Command::SetItemTheme {
                    index: 1,
                    theme: Some(4),
                },
                r#"{"type":"set_item_theme","index":1,"theme":4}"#,
            ),
            (
                Command::SetItemVersesPerSlide {
                    index: 1,
                    count: Some(3),
                },
                r#"{"type":"set_item_verses_per_slide","index":1,"count":3}"#,
            ),
            (
                Command::SetItemNotes {
                    index: 1,
                    notes: "Slow".into(),
                },
                r#"{"type":"set_item_notes","index":1,"notes":"Slow"}"#,
            ),
            (
                Command::AddItem(ServiceItem::Passage {
                    passage: PassageRef {
                        book: Book::new(43).unwrap(),
                        chapter: 3,
                        verses: None,
                    },
                    theme: Some(2),
                    verses_per_slide: None,
                    translation: None,
                    notes: None,
                }),
                r#"{"type":"add_item","kind":"passage","book":43,"chapter":3,"verses":null,"theme":2}"#,
            ),
            (
                Command::RenameService {
                    name: "Easter".into(),
                },
                r#"{"type":"rename_service","name":"Easter"}"#,
            ),
            (
                Command::GotoSlide { slide: 4 },
                r#"{"type":"goto_slide","slide":4}"#,
            ),
            (
                Command::RenameSong {
                    id: 1,
                    title: "x".into(),
                },
                r#"{"type":"rename_song","id":1,"title":"x"}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&cmd).unwrap(), json);
            assert_eq!(serde_json::from_str::<Command>(json).unwrap(), cmd);
        }
    }

    #[test]
    fn frame_json_shape_is_stable() {
        let frame = Frame {
            title: Some("John 3:16 (KJV)".into()),
            lines: vec![FrameLine {
                number: Some(16),
                text: "For God so loved".into(),
                runs: vec![],
            }],
            theme: Theme::default(),
            countdown_to: None,
            alert: None,
            lower_third: false,
            transparent: false,
            second: None,
            ink: vec![],
            media: None,
            boxes: vec![],
            fill: None,
            timer: None,
            poll: None,
        };
        assert_eq!(
            serde_json::to_string(&frame).unwrap(),
            r##"{"title":"John 3:16 (KJV)","lines":[{"number":16,"text":"For God so loved"}],"theme":{"name":"Default","font":"Georgia, serif","text_color":"#ffffff","background":{"kind":"color","value":"#000000"},"dim":0,"text_size":100},"countdown_to":null,"alert":null,"lower_third":false,"transparent":false,"second":null,"ink":[],"media":null,"boxes":[],"fill":null,"timer":null,"poll":null}"##
        );
    }

    #[test]
    fn a_paused_timer_keeps_its_time_and_resuming_continues_from_it() {
        let t = Timer {
            up: false,
            total_ms: 60_000,
            started_at_ms: 1_000,
            paused_ms: None,
        };
        assert_eq!(t.elapsed_ms(4_000), 3_000);
        let p = t.paused(4_000);
        assert_eq!(p.elapsed_ms(99_000), 3_000);
        let r = p.resumed(100_000);
        assert_eq!(r.paused_ms, None);
        assert_eq!(r.elapsed_ms(102_000), 5_000);
    }
}
