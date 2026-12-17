//! Songs are stored as plain lyrics text; slides are derived from it.
//!
//! Format: `[Verse 1]` starts a section, a blank line starts a new slide within it, and a
//! header with no lines under it repeats the earlier section of the same name:
//!
//! ```text
//! [Verse 1]
//! line one
//! line two
//!
//! [Chorus]
//! chorus line
//!
//! [Verse 2]
//! ...
//!
//! [Chorus]
//! ```
//!
//! Also understood, so songs pasted from other programs work without editing: a bare known label
//! on its own line (`Verse 2`, `Chorus:`, `Bridge`, `Pre-Chorus`, roman numerals); ChordPro chords
//! (`[Am]` inline, or a line that is only chords) and OpenSong chord lines (starting with `.`),
//! which are dropped so they never reach the projector; and sections longer than [`MAX_LINES`],
//! which are split into evenly sized slides.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub title: String,
    pub lyrics: String,
    /// The same lyrics in a second language, written with the same sections and slide breaks; shown under
    /// each slide. Slides are paired by position, so a section that is shorter or longer simply goes unpaired.
    #[serde(default)]
    pub translation: String,
    /// 40-100: this song's text size as a percent of the largest that fits (on top of the theme's).
    #[serde(default = "full_size")]
    pub text_size: u8,
}

fn full_size() -> u8 {
    100
}

/// Colour marks in lyrics: `{#ff0000}red words{/}`. Returns (text, colour) runs; a mark that is not a
/// valid `{#rrggbb}` or `{/}` stays as ordinary text.
pub fn runs(line: &str) -> Vec<(String, Option<String>)> {
    fn push(out: &mut Vec<(String, Option<String>)>, text: &str, colour: &Option<String>) {
        if !text.is_empty() {
            out.push((text.to_string(), colour.clone()));
        }
    }
    let mut out = Vec::new();
    let (mut rest, mut colour) = (line, None);
    while let Some(at) = rest.find('{') {
        push(&mut out, &rest[..at], &colour);
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("{/}") {
            (colour, rest) = (None, after);
        } else if let Some(c) = tail
            .get(1..8)
            .filter(|c| crate::theme::is_hex_color(c) && tail.get(8..9) == Some("}"))
        {
            (colour, rest) = (Some(c.to_ascii_lowercase()), &tail[9..]);
        } else {
            push(&mut out, "{", &colour);
            rest = &tail[1..];
        }
    }
    push(&mut out, rest, &colour);
    out
}

/// `line` without colour marks.
pub fn plain(line: &str) -> String {
    runs(line).into_iter().map(|(t, _)| t).collect()
}

/// One screenful of lyrics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slide {
    /// Section name, e.g. "Chorus"; empty for text before the first header.
    pub label: String,
    pub lines: Vec<String>,
}

impl Song {
    pub fn slides(&self) -> Vec<Slide> {
        slides(&self.lyrics)
    }
}

/// Most lyric lines on one slide before a section is split.
pub const MAX_LINES: usize = 6;

const LABELS: [&str; 11] = [
    "verse",
    "chorus",
    "pre-chorus",
    "prechorus",
    "bridge",
    "intro",
    "outro",
    "tag",
    "refrain",
    "hook",
    "ending",
];

/// `Chorus`, `verse 2:` or `Verse IV` as a section name, tidied so repeats match; `None` for ordinary text.
fn plain_label(line: &str) -> Option<String> {
    let line = line.strip_suffix(':').unwrap_or(line).trim();
    let (word, num) = match line.split_once(' ') {
        Some((w, n)) => (w, Some(n.trim())),
        None => (line, None),
    };
    let lower = word.to_ascii_lowercase();
    let known = LABELS.contains(&lower.as_str())
        || matches!(
            lower.as_str(),
            "interlude" | "coda" | "pre" | "instrumental"
        );
    let num_ok = num.is_none_or(|n| {
        !n.is_empty()
            && (n.chars().all(|c| c.is_ascii_digit()) || n.chars().all(|c| "ivxIVX".contains(c)))
    });
    if !known || !num_ok {
        return None;
    }
    let mut label = lower
        .split('-')
        .map(|w| w[..1].to_ascii_uppercase() + &w[1..])
        .collect::<Vec<_>>()
        .join("-");
    if let Some(n) = num {
        label = format!("{label} {}", n.to_ascii_uppercase());
    }
    Some(label)
}

/// A chord symbol such as `Am`, `F#m7`, `Cmaj7`, `G/B`.
fn is_chord(s: &str) -> bool {
    const PARTS: [&str; 10] = ["maj", "min", "dim", "aug", "sus", "add", "m", "M", "+", "-"];
    let one = |c: &str| {
        let mut rest = c
            .strip_prefix(['A', 'B', 'C', 'D', 'E', 'F', 'G'])
            .unwrap_or(c);
        if rest.len() == c.len() {
            return false;
        }
        loop {
            let next = rest
                .strip_prefix([
                    '#', 'b', '(', ')', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
                ])
                .or_else(|| PARTS.iter().find_map(|p| rest.strip_prefix(p)));
            match next {
                Some(n) => rest = n,
                None => return rest.is_empty(),
            }
        }
    };
    s.trim().split('/').all(one)
}

/// `line` without `[chord]` marks; empty when the line held only chords.
fn strip_chords(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        match rest[open..].find(']') {
            Some(len) if is_chord(&rest[open + 1..open + len]) => {
                out.push_str(&rest[..open]);
                rest = &rest[open + len + 1..];
            }
            Some(len) => {
                out.push_str(&rest[..open + len + 1]);
                rest = &rest[open + len + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Splits `lines` into the fewest slides of at most [`MAX_LINES`], as even as possible (13 lines: 5 + 4 + 4).
fn balanced(lines: Vec<String>) -> Vec<Vec<String>> {
    let pages = lines.len().div_ceil(MAX_LINES).max(1);
    let (base, extra) = (lines.len() / pages, lines.len() % pages);
    let mut rest = lines.into_iter();
    (0..pages)
        .map(|i| rest.by_ref().take(base + usize::from(i < extra)).collect())
        .collect()
}

pub fn slides(lyrics: &str) -> Vec<Slide> {
    // (label, slides as lists of lines); the last slide of a section is always the one being filled.
    let mut sections: Vec<(String, Vec<Vec<String>>)> = vec![(String::new(), vec![vec![]])];
    for raw in lyrics.lines().map(str::trim) {
        let (_, parts) = sections.last_mut().expect("sections starts non-empty");
        let header = raw
            .strip_prefix('[')
            .and_then(|l| l.strip_suffix(']'))
            .filter(|l| !l.contains(['[', ']']) && !is_chord(l))
            .map(str::trim)
            .or(Some(raw).filter(|l| plain_label(l).is_some()));
        if let Some(label) = header {
            let label = plain_label(label).unwrap_or_else(|| label.to_string());
            sections.push((label, vec![vec![]]));
            continue;
        }
        if raw.starts_with('.') {
            continue; // OpenSong chord line
        }
        let line = strip_chords(raw);
        if line.is_empty() && !raw.is_empty() {
            continue; // chords only: not a slide break
        }
        if line.is_empty() {
            if !parts.last().is_some_and(Vec::is_empty) {
                parts.push(vec![]);
            }
        } else {
            parts
                .last_mut()
                .expect("section has a current slide")
                .push(line.to_string());
        }
    }
    for (_, parts) in &mut sections {
        *parts = std::mem::take(parts)
            .into_iter()
            .filter(|p| !p.is_empty())
            .flat_map(balanced)
            .collect();
    }

    let mut out = Vec::new();
    for i in 0..sections.len() {
        let (label, parts) = &sections[i];
        let parts = if parts.is_empty() && !label.is_empty() {
            sections[..i]
                .iter()
                .rev()
                .find(|(l, p)| l == label && !p.is_empty())
                .map(|(_, p)| p)
        } else {
            Some(parts)
        };
        for lines in parts.into_iter().flatten() {
            out.push(Slide {
                label: label.clone(),
                lines: lines.clone(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(lyrics: &str) -> Vec<(String, Vec<String>)> {
        slides(lyrics)
            .into_iter()
            .map(|s| (s.label, s.lines))
            .collect()
    }

    fn entry(label: &str, lines: &[&str]) -> (String, Vec<String>) {
        (label.into(), lines.iter().map(|l| l.to_string()).collect())
    }

    #[test]
    fn colour_marks_become_runs_and_bad_marks_stay_text() {
        let red = |t: &str| (t.to_string(), Some("#ff0000".to_string()));
        let none = |t: &str| (t.to_string(), None);
        assert_eq!(
            runs("a {#FF0000}b c{/} d"),
            [none("a "), red("b c"), none(" d")]
        );
        assert_eq!(runs("{#ff0000}to the end"), [red("to the end")]);
        assert_eq!(plain("{#ff0000}x{/}{y} {#zzzzzz}"), "x{y} {#zzzzzz}");
    }

    #[test]
    fn blank_lines_split_slides_and_headers_label_them() {
        let lyrics = "[Verse 1]\n a1 \nb1\n\nc1\n\n\n[Chorus]\nx\ny\n";
        assert_eq!(
            summary(lyrics),
            [
                entry("Verse 1", &["a1", "b1"]),
                entry("Verse 1", &["c1"]),
                entry("Chorus", &["x", "y"]),
            ]
        );
    }

    #[test]
    fn a_header_without_lines_repeats_the_earlier_section() {
        let lyrics = "[Verse 1]\nv1\n\n[Chorus]\nc1\n\nc2\n\n[Verse 2]\nv2\n\n[Chorus]\n";
        let labels: Vec<_> = slides(lyrics)
            .into_iter()
            .map(|s| s.lines[0].clone())
            .collect();
        assert_eq!(labels, ["v1", "c1", "c2", "v2", "c1", "c2"]);
    }

    #[test]
    fn long_sections_split_evenly_and_short_ones_stay_whole() {
        let block = |n: usize| {
            (1..=n)
                .map(|i| format!("l{i}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let sizes = |n| {
            slides(&format!("[Verse 1]\n{}", block(n)))
                .iter()
                .map(|s| s.lines.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(sizes(6), [6]);
        assert_eq!(sizes(7), [4, 3]);
        assert_eq!(sizes(10), [5, 5]);
        assert_eq!(sizes(13), [5, 4, 4]);
    }

    #[test]
    fn bare_labels_are_headers_and_match_bracketed_repeats() {
        let lyrics = "Verse 1:\nv1\n\nCHORUS\nc1\n\nverse iv\nv4\n\n[Chorus]\n\nPre-Chorus\np\n";
        let got: Vec<_> = slides(lyrics)
            .into_iter()
            .map(|s| (s.label, s.lines[0].clone()))
            .collect();
        let want = [
            ("Verse 1", "v1"),
            ("Chorus", "c1"),
            ("Verse IV", "v4"),
            ("Chorus", "c1"),
            ("Pre-Chorus", "p"),
        ];
        assert_eq!(got, want.map(|(l, t)| (l.to_string(), t.to_string())));
        // An ordinary line that merely starts with a label word is lyrics.
        assert_eq!(summary("Chorus of angels sing")[0].0, "");
    }

    #[test]
    fn chords_never_reach_the_slide() {
        let lyrics = "[Verse 1]\n[C]Amazing [G/B]grace, how [Am7]sweet\n[F#m] [Bb]\n.C    G\nthe sound [D]\n\n[Am]\nnext";
        assert_eq!(
            summary(lyrics),
            [
                entry("Verse 1", &["Amazing grace, how sweet", "the sound"]),
                entry("Verse 1", &["next"])
            ]
        );
        // Square brackets that are not chords stay.
        assert_eq!(
            summary("[Verse 1]\nHe said [softly] go")[0].1,
            ["He said [softly] go"]
        );
    }

    #[test]
    fn text_before_any_header_has_an_empty_label() {
        assert_eq!(
            summary("just words\nmore"),
            [entry("", &["just words", "more"])]
        );
    }

    #[test]
    fn empty_lyrics_and_unknown_repeats_give_no_slides() {
        assert!(slides("").is_empty());
        assert!(slides("  \n\n").is_empty());
        assert!(slides("[Chorus]\n").is_empty());
        assert_eq!(slides("[Verse 1]\nv\n\n[Bridge]\n").len(), 1);
    }
}
