//! Looks lyrics up on lrclib.net (free, no key) so a song can be typed in from a title.

use serde::Serialize;
use std::time::Duration;

#[derive(Debug, PartialEq, Serialize)]
pub struct LyricsHit {
    pub title: String,
    pub artist: String,
    pub lyrics: String,
}

/// At most 8 hits that carry plain lyrics; instrumentals and empty entries are dropped.
pub fn parse(json: &str) -> Result<Vec<LyricsHit>, String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |v: &serde_json::Value, key: &str| v[key].as_str().unwrap_or("").trim().to_string();
    Ok(list
        .iter()
        .map(|v| LyricsHit {
            title: text(v, "trackName"),
            artist: text(v, "artistName"),
            lyrics: text(v, "plainLyrics"),
        })
        .filter(|h| !h.lyrics.is_empty())
        .take(8)
        .collect())
}

pub fn search(query: &str) -> Result<Vec<LyricsHit>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let body = agent
        .get("https://lrclib.net/api/search")
        .query("q", query)
        .call()
        .map_err(|e| format!("could not reach lrclib.net: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse(&body)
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
        assert!(parse("not json").is_err());
    }
}
