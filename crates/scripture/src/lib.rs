//! Turns typed or spoken text ("John 3:16", "first corinthians thirteen four to eight") into a
//! `PassageRef`. Scans for the first book name, so filler ("let's turn to ...") is ignored.
//! Pure and deterministic: no model, no network.

mod aliases;
mod numbers;

use numbers::parse_number;
use showcore_model::{Book, Lang, PassageRef, VerseRange};

/// First scripture reference found in `text`, or `None`.
///
/// Chapters are validated against the canon's chapter counts; verse numbers are only checked
/// to be >= 1 and ordered, since verse counts differ between versifications.
// shortcut: no fuzzy matching of misheard book names; add edit-distance <= 1 when real STT output shows the need.
pub fn parse(text: &str) -> Option<PassageRef> {
    let tokens = tokenize(text);
    let t: Vec<&str> = tokens.iter().map(String::as_str).collect();
    (0..t.len()).find_map(|i| {
        let (book, used) = match_book(&t, i)?;
        parse_tail(book, &t[i + used..])
    })
}

fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            cur.push(c);
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if matches!(c, ':' | '-' | '–' | '—') {
            out.push(c.to_string());
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn ordinal(w: &str) -> Option<u8> {
    Some(match w {
        "1" | "first" | "1st" | "i" | "one" => 1,
        "2" | "second" | "2nd" | "ii" | "two" => 2,
        "3" | "third" | "3rd" | "iii" | "three" => 3,
        _ => return None,
    })
}

/// Book starting at token `i`, with the number of tokens it consumed.
fn match_book(t: &[&str], i: usize) -> Option<(Book, usize)> {
    let (prefix, start) = match ordinal(t[i]) {
        Some(n) => (format!("{n} "), i + 1),
        None => (String::new(), i),
    };
    (1..=aliases::MAX_WORDS).rev().find_map(|len| {
        let words = t.get(start..start + len)?;
        let book = aliases::lookup(&format!("{prefix}{}", words.join(" ")))?;
        Some((book, start + len - i))
    })
}

#[derive(Default)]
struct Parts {
    chapter: Option<u16>,
    chapter_end: Option<u16>,
    /// The chapter a verse range ends in ("3:16 to 4:2").
    end_chapter: Option<u16>,
    start: Option<u16>,
    end: Option<u16>,
    chapter_keyword: bool,
}

#[derive(PartialEq)]
enum Next {
    Positional,
    Chapter,
    Verse,
}

/// The text with the rest of a book name typed so far ("jo" becomes "John"), for a ghost completion.
/// `None` when the text is not a lone book-name prefix (it already has a chapter) or nothing matches.
/// English and Swahili names both complete, in canon order.
pub fn complete(text: &str) -> Option<String> {
    let typed = text.trim_start();
    let body = typed
        .strip_prefix(|c: char| c.is_ascii_digit())
        .unwrap_or(typed);
    let ok = body.chars().all(|c| c.is_ascii_alphabetic() || c == ' ');
    if typed.len() < 2 || !ok || body.trim().is_empty() || typed.ends_with("  ") {
        return None;
    }
    let q = typed.to_ascii_lowercase();
    Book::all()
        .flat_map(|b| [b.name_in(Lang::En), b.name_in(Lang::Sw)])
        .find_map(|name| {
            let lower = name.to_ascii_lowercase();
            let rest = name.get(q.len()..).filter(|r| !r.is_empty())?;
            (lower.starts_with(&q) && name.is_char_boundary(q.len()))
                .then(|| format!("{typed}{rest}"))
        })
}

fn parse_tail(book: Book, t: &[&str]) -> Option<PassageRef> {
    let mut p = Parts::default();
    let mut next = Next::Positional;
    let mut range = false;
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            ":" | "colon" => {}
            "chapter" | "chapters" | "ch" => next = Next::Chapter,
            "verse" | "verses" | "vs" | "v" => next = Next::Verse,
            "to" | "through" | "thru" | "until" | "till" | "-" | "–" | "—" => range = true,
            w => {
                let (n, used) = match w.parse::<u16>() {
                    Ok(n) => (n, 1),
                    Err(_) => match parse_number(&t[i..]) {
                        Some(x) => x,
                        None => break,
                    },
                };
                i += used;
                let ok = match next {
                    Next::Chapter if range && p.start.is_some() => {
                        p.end_chapter.replace(n).is_none()
                    }
                    Next::Chapter if range && p.chapter.is_some() => {
                        p.chapter_end.replace(n).is_none()
                    }
                    Next::Chapter => {
                        p.chapter = Some(n);
                        p.chapter_keyword = true;
                        true
                    }
                    Next::Verse if range && p.start.is_some() => p.end.replace(n).is_none(),
                    Next::Verse => p.start.replace(n).is_none(),
                    Next::Positional if p.chapter.is_none() => {
                        p.chapter = Some(n);
                        true
                    }
                    Next::Positional if p.start.is_none() && range => {
                        p.chapter_end.replace(n).is_none()
                    }
                    Next::Positional if p.start.is_none() => {
                        p.start = Some(n);
                        true
                    }
                    Next::Positional if range && p.end.is_none() => {
                        p.end = Some(n);
                        // "3:16-4:2": two numbers after the dash are chapter and verse.
                        let mut j = i;
                        while t.get(j) == Some(&":") {
                            j += 1;
                        }
                        let ahead = t.get(j).and_then(|w| match w.parse::<u16>() {
                            Ok(n) => Some((n, 1)),
                            Err(_) => parse_number(&t[j..]),
                        });
                        if let Some((verse, used)) = ahead {
                            i = j + used;
                            p.end_chapter = p.end.replace(verse);
                        }
                        true
                    }
                    Next::Positional => false,
                };
                if !ok {
                    break;
                }
                next = Next::Positional;
                continue;
            }
        }
        i += 1;
    }
    finish(book, p)
}

fn finish(book: Book, p: Parts) -> Option<PassageRef> {
    // "Jude 5" and "Jude 5 to 8" mean verses in single-chapter books.
    let single = book.chapters() == 1 && !p.chapter_keyword && p.start.is_none();
    let (chapter, start, end) = if single {
        (1, p.chapter, p.chapter_end)
    } else {
        (
            p.chapter.or((book.chapters() == 1).then_some(1))?,
            p.start,
            p.end,
        )
    };
    if !(1..=book.chapters()).contains(&chapter) {
        return None;
    }
    // "John 3 to 4", "John 3:16-4:2": the chapter the range ends in, when it is a later one.
    let last = if single {
        None
    } else {
        p.end_chapter.or(p.chapter_end)
    };
    if last.is_some_and(|c| c < chapter || c > book.chapters()) {
        return None;
    }
    let end_chapter = last.filter(|&c| c > chapter);
    let to_end = u16::MAX; // "to the end of the chapter"
    let verses = match (start, end, end_chapter) {
        (None, _, None) => None,
        (None, _, Some(_)) => Some(VerseRange {
            start: 1,
            end: to_end,
            end_chapter,
        }),
        (Some(0), ..) | (_, Some(0), _) => return None,
        (Some(s), None, None) => Some(VerseRange {
            start: s,
            end: s,
            end_chapter,
        }),
        (Some(s), None, Some(_)) => Some(VerseRange {
            start: s,
            end: to_end,
            end_chapter,
        }),
        (Some(s), Some(e), None) if e >= s => Some(VerseRange {
            start: s,
            end: e,
            end_chapter,
        }),
        (Some(s), Some(e), Some(_)) => Some(VerseRange {
            start: s,
            end: e,
            end_chapter,
        }),
        _ => return None,
    };
    Some(PassageRef {
        book,
        chapter,
        verses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghost_completes_a_lone_book_prefix_in_either_language() {
        assert_eq!(super::complete("joh").as_deref(), Some("john"));
        assert_eq!(super::complete("1 jo").as_deref(), Some("1 john"));
        assert_eq!(super::complete("yoh").as_deref(), Some("yohana"));
        assert_eq!(
            super::complete("john"),
            None,
            "a whole name has nothing to add"
        );
        assert_eq!(
            super::complete("john 3"),
            None,
            "a chapter ends the completion"
        );
        assert_eq!(super::complete("j"), None, "one letter is too vague");
    }

    fn show(text: &str) -> String {
        parse(text).map_or_else(|| "none".into(), |p| p.to_string())
    }

    #[test]
    fn typed_forms() {
        for (input, want) in [
            ("John 3:16", "John 3:16"),
            ("JOHN 3:16", "John 3:16"),
            ("john 3:16-18", "John 3:16-18"),
            ("John 3:16–18", "John 3:16-18"),
            ("1 Cor 13:4-8", "1 Corinthians 13:4-8"),
            ("Gen. 1:1", "Genesis 1:1"),
            ("Ps 119:105-110", "Psalms 119:105-110"),
            ("Psalm 23", "Psalms 23"),
            ("2 Timothy 3:16", "2 Timothy 3:16"),
            ("ii timothy 3:16", "2 Timothy 3:16"),
            ("2nd peter 1:3", "2 Peter 1:3"),
            ("Song of Solomon 2:1", "Song of Solomon 2:1"),
            ("Revelation 22", "Revelation 22"),
        ] {
            assert_eq!(show(input), want, "{input}");
        }
    }

    #[test]
    fn spoken_forms() {
        for (input, want) in [
            ("john three sixteen", "John 3:16"),
            ("john three sixteen to eighteen", "John 3:16-18"),
            (
                "first corinthians thirteen four to eight",
                "1 Corinthians 13:4-8",
            ),
            (
                "Let's turn to Romans chapter eight verse twenty eight",
                "Romans 8:28",
            ),
            ("romans eight twenty eight", "Romans 8:28"),
            ("psalm twenty three", "Psalms 23"),
            ("psalm one hundred nineteen one oh five", "Psalms 119:105"),
            ("genesis chapter one verse one", "Genesis 1:1"),
            ("first john one nine", "1 John 1:9"),
            ("second timothy three sixteen", "2 Timothy 3:16"),
            (
                "Open your Bibles to Matthew 5, verses 3 through 12",
                "Matthew 5:3-12",
            ),
            ("john twenty one", "John 21"),
            ("revelation twenty two", "Revelation 22"),
            ("the gospel of john chapter one", "John 1"),
        ] {
            assert_eq!(show(input), want, "{input}");
        }
    }

    #[test]
    fn single_chapter_books_take_verses() {
        for (input, want) in [
            ("Jude 5", "Jude 1:5"),
            ("jude five to eight", "Jude 1:5-8"),
            ("Jude 1:5", "Jude 1:5"),
            ("jude verse five", "Jude 1:5"),
            ("Philemon 6", "Philemon 1:6"),
            ("Second John 5", "2 John 1:5"),
        ] {
            assert_eq!(show(input), want, "{input}");
        }
    }

    #[test]
    fn ranges_may_cross_chapters() {
        for (input, want) in [
            ("john 3 to 4", "John 3-4"),
            ("john 3:16-4:2", "John 3:16-4:2"),
            ("john three sixteen to four two", "John 3:16-4:2"),
            ("john 3 verse 16 to chapter 4 verse 2", "John 3:16-4:2"),
            ("john 3 verse 16 to chapter 4", "John 3:16-4"),
            ("john chapter 3 to chapter 4", "John 3-4"),
            ("john 3:16-18", "John 3:16-18"),
            ("john 3 to 3", "John 3"),
        ] {
            assert_eq!(show(input), want, "{input}");
        }
    }

    #[test]
    fn rejects_non_references() {
        for input in [
            "",
            "turn to john",
            "the next song is nice",
            "psalm",
            "revelation 23",
            "john 22",
            "john 4 to 3",
            "john 3 to 22",
            "john 3:18-16",
            "john 3:0",
            "one thing is certain",
        ] {
            assert_eq!(show(input), "none", "{input}");
        }
    }

    #[test]
    fn trailing_words_do_not_change_the_reference() {
        assert_eq!(show("john 3:16 and that is the gospel"), "John 3:16");
        assert_eq!(show("john three sixteen to the people"), "John 3:16");
    }

    #[test]
    fn first_reference_wins() {
        assert_eq!(show("compare romans 8:28 with john 3:16"), "Romans 8:28");
    }

    #[test]
    fn every_book_name_resolves_to_itself() {
        for book in Book::all() {
            let got = parse(&format!("{} 1", book.name())).map(|p| p.book);
            assert_eq!(got, Some(book), "{}", book.name());
        }
    }

    #[test]
    fn swahili_names_resolve() {
        for book in Book::all() {
            let name = book.name_in(showcore_model::Lang::Sw).to_lowercase();
            let got = parse(&format!("{name} 1")).map(|p| p.book);
            assert_eq!(got, Some(book), "{name}");
        }
        assert_eq!(show("yohana 3:16"), "John 3:16");
        assert_eq!(show("1 wakorintho 13"), "1 Corinthians 13");
    }

    #[test]
    fn aliases_are_unique_across_books() {
        let mut seen = std::collections::HashMap::new();
        for (alias, book) in aliases::all() {
            if let Some(prev) = seen.insert(alias, book) {
                panic!("alias {alias:?} used by book index {prev} and {book}");
            }
        }
    }
}
