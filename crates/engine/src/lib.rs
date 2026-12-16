//! Single-writer state machine: `Command` in, `Event`s out. No I/O, no UI.
//! Wrap in a tokio task when the first client needs concurrency.

use showcore_model::{MAX_VERSES_PER_SLIDE, Service, ServiceItem, validate_slides};
use showcore_protocol::{Command, Event, LiveState, OnScreen};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineError {
    OutOfRange { index: usize, len: usize },
    EmptyName,
    NotAPassage { index: usize },
    BadVerseCount(usize),
    NotADeck { index: usize },
    BadSlides(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange { index, len } => {
                write!(f, "item {index} out of range (service has {len})")
            }
            Self::EmptyName => write!(f, "a service needs a name"),
            Self::NotAPassage { index } => write!(f, "item {index} is not a passage"),
            Self::NotADeck { index } => write!(f, "item {index} is not a slide deck"),
            Self::BadSlides(why) => write!(f, "{why}"),
            Self::BadVerseCount(n) => {
                write!(f, "{n} verses per slide; must be 1-{MAX_VERSES_PER_SLIDE}")
            }
        }
    }
}

impl std::error::Error for EngineError {}

/// Edits kept for `Undo`; the oldest is forgotten beyond this.
const UNDO_DEPTH: usize = 20;

/// Items taken out by one removal, with the index each had, ascending.
type Removal = Vec<(usize, ServiceItem)>;

/// How to take back one edit. Undo is strictly newest-first, so the service is always exactly as the
/// edit left it and the indexes here are still right.
#[derive(Debug)]
enum Undo {
    Added,
    Removed(Removal),
    Moved { from: usize, to: usize },
    Theme { index: usize, old: Option<i64> },
    Verses { index: usize, old: Option<usize> },
    Notes { index: usize, old: Option<String> },
    Deck { index: usize, old: ServiceItem },
    Translation { index: usize, old: Option<String> },
    Renamed(String),
}

#[derive(Debug, Default)]
pub struct Engine {
    service: Service,
    live: LiveState,
    /// Newest last. Not saved: it is forgotten when another service is opened.
    undo: Vec<Undo>,
}

impl Engine {
    pub fn service(&self) -> &Service {
        &self.service
    }

    pub fn live(&self) -> &LiveState {
        &self.live
    }

    /// How many edits `Undo` can still take back.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// Events are returned only when state actually changed.
    ///
    /// `slides` says how many slides an item has (verses of a passage, say); the engine knows
    /// nothing about content. Next/Prev step through an item's slides before leaving it.
    pub fn apply(
        &mut self,
        cmd: Command,
        slides: impl Fn(&ServiceItem) -> usize,
    ) -> Result<Vec<Event>, EngineError> {
        let len = self.service.items.len();
        let LiveState { on_screen, slide } = self.live.clone();
        match cmd {
            Command::SetService(service) => {
                let changed = Event::ServiceChanged(service.clone());
                self.service = service;
                self.live = LiveState::default();
                self.undo.clear();
                Ok(vec![changed, Event::LiveChanged(self.live.clone())])
            }
            Command::AddItem(item) => {
                self.keep(Undo::Added);
                self.service.items.push(item);
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::RemoveItem { index } if index >= len => {
                Err(EngineError::OutOfRange { index, len })
            }
            Command::RemoveItem { index } => {
                self.keep(Undo::Removed(vec![(
                    index,
                    self.service.items[index].clone(),
                )]));
                Ok(self.edit_items(
                    |items| {
                        items.remove(index);
                    },
                    |i| match i.cmp(&index) {
                        std::cmp::Ordering::Less => Some(i),
                        std::cmp::Ordering::Equal => None,
                        std::cmp::Ordering::Greater => Some(i - 1),
                    },
                ))
            }
            Command::MoveItem { from, to } if from.max(to) >= len => Err(EngineError::OutOfRange {
                index: from.max(to),
                len,
            }),
            Command::MoveItem { from, to } if from == to => Ok(vec![]),
            Command::MoveItem { from, to } => {
                self.keep(Undo::Moved { from, to });
                Ok(self.move_item(from, to))
            }
            Command::SetItemTheme { index, .. } if index >= len => {
                Err(EngineError::OutOfRange { index, len })
            }
            Command::SetItemTheme { index, theme } => {
                let item = &mut self.service.items[index];
                if item.theme() == theme {
                    return Ok(vec![]);
                }
                let old = item.theme();
                item.set_theme(theme);
                self.keep(Undo::Theme { index, old });
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::SetItemVersesPerSlide { index, .. } if index >= len => {
                Err(EngineError::OutOfRange { index, len })
            }
            Command::SetItemVersesPerSlide { index, count } => {
                let item = &mut self.service.items[index];
                if !matches!(item, ServiceItem::Passage { .. }) {
                    return Err(EngineError::NotAPassage { index });
                }
                if count.is_some_and(|n| !(1..=MAX_VERSES_PER_SLIDE).contains(&n)) {
                    return Err(EngineError::BadVerseCount(count.unwrap_or_default()));
                }
                if item.verses_per_slide() == count {
                    return Ok(vec![]);
                }
                let old = item.verses_per_slide();
                item.set_verses_per_slide(count);
                self.keep(Undo::Verses { index, old });
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::SetItemTranslation { index, .. } if index >= len => {
                Err(EngineError::OutOfRange { index, len })
            }
            Command::SetItemTranslation { index, translation } => {
                let translation = translation.filter(|t| !t.is_empty());
                let item = &mut self.service.items[index];
                if !matches!(item, ServiceItem::Passage { .. }) {
                    return Err(EngineError::NotAPassage { index });
                }
                if item.translation() == translation.as_deref() {
                    return Ok(vec![]);
                }
                let old = item.translation().map(str::to_string);
                item.set_translation(translation);
                self.keep(Undo::Translation { index, old });
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::SetDeck { index, .. } if index >= len => {
                Err(EngineError::OutOfRange { index, len })
            }
            Command::SetDeck {
                index,
                title,
                slides,
            } => {
                let ServiceItem::Deck {
                    title: old_title,
                    slides: old_slides,
                    ..
                } = &mut self.service.items[index]
                else {
                    return Err(EngineError::NotADeck { index });
                };
                validate_slides(&slides).map_err(EngineError::BadSlides)?;
                let title = title.trim();
                let title = if title.is_empty() {
                    old_title.as_str()
                } else {
                    title
                }
                .to_string();
                if *old_title == title && *old_slides == slides {
                    return Ok(vec![]);
                }
                let old = self.service.items[index].clone();
                if let ServiceItem::Deck {
                    title: t,
                    slides: s,
                    ..
                } = &mut self.service.items[index]
                {
                    *t = title;
                    *s = slides;
                }
                self.keep(Undo::Deck { index, old });
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::SetItemNotes { index, .. } if index >= len => {
                Err(EngineError::OutOfRange { index, len })
            }
            Command::SetItemNotes { index, notes } => {
                let notes = Some(notes.trim().to_string()).filter(|n| !n.is_empty());
                let item = &mut self.service.items[index];
                if item.notes().map(str::to_string) == notes {
                    return Ok(vec![]);
                }
                let old = item.notes().map(str::to_string);
                item.set_notes(notes);
                self.keep(Undo::Notes { index, old });
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::RenameService { name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err(EngineError::EmptyName);
                }
                if name == self.service.name {
                    return Ok(vec![]);
                }
                let old = std::mem::replace(&mut self.service.name, name.to_string());
                self.keep(Undo::Renamed(old));
                Ok(vec![Event::ServiceChanged(self.service.clone())])
            }
            Command::ClearService if len == 0 => Ok(vec![]),
            Command::ClearService => {
                self.keep(Undo::Removed(
                    self.service.items.iter().cloned().enumerate().collect(),
                ));
                Ok(self.edit_items(Vec::clear, |_| None))
            }
            Command::Undo => {
                let Some(entry) = self.undo.pop() else {
                    return Ok(vec![]);
                };
                Ok(match entry {
                    Undo::Added => self.edit_items(
                        |items| {
                            items.pop();
                        },
                        move |i| (i + 1 < len).then_some(i),
                    ),
                    Undo::Removed(removal) => {
                        let at: Vec<usize> = removal.iter().map(|(i, _)| *i).collect();
                        let landed = at.clone();
                        self.edit_items(
                            move |items| {
                                for (pos, (_, item)) in at.into_iter().zip(removal) {
                                    items.insert(pos, item);
                                }
                            },
                            // The live item moves down for every item put in front of it.
                            move |i| {
                                Some(
                                    landed
                                        .iter()
                                        .fold(i, |i, pos| if i >= *pos { i + 1 } else { i }),
                                )
                            },
                        )
                    }
                    Undo::Moved { from, to } => self.move_item(to, from),
                    Undo::Theme { index, old } => {
                        self.service.items[index].set_theme(old);
                        vec![Event::ServiceChanged(self.service.clone())]
                    }
                    Undo::Deck { index, old } => {
                        self.service.items[index] = old;
                        vec![Event::ServiceChanged(self.service.clone())]
                    }
                    Undo::Notes { index, old } => {
                        self.service.items[index].set_notes(old);
                        vec![Event::ServiceChanged(self.service.clone())]
                    }
                    Undo::Translation { index, old } => {
                        self.service.items[index].set_translation(old);
                        vec![Event::ServiceChanged(self.service.clone())]
                    }
                    Undo::Verses { index, old } => {
                        let before = self.items_slide_count(index, &slides);
                        self.service.items[index].set_verses_per_slide(old);
                        let after = self.items_slide_count(index, &slides);
                        let mut events = vec![Event::ServiceChanged(self.service.clone())];
                        if on_screen == (OnScreen::Item { index }) {
                            // shortcut: scales by slide counts, so it can be one slide off when verses do not divide evenly.
                            events.extend(
                                self.show(on_screen, (slide * after / before).min(after - 1)),
                            );
                        }
                        events
                    }
                    Undo::Renamed(name) => {
                        self.service.name = name;
                        vec![Event::ServiceChanged(self.service.clone())]
                    }
                })
            }
            Command::RenameSong { id, title } => {
                let mut changed = false;
                for item in &mut self.service.items {
                    if let ServiceItem::Song {
                        id: i, title: t, ..
                    } = item
                        && *i == id
                        && *t != title
                    {
                        t.clone_from(&title);
                        changed = true;
                    }
                }
                Ok(if changed {
                    vec![Event::ServiceChanged(self.service.clone())]
                } else {
                    vec![]
                })
            }
            Command::Goto { index } if index >= len => Err(EngineError::OutOfRange { index, len }),
            Command::Goto { index } => Ok(self.show(OnScreen::Item { index }, 0)),
            Command::GotoSlide { slide: target } => {
                let count = self.slide_count(&slides);
                if target >= count {
                    return Err(EngineError::OutOfRange {
                        index: target,
                        len: count,
                    });
                }
                Ok(self.show(on_screen, target))
            }
            Command::Next => Ok(match self.next_live(&slides) {
                Some(next) => self.show(next.on_screen, next.slide),
                None => vec![],
            }),
            Command::Prev if slide > 0 => Ok(self.show(on_screen, slide - 1)),
            Command::Prev => Ok(match on_screen {
                OnScreen::Item { index } if index > 0 => {
                    // Going back lands on the previous item's last slide.
                    let count = self.items_slide_count(index - 1, &slides);
                    self.show(OnScreen::Item { index: index - 1 }, count - 1)
                }
                _ => vec![],
            }),
            Command::Clear => Ok(self.show(OnScreen::Blank, 0)),
            Command::ShowPassage(p) => Ok(self.show(OnScreen::Passage(p), 0)),
            Command::ShowTimer(timer) => Ok(self.show(OnScreen::Timer(timer), 0)),
            Command::ShowCountdown { ends_at_ms } => {
                Ok(self.show(OnScreen::Countdown { ends_at_ms }, 0))
            }
        }
    }

    /// Where `Next` would go: the next slide, else the next item (the first from a blank screen);
    /// `None` at the end of the service.
    pub fn next_live(&self, slides: impl Fn(&ServiceItem) -> usize) -> Option<LiveState> {
        let LiveState { on_screen, slide } = &self.live;
        if slide + 1 < self.slide_count(&slides) {
            return Some(LiveState {
                on_screen: on_screen.clone(),
                slide: slide + 1,
            });
        }
        let len = self.service.items.len();
        let index = match on_screen {
            OnScreen::Item { index } if index + 1 < len => index + 1,
            OnScreen::Item { .. } => return None,
            _ if len > 0 => 0,
            _ => return None,
        };
        Some(LiveState {
            on_screen: OnScreen::Item { index },
            slide: 0,
        })
    }

    fn keep(&mut self, entry: Undo) {
        if self.undo.len() == UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.undo.push(entry);
    }

    /// Moves an item so it ends at index `to`; what is live keeps following the same item.
    fn move_item(&mut self, from: usize, to: usize) -> Vec<Event> {
        self.edit_items(
            |items| {
                let item = items.remove(from);
                items.insert(to, item);
            },
            |i| {
                Some(if i == from {
                    to
                } else if from < i && i <= to {
                    i - 1
                } else if to <= i && i < from {
                    i + 1
                } else {
                    i
                })
            },
        )
    }

    /// Edits the running order. `map` gives an item's new index (None: it is gone) so the screen
    /// keeps showing the same item, or goes blank when that item was removed.
    fn edit_items(
        &mut self,
        edit: impl FnOnce(&mut Vec<ServiceItem>),
        map: impl Fn(usize) -> Option<usize>,
    ) -> Vec<Event> {
        edit(&mut self.service.items);
        let mut events = vec![Event::ServiceChanged(self.service.clone())];
        if let OnScreen::Item { index } = self.live.on_screen {
            events.extend(match map(index) {
                Some(index) => self.show(OnScreen::Item { index }, self.live.slide),
                None => self.show(OnScreen::Blank, 0),
            });
        }
        events
    }

    /// Slides in whatever is on screen; a blank screen has one.
    fn slide_count(&self, slides: &impl Fn(&ServiceItem) -> usize) -> usize {
        match &self.live.on_screen {
            OnScreen::Blank | OnScreen::Countdown { .. } | OnScreen::Timer(_) => 1,
            OnScreen::Item { index } => self.items_slide_count(*index, slides),
            OnScreen::Passage(p) => slides(&ServiceItem::passage(*p)).max(1),
        }
    }

    fn items_slide_count(&self, index: usize, slides: &impl Fn(&ServiceItem) -> usize) -> usize {
        self.service.items.get(index).map_or(1, slides).max(1)
    }

    fn show(&mut self, on_screen: OnScreen, slide: usize) -> Vec<Event> {
        let live = LiveState { on_screen, slide };
        if self.live == live {
            return vec![];
        }
        self.live = live;
        vec![Event::LiveChanged(self.live.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use showcore_model::{Book, PassageRef};

    fn service(n: usize) -> Service {
        Service {
            name: "Sunday".into(),
            items: (0..n)
                .map(|i| ServiceItem::song(i as i64, format!("song {i}")))
                .collect(),
        }
    }

    fn one(_: &ServiceItem) -> usize {
        1
    }

    /// A passage has as many slides as its chapter number; everything else has one.
    fn by_chapter(item: &ServiceItem) -> usize {
        match item {
            ServiceItem::Passage { passage, .. } => usize::from(passage.chapter),
            _ => 1,
        }
    }

    fn passage(chapter: u16) -> PassageRef {
        PassageRef {
            book: Book::new(19).unwrap(),
            chapter,
            verses: None,
        }
    }

    fn engine(n: usize) -> Engine {
        let mut e = Engine::default();
        e.apply(Command::SetService(service(n)), one).unwrap();
        e
    }

    /// song, 3-slide passage, song
    fn engine_with_passage() -> Engine {
        let mut e = Engine::default();
        let mut s = service(3);
        s.items[1] = ServiceItem::passage(passage(3));
        e.apply(Command::SetService(s), by_chapter).unwrap();
        e
    }

    fn live(e: &Engine) -> OnScreen {
        e.live().on_screen.clone()
    }

    fn at(e: &Engine) -> (OnScreen, usize) {
        (live(e), e.live().slide)
    }

    #[test]
    fn next_walks_the_service_and_stops_at_the_end_without_events() {
        let mut e = engine(2);
        assert_eq!(e.apply(Command::Next, one).unwrap().len(), 1);
        assert_eq!(live(&e), OnScreen::Item { index: 0 });
        e.apply(Command::Next, one).unwrap();
        assert_eq!(live(&e), OnScreen::Item { index: 1 });
        assert!(e.apply(Command::Next, one).unwrap().is_empty());
        assert_eq!(live(&e), OnScreen::Item { index: 1 });
    }

    #[test]
    fn next_live_previews_where_next_goes_without_moving() {
        let mut e = engine_with_passage();
        let slides = |i: &ServiceItem| {
            if matches!(i, ServiceItem::Passage { .. }) {
                3
            } else {
                1
            }
        };
        let item = |index, slide| {
            Some(LiveState {
                on_screen: OnScreen::Item { index },
                slide,
            })
        };
        // Blank screen: the first item.
        assert_eq!(e.next_live(slides), item(0, 0));
        e.apply(Command::Goto { index: 1 }, slides).unwrap();
        assert_eq!(e.next_live(slides), item(1, 1));
        e.apply(Command::GotoSlide { slide: 2 }, slides).unwrap();
        assert_eq!(e.next_live(slides), item(2, 0));
        e.apply(Command::Goto { index: 2 }, slides).unwrap();
        assert_eq!(e.next_live(slides), None);
        assert_eq!(at(&e), (OnScreen::Item { index: 2 }, 0));
        assert_eq!(engine(0).next_live(one), None);
    }

    #[test]
    fn prev_stops_at_the_start_and_does_nothing_when_blank() {
        let mut e = engine(3);
        assert!(e.apply(Command::Prev, one).unwrap().is_empty());
        e.apply(Command::Goto { index: 1 }, one).unwrap();
        e.apply(Command::Prev, one).unwrap();
        assert_eq!(live(&e), OnScreen::Item { index: 0 });
        assert!(e.apply(Command::Prev, one).unwrap().is_empty());
    }

    #[test]
    fn goto_out_of_range_is_an_error_and_leaves_state_alone() {
        let mut e = engine(2);
        e.apply(Command::Goto { index: 1 }, one).unwrap();
        assert_eq!(
            e.apply(Command::Goto { index: 2 }, one),
            Err(EngineError::OutOfRange { index: 2, len: 2 })
        );
        assert_eq!(live(&e), OnScreen::Item { index: 1 });
    }

    #[test]
    fn clear_blanks_and_next_restarts_from_the_top() {
        let mut e = engine(3);
        e.apply(Command::Goto { index: 2 }, one).unwrap();
        e.apply(Command::Clear, one).unwrap();
        assert_eq!(live(&e), OnScreen::Blank);
        e.apply(Command::Next, one).unwrap();
        assert_eq!(live(&e), OnScreen::Item { index: 0 });
    }

    #[test]
    fn next_on_an_empty_service_does_nothing() {
        assert!(engine(0).apply(Command::Next, one).unwrap().is_empty());
    }

    #[test]
    fn show_passage_overrides_the_service_and_repeating_it_is_silent() {
        let mut e = engine(1);
        let p = passage(23);
        assert_eq!(e.apply(Command::ShowPassage(p), one).unwrap().len(), 1);
        assert_eq!(live(&e), OnScreen::Passage(p));
        assert!(e.apply(Command::ShowPassage(p), one).unwrap().is_empty());
    }

    #[test]
    fn add_item_appends_and_leaves_live_state_alone() {
        let mut e = engine(2);
        e.apply(Command::Goto { index: 1 }, one).unwrap();
        let item = ServiceItem::passage(passage(1));
        let events = e.apply(Command::AddItem(item.clone()), one).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(e.service().items.len(), 3);
        assert_eq!(e.service().items[2], item);
        assert_eq!(at(&e), (OnScreen::Item { index: 1 }, 0));
        e.apply(Command::Next, one).unwrap();
        assert_eq!(live(&e), OnScreen::Item { index: 2 });
    }

    fn ids(e: &Engine) -> Vec<i64> {
        e.service()
            .items
            .iter()
            .map(|i| match i {
                ServiceItem::Song { id, .. } => *id,
                _ => -1,
            })
            .collect()
    }

    #[test]
    fn remove_shifts_the_live_index_or_blanks_a_removed_live_item() {
        let mut e = engine(4);
        e.apply(Command::Goto { index: 2 }, one).unwrap();
        let events = e.apply(Command::RemoveItem { index: 0 }, one).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(ids(&e), [1, 2, 3]);
        assert_eq!(live(&e), OnScreen::Item { index: 1 });

        assert_eq!(
            e.apply(Command::RemoveItem { index: 2 }, one)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(live(&e), OnScreen::Item { index: 1 });

        e.apply(Command::RemoveItem { index: 1 }, one).unwrap();
        assert_eq!(at(&e), (OnScreen::Blank, 0));
        assert_eq!(ids(&e), [1]);
        assert_eq!(
            e.apply(Command::RemoveItem { index: 1 }, one),
            Err(EngineError::OutOfRange { index: 1, len: 1 })
        );
    }

    #[test]
    fn undo_puts_removed_items_back_where_they_were_newest_first() {
        let mut e = engine(4);
        assert!(e.apply(Command::Undo, one).unwrap().is_empty());
        e.apply(Command::Goto { index: 2 }, one).unwrap();
        e.apply(Command::RemoveItem { index: 0 }, one).unwrap();
        e.apply(Command::RemoveItem { index: 1 }, one).unwrap(); // song 2, which was live
        assert_eq!(ids(&e), [1, 3]);
        assert_eq!(e.undo_depth(), 2);

        e.apply(Command::Undo, one).unwrap();
        assert_eq!(ids(&e), [1, 2, 3]);
        e.apply(Command::Goto { index: 2 }, one).unwrap();
        // Restoring in front of the live item keeps it live.
        let events = e.apply(Command::Undo, one).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(ids(&e), [0, 1, 2, 3]);
        assert_eq!(live(&e), OnScreen::Item { index: 3 });
        assert_eq!(e.undo_depth(), 0);
        assert!(e.apply(Command::Undo, one).unwrap().is_empty());
    }

    #[test]
    fn undo_goes_back_edit_by_edit_newest_first() {
        let mut e = engine(3);
        e.apply(Command::ClearService, one).unwrap();
        e.apply(Command::AddItem(ServiceItem::song(9, "new")), one)
            .unwrap();
        e.apply(Command::Undo, one).unwrap();
        assert!(e.service().items.is_empty());
        e.apply(Command::Undo, one).unwrap();
        assert_eq!(ids(&e), [0, 1, 2]);

        // Adding, then undoing while the added item is on screen, blanks the screen.
        e.apply(Command::AddItem(ServiceItem::song(9, "new")), one)
            .unwrap();
        e.apply(Command::Goto { index: 3 }, one).unwrap();
        e.apply(Command::Undo, one).unwrap();
        assert_eq!(ids(&e), [0, 1, 2]);
        assert_eq!(live(&e), OnScreen::Blank);
    }

    #[test]
    fn undo_takes_back_move_theme_verses_and_rename() {
        let mut e = engine_with_passage();
        let original = e.service().clone();
        // 6 slides at 1 verse per slide, 3 otherwise.
        let slides = |i: &ServiceItem| match i {
            ServiceItem::Passage { .. } if i.verses_per_slide() == Some(1) => 6,
            ServiceItem::Passage { .. } => 3,
            _ => 1,
        };
        e.apply(Command::Goto { index: 1 }, slides).unwrap();
        e.apply(Command::MoveItem { from: 1, to: 0 }, slides)
            .unwrap();
        e.apply(
            Command::SetItemTheme {
                index: 0,
                theme: Some(5),
            },
            slides,
        )
        .unwrap();
        e.apply(
            Command::SetItemVersesPerSlide {
                index: 0,
                count: Some(1),
            },
            slides,
        )
        .unwrap();
        e.apply(Command::GotoSlide { slide: 4 }, slides).unwrap();
        e.apply(
            Command::RenameService {
                name: "Evening".into(),
            },
            slides,
        )
        .unwrap();
        assert_eq!(e.undo_depth(), 4);
        // A no-op edit leaves nothing to undo.
        e.apply(
            Command::SetItemTheme {
                index: 0,
                theme: Some(5),
            },
            slides,
        )
        .unwrap();
        assert_eq!(e.undo_depth(), 4);

        e.apply(Command::Undo, slides).unwrap();
        assert_eq!(e.service().name, "Sunday");
        e.apply(Command::Undo, slides).unwrap();
        assert_eq!(e.service().items[0].verses_per_slide(), None);
        // The screen stays on the same part of the passage: slide 4 of 6 is slide 2 of 3.
        assert_eq!(at(&e), (OnScreen::Item { index: 0 }, 2));
        e.apply(Command::Undo, slides).unwrap();
        assert_eq!(e.service().items[0].theme(), None);
        e.apply(Command::Undo, slides).unwrap();
        assert_eq!(*e.service(), original);
        assert_eq!(live(&e), OnScreen::Item { index: 1 });
        assert_eq!(e.undo_depth(), 0);
    }

    #[test]
    fn undo_history_is_dropped_with_the_service_and_capped() {
        let mut e = engine(30);
        for _ in 0..21 {
            e.apply(Command::RemoveItem { index: 0 }, one).unwrap();
        }
        assert_eq!(e.undo_depth(), UNDO_DEPTH);
        e.apply(Command::SetService(service(2)), one).unwrap();
        assert_eq!(e.undo_depth(), 0);
    }

    #[test]
    fn move_keeps_the_live_item_and_its_slide() {
        let mut e = engine_with_passage();
        e.apply(Command::Goto { index: 1 }, by_chapter).unwrap();
        e.apply(Command::Next, by_chapter).unwrap();
        // Moving the live passage and moving items across it must both leave it on screen.
        for (from, to, want) in [(1, 2, 2), (2, 0, 0), (0, 2, 2), (0, 1, 2), (1, 0, 2)] {
            e.apply(Command::MoveItem { from, to }, by_chapter).unwrap();
            let OnScreen::Item { index } = live(&e) else {
                panic!()
            };
            assert_eq!(index, want, "after moving {from}->{to}");
            assert!(matches!(
                e.service().items[index],
                ServiceItem::Passage { .. }
            ));
            assert_eq!(e.live().slide, 1);
        }
    }

    #[test]
    fn move_reorders_and_validates() {
        let mut e = engine(4);
        assert!(
            e.apply(Command::MoveItem { from: 1, to: 1 }, one)
                .unwrap()
                .is_empty()
        );
        e.apply(Command::MoveItem { from: 0, to: 2 }, one).unwrap();
        assert_eq!(ids(&e), [1, 2, 0, 3]);
        e.apply(Command::MoveItem { from: 3, to: 0 }, one).unwrap();
        assert_eq!(ids(&e), [3, 1, 2, 0]);
        assert_eq!(
            e.apply(Command::MoveItem { from: 0, to: 4 }, one),
            Err(EngineError::OutOfRange { index: 4, len: 4 })
        );
    }

    #[test]
    fn clear_service_empties_it_blanks_items_but_keeps_an_adhoc_passage() {
        let mut e = engine(3);
        e.apply(Command::Goto { index: 1 }, one).unwrap();
        e.apply(Command::ClearService, one).unwrap();
        assert!(e.service().items.is_empty());
        assert_eq!(e.service().name, "Sunday");
        assert_eq!(live(&e), OnScreen::Blank);
        assert!(e.apply(Command::ClearService, one).unwrap().is_empty());

        e.apply(Command::AddItem(ServiceItem::passage(passage(1))), one)
            .unwrap();
        e.apply(Command::ShowPassage(passage(5)), one).unwrap();
        e.apply(Command::ClearService, one).unwrap();
        assert_eq!(live(&e), OnScreen::Passage(passage(5)));
    }

    #[test]
    fn rename_song_updates_matching_items_only_when_it_changes_something() {
        let mut e = engine(3);
        let rename = |id, title: &str| Command::RenameSong {
            id,
            title: title.into(),
        };
        assert_eq!(e.apply(rename(1, "New"), one).unwrap().len(), 1);
        assert_eq!(e.service().items[1].label(), "New");
        assert_eq!(e.service().items[0].label(), "song 0");
        assert!(e.apply(rename(1, "New"), one).unwrap().is_empty());
        assert!(e.apply(rename(99, "x"), one).unwrap().is_empty());
    }

    #[test]
    fn goto_slide_jumps_within_the_live_item_and_validates_the_range() {
        let mut e = engine_with_passage();
        // Nothing on screen: only slide 0 exists, and it is already showing.
        assert!(
            e.apply(Command::GotoSlide { slide: 0 }, by_chapter)
                .unwrap()
                .is_empty()
        );
        e.apply(Command::Goto { index: 1 }, by_chapter).unwrap();
        let events = e
            .apply(Command::GotoSlide { slide: 2 }, by_chapter)
            .unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(at(&e), (OnScreen::Item { index: 1 }, 2));
        assert!(
            e.apply(Command::GotoSlide { slide: 2 }, by_chapter)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            e.apply(Command::GotoSlide { slide: 3 }, by_chapter),
            Err(EngineError::OutOfRange { index: 3, len: 3 })
        );
        assert_eq!(at(&e), (OnScreen::Item { index: 1 }, 2));
        // Next continues from the jumped-to slide.
        e.apply(Command::Next, by_chapter).unwrap();
        assert_eq!(live(&e), OnScreen::Item { index: 2 });
    }

    #[test]
    fn an_item_theme_travels_with_the_item_and_changes_only_when_different() {
        let mut e = engine_with_passage();
        let set = |index, theme| Command::SetItemTheme { index, theme };
        assert_eq!(e.apply(set(1, Some(5)), by_chapter).unwrap().len(), 1);
        assert!(e.apply(set(1, Some(5)), by_chapter).unwrap().is_empty());
        assert!(e.apply(set(0, None), by_chapter).unwrap().is_empty());
        assert_eq!(
            e.apply(set(3, None), by_chapter),
            Err(EngineError::OutOfRange { index: 3, len: 3 })
        );
        let themed = e.service().items[1].clone();
        e.apply(Command::MoveItem { from: 1, to: 0 }, by_chapter)
            .unwrap();
        assert_eq!(e.service().items[0], themed);
        assert_eq!(e.service().items[0].theme(), Some(5));
        e.apply(set(0, None), by_chapter).unwrap();
        assert_eq!(e.service().items[0].theme(), None);
    }

    #[test]
    fn item_notes_are_trimmed_cleared_by_blank_text_and_undoable() {
        let mut e = engine(2);
        let set = |index, notes: &str| Command::SetItemNotes {
            index,
            notes: notes.into(),
        };
        assert_eq!(
            e.apply(set(1, "  Slow down "), by_chapter).unwrap().len(),
            1
        );
        assert_eq!(e.service().items[1].notes(), Some("Slow down"));
        assert!(e.apply(set(1, "Slow down"), by_chapter).unwrap().is_empty());
        assert!(e.apply(set(5, "x"), by_chapter).is_err());
        e.apply(set(1, "   "), by_chapter).unwrap();
        assert_eq!(e.service().items[1].notes(), None);
        e.apply(Command::Undo, by_chapter).unwrap();
        assert_eq!(e.service().items[1].notes(), Some("Slow down"));
    }

    #[test]
    fn set_deck_replaces_slides_undoably_and_refuses_non_decks_and_bad_slides() {
        use showcore_model::DeckSlide;
        let mut e = Engine::default();
        let deck = ServiceItem::Deck {
            title: "T".into(),
            slides: vec![DeckSlide::default()],
            theme: None,
            notes: None,
        };
        e.apply(Command::AddItem(deck), by_chapter).unwrap();
        e.apply(Command::AddItem(ServiceItem::song(1, "S")), by_chapter)
            .unwrap();
        let set = |index, title: &str, color: Option<&str>| Command::SetDeck {
            index,
            title: title.into(),
            slides: vec![
                DeckSlide {
                    color: color.map(String::from),
                    ..DeckSlide::default()
                };
                2
            ],
        };
        assert_eq!(
            e.apply(set(0, " New ", Some("#abcdef")), by_chapter)
                .unwrap()
                .len(),
            1
        );
        assert!(
            matches!(&e.service().items[0], ServiceItem::Deck { title, slides, .. } if title == "New" && slides.len() == 2)
        );
        assert!(
            e.apply(set(0, "New", Some("#abcdef")), by_chapter)
                .unwrap()
                .is_empty()
        );
        assert!(e.apply(set(1, "x", None), by_chapter).is_err());
        assert!(e.apply(set(9, "x", None), by_chapter).is_err());
        assert!(e.apply(set(0, "x", Some("red")), by_chapter).is_err());
        e.apply(Command::Undo, by_chapter).unwrap();
        assert!(
            matches!(&e.service().items[0], ServiceItem::Deck { title, slides, .. } if title == "T" && slides.len() == 1)
        );
    }

    #[test]
    fn a_passage_takes_its_own_translation_undoably_and_songs_are_refused() {
        let mut e = engine_with_passage();
        let set = |index, t: Option<&str>| Command::SetItemTranslation {
            index,
            translation: t.map(String::from),
        };
        assert_eq!(e.apply(set(1, Some("WEB")), by_chapter).unwrap().len(), 1);
        assert_eq!(e.service().items[1].translation(), Some("WEB"));
        assert!(e.apply(set(1, Some("WEB")), by_chapter).unwrap().is_empty());
        assert_eq!(
            e.apply(set(0, Some("WEB")), by_chapter),
            Err(EngineError::NotAPassage { index: 0 })
        );
        e.apply(set(1, Some("")), by_chapter).unwrap();
        assert_eq!(e.service().items[1].translation(), None);
        e.apply(Command::Undo, by_chapter).unwrap();
        assert_eq!(e.service().items[1].translation(), Some("WEB"));
    }

    #[test]
    fn a_passage_takes_its_own_verses_per_slide_and_songs_and_bad_counts_are_refused() {
        let mut e = engine_with_passage();
        let set = |index, count| Command::SetItemVersesPerSlide { index, count };
        assert_eq!(e.apply(set(1, Some(3)), by_chapter).unwrap().len(), 1);
        assert_eq!(e.service().items[1].verses_per_slide(), Some(3));
        assert!(e.apply(set(1, Some(3)), by_chapter).unwrap().is_empty());
        assert_eq!(
            e.apply(set(0, Some(2)), by_chapter),
            Err(EngineError::NotAPassage { index: 0 })
        );
        for bad in [0, MAX_VERSES_PER_SLIDE + 1] {
            assert_eq!(
                e.apply(set(1, Some(bad)), by_chapter),
                Err(EngineError::BadVerseCount(bad))
            );
        }
        assert_eq!(
            e.apply(set(5, None), by_chapter),
            Err(EngineError::OutOfRange { index: 5, len: 3 })
        );
        e.apply(set(1, None), by_chapter).unwrap();
        assert_eq!(e.service().items[1].verses_per_slide(), None);
    }

    #[test]
    fn renaming_the_service_trims_and_keeps_what_is_live() {
        let mut e = engine_with_passage();
        e.apply(Command::Goto { index: 1 }, by_chapter).unwrap();
        let live = e.live().clone();
        let rename = |name: &str| Command::RenameService { name: name.into() };
        let events = e.apply(rename("  Easter  "), by_chapter).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(e.service().name, "Easter");
        assert_eq!(e.service().items.len(), 3);
        assert_eq!(e.live(), &live);
        assert!(e.apply(rename("Easter "), by_chapter).unwrap().is_empty());
        assert_eq!(
            e.apply(rename("  "), by_chapter),
            Err(EngineError::EmptyName)
        );
        assert_eq!(e.service().name, "Easter");
    }

    #[test]
    fn set_service_resets_live_state() {
        let mut e = engine(3);
        e.apply(Command::Goto { index: 2 }, one).unwrap();
        let events = e.apply(Command::SetService(service(1)), one).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(live(&e), OnScreen::Blank);
    }

    #[test]
    fn next_steps_through_slides_before_leaving_the_item() {
        let mut e = engine_with_passage();
        e.apply(Command::Goto { index: 1 }, by_chapter).unwrap();
        assert_eq!(at(&e), (OnScreen::Item { index: 1 }, 0));
        for slide in [1, 2] {
            assert_eq!(e.apply(Command::Next, by_chapter).unwrap().len(), 1);
            assert_eq!(at(&e), (OnScreen::Item { index: 1 }, slide));
        }
        e.apply(Command::Next, by_chapter).unwrap();
        assert_eq!(at(&e), (OnScreen::Item { index: 2 }, 0));
        assert!(e.apply(Command::Next, by_chapter).unwrap().is_empty());
    }

    #[test]
    fn prev_steps_back_through_slides_and_enters_the_previous_item_at_its_last_slide() {
        let mut e = engine_with_passage();
        e.apply(Command::Goto { index: 2 }, by_chapter).unwrap();
        for expected in [(1, 2), (1, 1), (1, 0), (0, 0)] {
            e.apply(Command::Prev, by_chapter).unwrap();
            assert_eq!(at(&e), (OnScreen::Item { index: expected.0 }, expected.1));
        }
        assert!(e.apply(Command::Prev, by_chapter).unwrap().is_empty());
    }

    #[test]
    fn goto_and_clear_reset_the_slide() {
        let mut e = engine_with_passage();
        e.apply(Command::Goto { index: 1 }, by_chapter).unwrap();
        e.apply(Command::Next, by_chapter).unwrap();
        e.apply(Command::Goto { index: 1 }, by_chapter).unwrap();
        assert_eq!(e.live().slide, 0);
        e.apply(Command::Next, by_chapter).unwrap();
        e.apply(Command::Clear, by_chapter).unwrap();
        assert_eq!(at(&e), (OnScreen::Blank, 0));
    }

    #[test]
    fn an_adhoc_passage_steps_then_continues_into_the_service() {
        let mut e = engine_with_passage();
        e.apply(Command::ShowPassage(passage(2)), by_chapter)
            .unwrap();
        e.apply(Command::Next, by_chapter).unwrap();
        assert_eq!(at(&e), (OnScreen::Passage(passage(2)), 1));
        e.apply(Command::Next, by_chapter).unwrap();
        assert_eq!(at(&e), (OnScreen::Item { index: 0 }, 0));
    }

    #[test]
    fn a_zero_slide_count_is_treated_as_one() {
        let mut e = engine(2);
        e.apply(Command::Goto { index: 0 }, |_| 0).unwrap();
        e.apply(Command::Next, |_| 0).unwrap();
        assert_eq!(at(&e), (OnScreen::Item { index: 1 }, 0));
    }
}
