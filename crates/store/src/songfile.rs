//! Songs from files other programs write: plain text (the lyrics as they are, or a CCLI SongSelect
//! text download), SongSelect `.usr` files and OpenLyrics XML (the open format of OpenLP, FreeShow).

use super::{Error, Library, Result};

impl Library {
    /// Adds the song in `content`; `file_name` names a plain-text song. `Ok(None)`: the library
    /// already holds that title with those lyrics.
    pub fn import_song_file(&self, file_name: &str, content: &str) -> Result<Option<i64>> {
        let content = content.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (title, lyrics) = if content.trim_start().starts_with('<') {
            if content.contains("<verse") {
                parse_openlyrics(&content)?
            } else {
                parse_opensong(&content)?
            }
        } else if content.trim_start().starts_with("[File]") {
            parse_usr(&content)?
        } else {
            let (title, lyrics) = songselect_text(&content);
            let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s);
            (title.unwrap_or_else(|| stem.trim().to_string()), lyrics)
        };
        if self.find_song(&title, &lyrics)?.is_some() {
            return Ok(None);
        }
        self.add_song(&title, &lyrics).map(Some)
    }
}

/// A SongSelect `.usr` file: `Title=`, `Fields=` (section names) and `Words=` (their text), both
/// split by `/t`, with `/n` ending a lyric line.
// shortcut: written from the documented layout, not checked against a real SongSelect download.
fn parse_usr(usr: &str) -> Result<(String, String)> {
    let value = |key: &str| usr.lines().find_map(|l| l.trim().strip_prefix(key));
    let title = value("Title=").unwrap_or("").trim().to_string();
    let names: Vec<&str> = value("Fields=").unwrap_or("").split("/t").collect();
    let words =
        value("Words=").ok_or_else(|| Error::Invalid("not a SongSelect file: no Words=".into()))?;
    let sections: Vec<String> = words
        .split("/t")
        .enumerate()
        .filter_map(|(i, text)| {
            let text = text.replace("/n", "\n");
            let text = text.trim();
            let name = names.get(i).map_or("", |n| n.trim());
            match (text.is_empty(), name.is_empty()) {
                (true, _) => None,
                (false, true) => Some(text.to_string()),
                (false, false) => Some(format!("[{name}]\n{text}")),
            }
        })
        .collect();
    Ok((title, sections.join("\n\n")))
}

const SECTION_WORDS: [&str; 11] = [
    "verse",
    "chorus",
    "bridge",
    "pre-chorus",
    "pre chorus",
    "intro",
    "ending",
    "outro",
    "tag",
    "interlude",
    "instrumental",
];

/// "Verse 1", "Chorus": a line that is only a section name and an optional number.
fn is_section_label(line: &str) -> bool {
    let lower = line.trim().to_lowercase();
    SECTION_WORDS.iter().any(|w| {
        lower
            .strip_prefix(w)
            .is_some_and(|rest| rest.trim().bytes().all(|b| b.is_ascii_digit()))
    })
}

/// A SongSelect text download: title, blank line, then sections headed `Verse 1`, `Chorus`, ... and a
/// `CCLI Song #` footer. Returns the title it found and the lyrics with headers in brackets and the
/// footer cut; text with neither headers nor footer comes back as it was.
fn songselect_text(text: &str) -> (Option<String>, String) {
    let mut lines: Vec<&str> = text.lines().collect();
    let footer = lines
        .iter()
        .position(|l| l.trim_start().starts_with("CCLI Song #"));
    if let Some(at) = footer {
        lines.truncate(at);
    }
    if footer.is_none() && !lines.iter().any(|l| is_section_label(l)) {
        return (None, text.to_string());
    }
    let mut title = None;
    let first = lines.iter().position(|l| !l.trim().is_empty());
    if let Some(i) = first
        && !is_section_label(lines[i])
        && lines.get(i + 1).is_some_and(|l| l.trim().is_empty())
        && lines
            .iter()
            .skip(i + 2)
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| is_section_label(l))
    {
        title = Some(lines[i].trim().to_string());
        lines.drain(..=i);
    }
    let body: Vec<String> = lines
        .iter()
        .map(|l| {
            if is_section_label(l) {
                format!("[{}]", l.trim())
            } else {
                (*l).to_string()
            }
        })
        .collect();
    (title, body.join("\n").trim().to_string() + "\n")
}

fn parse_openlyrics(xml: &str) -> Result<(String, String)> {
    let bad = |e: &dyn std::fmt::Display| Error::Invalid(format!("not an OpenLyrics song: {e}"));
    let doc = roxmltree::Document::parse(xml).map_err(|e| bad(&e))?;
    let named = |n: &roxmltree::Node, name: &str| n.is_element() && n.tag_name().name() == name;
    let song = doc.root_element();
    if !named(&song, "song") {
        return Err(bad(&"the root element is not <song>"));
    }
    let title = song
        .descendants()
        .find(|n| named(n, "title"))
        .and_then(|n| n.text())
        .unwrap_or("")
        .trim()
        .to_string();
    let mut sections: Vec<(String, String, String)> = Vec::new(); // (verse name, header, text)
    for verse in song.descendants().filter(|n| named(n, "verse")) {
        let mut text = String::new();
        for lines in verse.children().filter(|n| named(n, "lines")) {
            if !text.is_empty() {
                text.push('\n');
            }
            collect_text(lines, &mut text);
        }
        let text = text.lines().map(str::trim).collect::<Vec<_>>().join("\n");
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let name = verse.attribute("name").unwrap_or_default().trim();
        sections.push((name.to_string(), section_name(name), text.to_string()));
    }
    // <verseOrder> sings sections in its own order; a repeat is a bare header, which `slides` fills in.
    let order = song
        .descendants()
        .find(|n| named(n, "verseOrder"))
        .and_then(|n| n.text())
        .map(|t| t.split_whitespace().map(str::to_string).collect::<Vec<_>>());
    Ok((title, arrange(&sections, order)))
}

/// Joins `(verse name, header, text)` sections, in `order` when there is one: the first use of a name
/// is its text, each repeat a bare header that `slides` fills in.
fn arrange(sections: &[(String, String, String)], order: Option<Vec<String>>) -> String {
    let block = |header: &str, text: &str| {
        if header.is_empty() {
            text.to_string()
        } else {
            format!("[{header}]\n{text}")
        }
    };
    let blocks: Vec<String> = match order {
        // shortcut: with an order, sections that have no name or are not listed are left out.
        Some(order) if !order.is_empty() => {
            let mut used: Vec<String> = Vec::new();
            order
                .iter()
                .filter_map(|n| {
                    let n = n.to_lowercase();
                    sections.iter().find(|(name, ..)| name.to_lowercase() == n)
                })
                .map(|(name, header, text)| {
                    let first = !used.contains(name);
                    used.push(name.clone());
                    block(header, if first { text } else { "" })
                })
                .collect()
        }
        _ => sections.iter().map(|(_, h, t)| block(h, t)).collect(),
    };
    blocks.join("\n\n")
}

/// OpenSong: `<lyrics>` holds `[V1]` headers, then lines that start with a space (the lyric), `.`
/// (chords), `;` (comment) or a digit (which verse of several), with `---` splitting a slide and
/// `|` a line; `<presentation>` is the order to sing them.
// shortcut: written from the documented layout, not checked against a real OpenSong file.
fn parse_opensong(xml: &str) -> Result<(String, String)> {
    let bad = |e: &dyn std::fmt::Display| Error::Invalid(format!("not an OpenSong song: {e}"));
    let doc = roxmltree::Document::parse(xml).map_err(|e| bad(&e))?;
    let field = |name: &str| {
        doc.descendants()
            .find(|n| n.is_element() && n.tag_name().name() == name)
            .and_then(|n| n.text())
    };
    let lyrics = field("lyrics").ok_or_else(|| bad(&"no <lyrics>"))?;
    let mut sections: Vec<(String, String, String)> = Vec::new();
    for line in lyrics.lines() {
        let trimmed = line.trim();
        if let Some(name) = trimmed.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            sections.push((name.trim().to_string(), section_name(name), String::new()));
            continue;
        }
        if line.starts_with(['.', ';']) {
            continue;
        }
        let Some((_, _, text)) = sections.last_mut() else {
            continue;
        };
        let text_line = if trimmed == "---" {
            String::new()
        } else {
            // shortcut: a lyric line that itself starts with a digit loses it
            line.trim_start()
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .replace('|', "\n")
                .trim()
                .to_string()
        };
        text.push_str(&text_line);
        text.push('\n');
    }
    for (.., text) in &mut sections {
        *text = text.trim().to_string();
    }
    sections.retain(|(.., text)| !text.is_empty());
    let order =
        field("presentation").map(|t| t.split_whitespace().map(str::to_string).collect::<Vec<_>>());
    let title = field("title").unwrap_or("").trim().to_string();
    Ok((title, arrange(&sections, order)))
}

/// Text of a `<lines>` element: `<br/>` is a line break, chords and tags keep their text, comments go.
fn collect_text(node: roxmltree::Node, out: &mut String) {
    for child in node.children() {
        if child.is_text() {
            out.push_str(child.text().unwrap_or(""));
        } else if child.is_element() {
            match child.tag_name().name() {
                "br" => out.push('\n'),
                "comment" => {}
                _ => collect_text(child, out),
            }
        }
    }
}

/// OpenLyrics verse names are a type letter and a number: `v1`, `c`, `b2`.
fn section_name(name: &str) -> String {
    let name = name.trim();
    let Some(first) = name.chars().next() else {
        return String::new();
    };
    let rest = &name[first.len_utf8()..];
    let kind = match first.to_ascii_lowercase() {
        'v' => "Verse",
        'c' => "Chorus",
        'b' => "Bridge",
        'p' => "Pre-Chorus",
        'i' => "Intro",
        'e' => "Ending",
        _ => return name.to_string(), // shortcut: custom names are kept as written
    };
    if rest.is_empty() {
        kind.into()
    } else {
        format!("{kind} {rest}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPENLYRICS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.8">
  <properties><titles><title>Amazing Grace</title></titles></properties>
  <lyrics>
    <verse name="v1"><lines>Amazing grace<br/>how <chord name="G"/>sweet</lines></verse>
    <verse name="c"><lines>Chorus line<comment>skip me</comment></lines><lines>second block</lines></verse>
    <verse name="v2"><lines>   </lines></verse>
  </lyrics>
</song>"#;

    #[test]
    fn openlyrics_becomes_titled_sections_and_text_files_use_their_name() {
        let lib = Library::open_in_memory().unwrap();
        let id = lib.import_song_file("x.xml", OPENLYRICS).unwrap().unwrap();
        let song = lib.song(id).unwrap().unwrap();
        assert_eq!(song.title, "Amazing Grace");
        assert_eq!(
            song.lyrics,
            "[Verse 1]\nAmazing grace\nhow sweet\n\n[Chorus]\nChorus line\nsecond block"
        );

        let id = lib
            .import_song_file("How Great.txt", "\u{feff}Line one\r\nLine two\r\n")
            .unwrap()
            .unwrap();
        let song = lib.song(id).unwrap().unwrap();
        assert_eq!(
            (song.title.as_str(), song.lyrics.as_str()),
            ("How Great", "Line one\nLine two\n")
        );
    }

    #[test]
    fn openlyrics_verse_order_repeats_sections() {
        let xml = r#"<song xmlns="http://openlyrics.info/namespace/2009/song"><properties><titles><title>T</title></titles><verseOrder>v1 c v2 c</verseOrder></properties><lyrics><verse name="v1"><lines>one</lines></verse><verse name="v2"><lines>two</lines></verse><verse name="c"><lines>sing</lines></verse></lyrics></song>"#;
        let lib = Library::open_in_memory().unwrap();
        let id = lib.import_song_file("t.xml", xml).unwrap().unwrap();
        let lyrics = lib.song(id).unwrap().unwrap().lyrics;
        let slides: Vec<_> = showcore_model::song::slides(&lyrics)
            .into_iter()
            .map(|s| s.lines.join("/"))
            .collect();
        assert_eq!(slides, ["one", "sing", "two", "sing"]);
    }

    #[test]
    fn opensong_drops_chords_follows_presentation_order() {
        let xml = "<song><title>Be Still</title><presentation>V1 C V2 C</presentation><lyrics>[V1]\n.G   C\n 1Be still\n;note\n 1and know\n[V2]\n Rest|now\n[C]\n He is God</lyrics></song>";
        let lib = Library::open_in_memory().unwrap();
        let id = lib.import_song_file("Be Still", xml).unwrap().unwrap();
        let song = lib.song(id).unwrap().unwrap();
        assert_eq!(song.title, "Be Still");
        let slides: Vec<_> = showcore_model::song::slides(&song.lyrics)
            .into_iter()
            .map(|s| s.lines.join("/"))
            .collect();
        assert_eq!(
            slides,
            ["Be still/and know", "He is God", "Rest/now", "He is God"]
        );
    }

    #[test]
    fn songselect_usr_and_text_downloads_keep_their_sections() {
        let lib = Library::open_in_memory().unwrap();
        let usr = "[File]\nType=SongSelect Import File\n[S A1]\nTitle=Be Still\nFields=Verse 1/tChorus\nWords=Be still/nand know/tHe is God\n";
        let id = lib.import_song_file("x.usr", usr).unwrap().unwrap();
        let song = lib.song(id).unwrap().unwrap();
        assert_eq!(song.title, "Be Still");
        assert_eq!(
            song.lyrics,
            "[Verse 1]\nBe still\nand know\n\n[Chorus]\nHe is God"
        );

        let txt = "Great Is Thy Faithfulness\n\nVerse 1\nGreat is Thy faithfulness\n\nChorus\nMorning by morning\n\nCCLI Song # 123\n(c) Someone\n";
        let id = lib.import_song_file("dl.txt", txt).unwrap().unwrap();
        let song = lib.song(id).unwrap().unwrap();
        assert_eq!(song.title, "Great Is Thy Faithfulness");
        assert_eq!(
            song.lyrics,
            "[Verse 1]\nGreat is Thy faithfulness\n\n[Chorus]\nMorning by morning\n"
        );

        assert!(matches!(
            lib.import_song_file("a.usr", "[File]\n[S A1]\nTitle=x\n"),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn duplicates_and_unusable_files_add_nothing() {
        let lib = Library::open_in_memory().unwrap();
        assert!(lib.import_song_file("a.xml", OPENLYRICS).unwrap().is_some());
        assert_eq!(lib.import_song_file("b.xml", OPENLYRICS).unwrap(), None);
        for (name, body) in [
            ("a.txt", "   \n"),
            ("a.xml", "<note>hi</note>"),
            ("a.xml", "<song><lyrics/></song>"),
            ("a.xml", "<song>"),
        ] {
            assert!(
                matches!(lib.import_song_file(name, body), Err(Error::Invalid(_))),
                "{body}"
            );
        }
        assert_eq!(lib.songs().unwrap().len(), 1);
    }

    #[test]
    fn search_matches_every_word_in_title_or_lyrics_title_hits_first() {
        let lib = Library::open_in_memory().unwrap();
        lib.add_song("Amazing Grace", "[Verse 1]\nHow sweet the sound")
            .unwrap();
        lib.add_song("Be Still", "[Verse 1]\nGrace and peace\nare yours")
            .unwrap();
        lib.add_song("Zion", "Nothing here").unwrap();
        let hits = lib.search_songs("  GRACE ").unwrap();
        let found: Vec<_> = hits
            .iter()
            .map(|h| (h.title.as_str(), h.snippet.as_str()))
            .collect();
        assert_eq!(
            found,
            [("Amazing Grace", ""), ("Be Still", "Grace and peace")]
        );
        assert_eq!(
            lib.search_songs("grace sweet").unwrap()[0].title,
            "Amazing Grace"
        );
        assert_eq!(lib.search_songs("grace sweet").unwrap().len(), 1);
        assert!(lib.search_songs("   ").unwrap().is_empty());
        assert!(lib.search_songs("absent").unwrap().is_empty());
    }
}
