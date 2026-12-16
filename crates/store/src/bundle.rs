//! Moving a named service between libraries: one JSON file that carries the songs and themes its items use,
//! because song and theme ids only mean something inside one database.

use super::{Error, Library, Result, validate_song};
use serde::{Deserialize, Serialize};
use showcore_model::{
    Service, ServiceItem,
    theme::{Background, Theme},
};
use std::{collections::HashMap, path::Path};

const FORMAT: &str = "showcore-service";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Bundle {
    format: String,
    version: u32,
    name: String,
    songs: Vec<BundleSong>,
    themes: Vec<BundleTheme>,
    /// Song and theme ids are the `key`s above, not library ids.
    items: Vec<ServiceItem>,
}

#[derive(Serialize, Deserialize)]
struct BundleSong {
    key: i64,
    title: String,
    lyrics: String,
    #[serde(default)]
    translation: String,
}

#[derive(Serialize, Deserialize)]
struct BundleTheme {
    key: i64,
    theme: Theme,
}

pub struct Exported {
    pub json: String,
    /// Song items left out because the song was deleted from the library.
    pub skipped: usize,
}

impl Library {
    pub fn export_service(&self, service: &Service) -> Result<Exported> {
        let (mut songs, mut themes, mut items, mut skipped) = (vec![], vec![], vec![], 0);
        for item in &service.items {
            let mut item = item.clone();
            if let ServiceItem::Song { id, .. } = &item
                && !songs.iter().any(|s: &BundleSong| s.key == *id)
            {
                let Some(song) = self.song(*id)? else {
                    skipped += 1;
                    continue;
                };
                songs.push(BundleSong {
                    key: *id,
                    title: song.title,
                    lyrics: song.lyrics,
                    translation: song.translation,
                });
            }
            if let Some(key) = item.theme()
                && !themes.iter().any(|t: &BundleTheme| t.key == key)
            {
                match self.theme(key)? {
                    Some(theme) => themes.push(BundleTheme { key, theme }),
                    None => item.set_theme(None), // deleted theme: it fell back to the active one anyway
                }
            }
            items.push(item);
        }
        let bundle = Bundle {
            format: FORMAT.into(),
            version: VERSION,
            name: service.name.clone(),
            songs,
            themes,
            items,
        };
        Ok(Exported {
            json: serde_json::to_string_pretty(&bundle)
                .map_err(|e| Error::Invalid(e.to_string()))?,
            skipped,
        })
    }

    /// Adds the bundle's songs and themes to the library (reusing identical ones), creates the service under
    /// a free name, makes it the current one and returns it. All or nothing.
    pub fn import_service(&self, json: &str) -> Result<Service> {
        let bundle: Bundle = serde_json::from_str(json)
            .map_err(|e| Error::Invalid(format!("not a showcore service file: {e}")))?;
        if bundle.format != FORMAT {
            return Err(Error::Invalid("not a showcore service file".into()));
        }
        if bundle.version > VERSION {
            return Err(Error::Invalid(
                "this service was saved by a newer showcore".into(),
            ));
        }
        for song in &bundle.songs {
            validate_song(&song.title, &song.lyrics)?;
        }
        let mut themes = Vec::new();
        for BundleTheme { key, mut theme } in bundle.themes {
            // shortcut: media files are not packed into the bundle; a missing one falls back to black.
            if let Background::Image(p) | Background::Video(p) = &theme.background
                && !Path::new(p).exists()
            {
                theme.background = Background::Color("#000000".into());
            }
            theme.validate().map_err(Error::Invalid)?;
            themes.push((key, theme));
        }

        let tx = self.conn.unchecked_transaction()?;
        let mut song_ids = HashMap::new();
        for song in &bundle.songs {
            let id = match self.find_song(&song.title, &song.lyrics)? {
                Some(id) => id,
                None => {
                    let id = self.add_song(&song.title, &song.lyrics)?;
                    self.set_song_translation(id, &song.translation)?;
                    id
                }
            };
            song_ids.insert(song.key, id);
        }
        let mut library_themes = self.themes()?;
        let mut theme_ids = HashMap::new();
        for (key, theme) in themes {
            let id = match library_themes.iter().find(|t| t.theme == theme) {
                Some(known) => known.id,
                None => {
                    let id = self.add_theme(&theme)?;
                    library_themes.push(crate::ThemeEntry { id, theme });
                    id
                }
            };
            theme_ids.insert(key, id);
        }
        let mut items = bundle.items;
        for item in &mut items {
            if let ServiceItem::Song { id, title, .. } = item {
                *id = *song_ids.get(id).ok_or_else(|| {
                    Error::Invalid(format!("the file has no lyrics for \"{title}\""))
                })?;
            }
            // An unknown theme key means the file was edited by hand: show the item with the active theme.
            item.set_theme(item.theme().and_then(|k| theme_ids.get(&k).copied()));
        }
        let base = match bundle.name.trim() {
            "" => "Imported service",
            name => name,
        };
        let service = self.create_service(&self.unused_service_name(base)?, items)?;
        tx.commit()?;
        Ok(service)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use showcore_model::{Book, PassageRef};

    const LYRICS: &str = "[Verse 1]\nAmazing grace\nhow sweet";

    fn passage() -> ServiceItem {
        ServiceItem::passage(PassageRef {
            book: Book::new(43).unwrap(),
            chapter: 3,
            verses: None,
        })
    }

    fn gold() -> Theme {
        Theme {
            name: "Gold".into(),
            text_color: "#ffd700".into(),
            ..Theme::default()
        }
    }

    /// A library holding a song (id offset by `pad` songs), a custom theme, and a service that uses both.
    fn source(pad: usize) -> (Library, Service) {
        let lib = Library::open_in_memory().unwrap();
        for i in 0..pad {
            lib.add_song(&format!("pad {i}"), "x").unwrap();
        }
        let song = lib.add_song("Amazing Grace", LYRICS).unwrap();
        let theme = lib.add_theme(&gold()).unwrap();
        let mut grace = ServiceItem::song(song, "Amazing Grace");
        grace.set_theme(Some(theme));
        let mut john = passage();
        john.set_verses_per_slide(Some(3));
        john.set_notes(Some("Hold".into()));
        let service = Service {
            name: "Sunday".into(),
            items: vec![grace, john],
        };
        (lib, service)
    }

    #[test]
    fn a_songs_translation_travels_with_the_service() {
        let (from, service) = source(0);
        let ServiceItem::Song { id, .. } = &service.items[0] else {
            unreachable!()
        };
        from.set_song_translation(*id, "Neema ya ajabu").unwrap();
        let file = from.export_service(&service).unwrap();
        let to = Library::open_in_memory().unwrap();
        let imported = to.import_service(&file.json).unwrap();
        let ServiceItem::Song { id, .. } = &imported.items[0] else {
            unreachable!()
        };
        assert_eq!(to.song(*id).unwrap().unwrap().translation, "Neema ya ajabu");
    }

    #[test]
    fn a_service_moves_between_libraries_with_its_songs_and_themes() {
        let (from, service) = source(0);
        let file = from.export_service(&service).unwrap();
        assert_eq!(file.skipped, 0);

        // A library whose ids differ from the source's gets the content under its own ids.
        let to = Library::open_in_memory().unwrap();
        to.add_song("unrelated", "y").unwrap();
        let imported = to.import_service(&file.json).unwrap();
        assert_eq!(imported.name, "Sunday");
        assert_eq!(imported.items[1].verses_per_slide(), Some(3));
        assert_eq!(imported.items[1].notes(), Some("Hold"));
        let ServiceItem::Song { id, title, .. } = &imported.items[0] else {
            panic!("first item should be the song");
        };
        assert_eq!(title, "Amazing Grace");
        assert_eq!(to.song(*id).unwrap().unwrap().lyrics, LYRICS);
        let theme_id = imported.items[0].theme().unwrap();
        assert_eq!(to.theme(theme_id).unwrap(), Some(gold()));
        assert_eq!(to.load_service().unwrap(), Some(imported));
    }

    #[test]
    fn importing_twice_reuses_songs_and_themes_and_picks_a_free_name() {
        let (from, service) = source(0);
        let json = from.export_service(&service).unwrap().json;
        let to = Library::open_in_memory().unwrap();
        let first = to.import_service(&json).unwrap();
        let second = to.import_service(&json).unwrap();
        assert_eq!(second.name, "Sunday 2");
        assert_eq!(second.items, first.items);
        assert_eq!(to.songs().unwrap().len(), 1);
        assert_eq!(to.themes().unwrap().len(), 2); // the default theme and Gold
        // The same title with other lyrics is a different song.
        let other = Library::open_in_memory().unwrap();
        other
            .add_song("amazing grace", "[Verse 1]\nsomething else")
            .unwrap();
        other.import_service(&json).unwrap();
        assert_eq!(other.songs().unwrap().len(), 2);
    }

    #[test]
    fn deleted_songs_are_skipped_and_dangling_themes_dropped_on_export() {
        let (lib, mut service) = source(0);
        let ServiceItem::Song { id, .. } = service.items[0] else {
            unreachable!()
        };
        service.items[1].set_theme(Some(999));
        lib.delete_song(id).unwrap();
        let file = lib.export_service(&service).unwrap();
        assert_eq!(file.skipped, 1);
        let imported = Library::open_in_memory()
            .unwrap()
            .import_service(&file.json)
            .unwrap();
        assert_eq!(imported.items.len(), 1);
        assert_eq!(imported.items[0].theme(), None);
    }

    #[test]
    fn a_bad_or_foreign_file_changes_nothing() {
        let lib = Library::open_in_memory().unwrap();
        for bad in [
            "not json",
            r#"{"format":"other","version":1,"name":"x","songs":[],"themes":[],"items":[]}"#,
            r#"{"format":"showcore-service","version":2,"name":"x","songs":[],"themes":[],"items":[]}"#,
            // an item whose lyrics are not in the file
            r#"{"format":"showcore-service","version":1,"name":"x","songs":[],"themes":[],"items":[{"kind":"song","id":1,"title":"t"}]}"#,
            // a song with no lyrics, after a good one
            r#"{"format":"showcore-service","version":1,"name":"x","songs":[{"key":1,"title":"a","lyrics":"a"},{"key":2,"title":"b","lyrics":"\n"}],"themes":[],"items":[]}"#,
        ] {
            assert!(
                matches!(lib.import_service(bad), Err(Error::Invalid(_))),
                "{bad}"
            );
        }
        assert!(lib.songs().unwrap().is_empty());
        assert_eq!(lib.services().unwrap().len(), 0);
    }

    #[test]
    fn a_missing_background_file_falls_back_to_black() {
        let (from, service) = source(0);
        let id = from
            .themes()
            .unwrap()
            .into_iter()
            .find(|t| t.theme.name == "Gold")
            .unwrap()
            .id;
        from.update_theme(
            id,
            &Theme {
                background: Background::Image("/no/such/file.png".into()),
                ..gold()
            },
        )
        .unwrap();
        let json = from.export_service(&service).unwrap().json;
        let to = Library::open_in_memory().unwrap();
        let imported = to.import_service(&json).unwrap();
        let theme = to
            .theme(imported.items[0].theme().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(theme.background, Background::Color("#000000".into()));
    }
}
