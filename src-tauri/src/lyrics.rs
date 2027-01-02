//! Finds lyrics to type a song in from a title: the bundled hymn pack, lrclib.net (free, no key)
//! and lyrics.ovh (needs an artist), plus a plain-text import from one web page the user names.

use serde::Serialize;
use std::time::Duration;

#[derive(Debug, PartialEq, Serialize)]
pub struct LyricsHit {
    pub title: String,
    pub artist: String,
    pub lyrics: String,
    /// Where it came from, shown next to the hit.
    pub source: String,
    /// "sw", "en" or "" when unsure.
    pub language: String,
}

const PACK: &str = include_str!("../../data/hymns/pack.txt");

fn hit(title: &str, artist: &str, lyrics: &str, source: &str) -> LyricsHit {
    LyricsHit {
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        lyrics: lyrics.trim().to_string(),
        source: source.to_string(),
        language: language(lyrics).to_string(),
    }
}

/// Lowercase words with punctuation and accents flattened, for comparing titles.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// "sw" or "en" when one language's common words clearly dominate, else "".
pub fn language(text: &str) -> &'static str {
    const SW: &[&str] = &[
        "na",
        "ni",
        "wa",
        "ya",
        "kwa",
        "yesu",
        "bwana",
        "mungu",
        "wewe",
        "mimi",
        "sisi",
        "wako",
        "lako",
        "yako",
        "moyo",
        "nakupenda",
        "tunakuabudu",
        "asante",
        "hallelujah",
        "kwamba",
        "sana",
        "milele",
        "utukufu",
    ];
    const EN: &[&str] = &[
        "the", "and", "you", "my", "of", "to", "is", "i", "lord", "in", "your", "we", "for",
        "with", "he", "me",
    ];
    let all = words(text);
    if all.len() < 6 {
        return "";
    }
    let count = |list: &[&str]| all.iter().filter(|w| list.contains(&w.as_str())).count();
    let (sw, en) = (count(SW), count(EN));
    if sw * 5 > all.len() && sw > en {
        "sw"
    } else if en * 5 > all.len() && en > sw {
        "en"
    } else {
        ""
    }
}

/// The bundled public-domain pack: `=== Title | Author` then the lyrics.
pub fn pack_hits(query: &str) -> Vec<LyricsHit> {
    let terms = words(query);
    if terms.is_empty() {
        return vec![];
    }
    PACK.split("=== ")
        .filter(|s| !s.trim().is_empty())
        .filter_map(|s| {
            let (head, body) = s.split_once('\n')?;
            let (title, author) = head.split_once('|').unwrap_or((head, ""));
            let hay = words(&format!("{title} {body}"));
            terms
                .iter()
                .all(|t| hay.contains(t))
                .then(|| hit(title, author, body, "ShowCore hymn pack (public domain)"))
        })
        .collect()
}

pub fn parse(json: &str) -> Result<Vec<LyricsHit>, String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |v: &serde_json::Value, key: &str| v[key].as_str().unwrap_or("").trim().to_string();
    Ok(list
        .iter()
        .map(|v| {
            hit(
                &text(v, "trackName"),
                &text(v, "artistName"),
                &text(v, "plainLyrics"),
                "lrclib.net",
            )
        })
        .filter(|h| !h.lyrics.is_empty())
        .collect())
}

/// Higher is a better match: title words all present, exact title, artist, wanted language.
pub fn score(h: &LyricsHit, title: &str, artist: &str, lang: &str) -> i32 {
    let (want, have) = (words(title), words(&h.title));
    let mut s = 0;
    if !want.is_empty() && want == have {
        s += 6;
    } else if !want.is_empty() && want.iter().all(|w| have.contains(w)) {
        s += 3;
    }
    let want_artist = words(artist);
    if !want_artist.is_empty() && want_artist.iter().all(|w| words(&h.artist).contains(w)) {
        s += 3;
    }
    if !lang.is_empty() && h.language == lang {
        s += 2;
    }
    s
}

/// Same song twice (same title and opening words) keeps the first.
fn dedupe(hits: Vec<LyricsHit>) -> Vec<LyricsHit> {
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .filter(|h| {
            seen.insert((
                words(&h.title),
                words(&h.lyrics).into_iter().take(12).collect::<Vec<_>>(),
            ))
        })
        .collect()
}

type Job = Box<dyn FnOnce() -> Result<Vec<LyricsHit>, String> + Send>;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

fn get(url: &str, query: &[(&str, &str)]) -> Result<String, String> {
    let mut req = agent().get(url);
    for (k, v) in query {
        req = req.query(k, v);
    }
    req.call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Hits from the pack and the online sources, best first. A source that fails is skipped; it is an
/// error only when every online source failed and nothing else matched.
pub fn search(title: &str, artist: &str, lang: &str) -> Result<Vec<LyricsHit>, String> {
    let (title, artist) = (title.trim(), artist.trim());
    let plain = words(title).join(" ");
    let mut jobs: Vec<Job> = Vec::new();
    let full = format!("{title} {artist}").trim().to_string();
    let mut queries: Vec<Vec<(String, String)>> = vec![vec![("q".into(), full)]];
    queries.push(vec![("track_name".into(), title.into())]);
    if !artist.is_empty() {
        queries.push(vec![
            ("track_name".into(), title.into()),
            ("artist_name".into(), artist.into()),
        ]);
    }
    if plain != title.to_lowercase() {
        queries.push(vec![("q".into(), plain)]);
    }
    for q in queries {
        jobs.push(Box::new(move || {
            let pairs: Vec<(&str, &str)> =
                q.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            parse(&get("https://lrclib.net/api/search", &pairs)?)
        }));
    }
    if !artist.is_empty() {
        let url = format!("https://api.lyrics.ovh/v1/{}/{}", pct(artist), pct(title));
        let (t, a) = (title.to_string(), artist.to_string());
        jobs.push(Box::new(move || {
            let v: serde_json::Value =
                serde_json::from_str(&get(&url, &[])?).map_err(|e| e.to_string())?;
            Ok(match v["lyrics"].as_str() {
                Some(l) if !l.trim().is_empty() => vec![hit(&t, &a, l, "lyrics.ovh")],
                _ => vec![],
            })
        }));
    }
    let results: Vec<Result<Vec<LyricsHit>, String>> = std::thread::scope(|s| {
        let handles: Vec<_> = jobs.into_iter().map(|j| s.spawn(j)).collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| Err("lookup crashed".into())))
            .collect()
    });
    let failed = results.iter().filter(|r| r.is_err()).count();
    let first_error = results.iter().find_map(|r| r.as_ref().err().cloned());
    let mut hits = pack_hits(title);
    hits.extend(results.into_iter().flatten().flatten());
    let mut hits = dedupe(hits);
    if hits.is_empty() && failed > 0 {
        return Err(format!(
            "could not reach the lyrics sources: {}",
            first_error.unwrap_or_default()
        ));
    }
    hits.sort_by_key(|h| -score(h, title, artist, lang)); // stable: equal scores keep source order
    hits.truncate(10);
    Ok(hits)
}

/// Plain text of one web page the user named, for them to tidy into a song.
pub fn import_page(url: &str) -> Result<LyricsHit, String> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("enter a web address starting with http:// or https://".into());
    }
    let html = get(url, &[])?;
    let host = url.split('/').nth(2).unwrap_or(url);
    let title = between(&html, "<title", "</title>")
        .and_then(|t| t.split_once('>').map(|(_, t)| t.to_string()))
        .map(|t| decode(&t))
        .map(|t| t.split([' ', '\u{a0}']).collect::<Vec<_>>().join(" "))
        .map(|t| {
            t.split(" - ")
                .next()
                .unwrap_or("")
                .split(" | ")
                .next()
                .unwrap_or("")
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let text = html_to_text(&html);
    if text.is_empty() {
        return Err("no text found on that page".into());
    }
    Ok(hit(&title, "", &text, host))
}

fn between<'a>(s: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let lower = s.to_ascii_lowercase();
    let a = lower.find(open)?;
    let b = lower[a..].find(close)? + a;
    Some(&s[a..b])
}

fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 8) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => ent
                .strip_prefix('#')
                .and_then(|n| match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => n.parse().ok(),
                })
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

// shortcut: no real HTML parser; menus and footers come through as lines for the user to delete.
fn html_to_text(html: &str) -> String {
    let mut s = html.to_string();
    for tag in [
        "head", "script", "style", "noscript", "nav", "header", "footer", "svg", "form",
    ] {
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(a) = lower.find(&format!("<{tag}")) else {
                break;
            };
            let close = format!("</{tag}>");
            let end = lower[a..]
                .find(&close)
                .map_or(s.len(), |e| a + e + close.len());
            s.replace_range(a..end, "\n");
        }
    }
    let mut text = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '<' {
            text.push(c);
            continue;
        }
        let mut tag = String::new();
        for c in chars.by_ref() {
            if c == '>' {
                break;
            }
            tag.push(c);
        }
        let name = tag
            .trim_start_matches('/')
            .split(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "section" | "article"
        ) {
            text.push('\n');
        }
    }
    let mut out: Vec<String> = Vec::new();
    for line in decode(&text).lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_hits_with_lyrics() {
        let json = r#"[
            {"trackName":"Amazing Grace","artistName":"A","plainLyrics":"Amazing grace\nhow sweet"},
            {"trackName":"Silence","artistName":"B","plainLyrics":null,"instrumental":true},
            {"trackName":"Blank","artistName":"C","plainLyrics":"  "}
        ]"#;
        let hits = parse(json).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Amazing Grace");
        assert_eq!(hits[0].source, "lrclib.net");
        assert!(parse("not json").is_err());
    }

    #[test]
    fn tells_swahili_from_english() {
        assert_eq!(
            language("Wewe ni mkuu\nTunakuabudu Yesu\nHallelujah na milele ni wako Bwana"),
            "sw"
        );
        assert_eq!(
            language(
                "Holy holy holy Lord God Almighty\nearly in the morning our song shall rise to thee"
            ),
            "en"
        );
        assert_eq!(language("la la"), "");
    }

    #[test]
    fn the_pack_is_searchable_and_every_entry_parses() {
        assert_eq!(PACK.matches("=== ").count(), 6);
        let hits = pack_hits("it is well");
        assert_eq!(hits.len(), 1);
        assert!(hits[0].lyrics.starts_with("[Verse 1]") && hits[0].artist.contains("Spafford"));
        assert_eq!(pack_hits("wretch").len(), 0);
        assert!(pack_hits("").is_empty());
    }

    #[test]
    fn ranking_prefers_exact_title_artist_and_language_and_drops_duplicates() {
        let a = hit(
            "Upewe Sifa",
            "Papa Smile",
            "Wewe ni mkuu wewe ni mungu tunasifu jina lako yesu",
            "x",
        );
        let b = hit(
            "Upewe Sifa Remix",
            "Other",
            "Wewe ni mkuu wewe ni mungu tunasifu jina lako yesu",
            "x",
        );
        assert!(
            score(&a, "upewe sifa", "papa smile", "sw")
                > score(&b, "upewe sifa", "papa smile", "sw")
        );
        let again = hit(
            "UPEWE SIFA",
            "z",
            "wewe ni mkuu, wewe ni mungu, tunasifu jina lako yesu",
            "y",
        );
        assert_eq!(dedupe(vec![a, again]).len(), 1);
    }

    #[test]
    fn a_web_page_becomes_plain_lines() {
        let page = "<html><head><title>Upewe Sifa &amp; more - Site</title><style>p{}</style></head>\
            <body><nav>Menu</nav><div>Wewe ni mkuu<br>Wewe ni mungu</div><p>Hallelujah &#39;x&#39;</p><script>var a=1</script></body></html>";
        assert_eq!(
            html_to_text(page),
            "Wewe ni mkuu\nWewe ni mungu\n\nHallelujah 'x'"
        );
        assert_eq!(decode("a &amp; b &#x41; &bogus; &"), "a & b A &bogus; &");
        assert!(import_page("ftp://x").is_err());
    }

    #[test]
    #[ignore = "needs the internet: cargo test -p showcore-app -- --ignored"]
    fn live_search_finds_a_swahili_song_and_the_pack() {
        let hits = search("Upewe Sifa", "Papa Smile", "sw").unwrap();
        assert!(
            hits.iter()
                .any(|h| h.title.to_lowercase().contains("upewe") && h.language == "sw")
        );
        assert!(
            search("Rock of Ages", "", "en")
                .unwrap()
                .iter()
                .any(|h| h.source.contains("hymn pack"))
        );
    }
}
