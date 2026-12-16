//! Planning Center Services: reads a plan's order of service so it can become a showcore service.
//! A Personal Access Token (App ID and secret, made at api.planningcenteronline.com/oauth/applications)
//! is sent as HTTP Basic auth. Songs come in with the lyrics of the arrangement chosen in the plan.
// shortcut: the arrangement's lyrics are imported once each, as stored; the plan's own section order
// (a repeated chorus) is not applied. Media, headers and attachments are not imported.
// Only the first 100 items of a plan and 15 future and 15 past plans are read.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

pub const BASE: &str = "https://api.planningcenteronline.com/services/v2";

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Creds {
    pub app_id: String,
    #[serde(skip_serializing)]
    pub secret: String,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Named {
    pub id: String,
    pub name: String,
}

/// What one plan item becomes.
#[derive(Debug, PartialEq)]
pub enum Entry {
    Song {
        title: String,
        lyrics: String,
    },
    /// Any other item: one slide with its title and notes.
    Text {
        title: String,
        text: String,
    },
    /// Left out, and why, for the report.
    Skipped(String),
}

fn get(base: &str, c: &Creds, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    if c.app_id.is_empty() || c.secret.is_empty() {
        return Err("Enter the Planning Center App ID and secret first".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let auth = format!(
        "Basic {}",
        STANDARD.encode(format!("{}:{}", c.app_id, c.secret))
    );
    let mut request = agent
        .get(format!("{base}{path}"))
        .header("Authorization", auth);
    for (k, v) in query {
        request = request.query(k, v);
    }
    let body = request
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(401 | 403) => {
                "Planning Center refused the App ID or secret".to_string()
            }
            ureq::Error::StatusCode(404) => "Planning Center has no such plan".to_string(),
            e => format!("could not reach Planning Center: {e}"),
        })?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| format!("unexpected answer from Planning Center: {e}"))
}

fn data(doc: &Value) -> impl Iterator<Item = &Value> {
    doc["data"].as_array().into_iter().flatten()
}

fn attr<'a>(v: &'a Value, name: &str) -> &'a str {
    v["attributes"][name].as_str().unwrap_or_default().trim()
}

pub fn service_types(base: &str, c: &Creds) -> Result<Vec<Named>, String> {
    let doc = get(
        base,
        c,
        "/service_types",
        &[("per_page", "100"), ("order", "name")],
    )?;
    Ok(data(&doc)
        .filter_map(|t| {
            Some(Named {
                id: t["id"].as_str()?.to_string(),
                name: attr(t, "name").to_string(),
            })
        })
        .collect())
}

fn plan_name(p: &Value) -> String {
    let (dates, title) = (attr(p, "dates"), attr(p, "title"));
    let title = if title.is_empty() {
        attr(p, "series_title")
    } else {
        title
    };
    [dates, title]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Upcoming plans soonest first, then the most recent past ones.
pub fn plans(base: &str, c: &Creds, service_type: &str) -> Result<Vec<Named>, String> {
    let path = format!("/service_types/{}/plans", path_id(service_type)?);
    let mut out = vec![];
    for (filter, order) in [("future", "sort_date"), ("past", "-sort_date")] {
        let doc = get(
            base,
            c,
            &path,
            &[("filter", filter), ("order", order), ("per_page", "15")],
        )?;
        out.extend(data(&doc).filter_map(|p| {
            Some(Named {
                id: p["id"].as_str()?.to_string(),
                name: plan_name(p),
            })
        }));
    }
    Ok(out)
}

/// An id from the request goes into a URL path: digits only.
fn path_id(id: &str) -> Result<&str, String> {
    if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(id)
    } else {
        Err("not a Planning Center id".into())
    }
}

pub fn items(base: &str, c: &Creds, service_type: &str, plan: &str) -> Result<Vec<Entry>, String> {
    let path = format!(
        "/service_types/{}/plans/{}/items",
        path_id(service_type)?,
        path_id(plan)?
    );
    let doc = get(
        base,
        c,
        &path,
        &[("include", "song,arrangement"), ("per_page", "100")],
    )?;
    Ok(entries(&doc))
}

fn included<'a>(doc: &'a Value, kind: &str, id: Option<&str>) -> Option<&'a Value> {
    let id = id?;
    doc["included"]
        .as_array()?
        .iter()
        .find(|i| i["type"] == kind && i["id"] == id)
}

pub fn entries(doc: &Value) -> Vec<Entry> {
    let mut out = vec![];
    for item in data(doc) {
        let title = attr(item, "title");
        let related = |name: &str| item["relationships"][name]["data"]["id"].as_str();
        match attr(item, "item_type") {
            "header" => {}
            "song" => {
                let song = included(doc, "Song", related("song"));
                let lyrics = included(doc, "Arrangement", related("arrangement"))
                    .map_or("", |a| attr(a, "lyrics"));
                let title = song
                    .map(|s| attr(s, "title"))
                    .filter(|t| !t.is_empty())
                    .unwrap_or(title);
                out.push(if lyrics.is_empty() {
                    Entry::Skipped(format!("{title}: no lyrics in Planning Center"))
                } else {
                    Entry::Song {
                        title: title.to_string(),
                        lyrics: lyrics.to_string(),
                    }
                });
            }
            "media" => out.push(Entry::Skipped(format!("{title}: media is not imported"))),
            _ if title.is_empty() => {}
            _ => {
                let notes = attr(item, "description");
                let text = if notes.is_empty() {
                    title.to_string()
                } else {
                    format!("{title}\n{notes}")
                };
                out.push(Entry::Text {
                    title: title.to_string(),
                    text,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(String, String)>>>;

    fn plan_items() -> Value {
        json!({
            "data": [
                {"id": "1", "attributes": {"title": "Worship", "item_type": "header"}},
                {"id": "2", "attributes": {"title": "Welcome", "item_type": "item", "description": " Stand please "}},
                {"id": "3", "attributes": {"title": "Amazing Grace (item title)", "item_type": "song"},
                 "relationships": {"song": {"data": {"type": "Song", "id": "10"}}, "arrangement": {"data": {"type": "Arrangement", "id": "20"}}}},
                {"id": "4", "attributes": {"title": "Lost Song", "item_type": "song"},
                 "relationships": {"song": {"data": {"type": "Song", "id": "11"}}, "arrangement": {"data": {"type": "Arrangement", "id": "21"}}}},
                {"id": "5", "attributes": {"title": "Intro video", "item_type": "media"}},
                {"id": "6", "attributes": {"title": "Offering", "item_type": "item", "description": ""}},
                {"id": "7", "attributes": {"title": "", "item_type": "item"}}
            ],
            "included": [
                {"type": "Song", "id": "10", "attributes": {"title": "Amazing Grace"}},
                {"type": "Arrangement", "id": "20", "attributes": {"lyrics": "Verse 1\nAmazing grace\n\nChorus\nHow sweet"}},
                {"type": "Song", "id": "11", "attributes": {"title": "Lost Song"}},
                {"type": "Arrangement", "id": "21", "attributes": {"lyrics": "  "}}
            ]
        })
    }

    #[test]
    fn plan_items_become_songs_text_and_a_skip_report() {
        assert_eq!(
            entries(&plan_items()),
            vec![
                Entry::Text {
                    title: "Welcome".into(),
                    text: "Welcome\nStand please".into()
                },
                Entry::Song {
                    title: "Amazing Grace".into(),
                    lyrics: "Verse 1\nAmazing grace\n\nChorus\nHow sweet".into()
                },
                Entry::Skipped("Lost Song: no lyrics in Planning Center".into()),
                Entry::Skipped("Intro video: media is not imported".into()),
                Entry::Text {
                    title: "Offering".into(),
                    text: "Offering".into()
                },
            ]
        );
        assert!(entries(&json!({})).is_empty());
    }

    #[test]
    fn ids_in_paths_are_digits_only() {
        assert!(path_id("123").is_ok());
        for bad in ["", "1/../2", "12a", "1?x=1"] {
            assert!(path_id(bad).is_err(), "{bad}");
        }
    }

    /// A fake Planning Center: answers by path, and records the Authorization header and query it saw.
    fn fake(answers: Vec<(&'static str, Value)>) -> (String, Seen) {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!(
            "http://127.0.0.1:{}",
            server.server_addr().to_ip().unwrap().port()
        );
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let auth = request
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.to_string())
                    .unwrap_or_default();
                log.lock()
                    .unwrap()
                    .push((request.url().to_string(), auth.clone()));
                let path = request.url().split('?').next().unwrap().to_string();
                let body = answers
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, b)| b.to_string());
                let response = match (auth.starts_with("Basic "), body) {
                    (false, _) => tiny_http::Response::from_string("no")
                        .with_status_code(401)
                        .boxed(),
                    (true, Some(b)) => tiny_http::Response::from_string(b).boxed(),
                    (true, None) => tiny_http::Response::from_string("no")
                        .with_status_code(404)
                        .boxed(),
                };
                let _ = request.respond(response);
            }
        });
        (base, seen)
    }

    #[test]
    fn talks_to_the_api_with_basic_auth_and_reads_each_level() {
        let (base, seen) = fake(vec![
            (
                "/service_types",
                json!({"data": [{"id": "5", "attributes": {"name": "Sunday"}}]}),
            ),
            (
                "/service_types/5/plans",
                json!({"data": [{"id": "9", "attributes": {"title": "Grace", "dates": "May 5, 2030"}}, {"id": "8", "attributes": {"series_title": "Series"}}]}),
            ),
            ("/service_types/5/plans/9/items", plan_items()),
        ]);
        let c = Creds {
            app_id: "id".into(),
            secret: "sec".into(),
        };
        assert_eq!(
            service_types(&base, &c).unwrap(),
            vec![Named {
                id: "5".into(),
                name: "Sunday".into()
            }]
        );
        // Future then past: the fake answers both with the same two plans.
        let names: Vec<_> = plans(&base, &c, "5")
            .unwrap()
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(
            names,
            [
                "May 5, 2030 · Grace",
                "Series",
                "May 5, 2030 · Grace",
                "Series"
            ]
        );
        assert_eq!(items(&base, &c, "5", "9").unwrap().len(), 5);

        let seen = std::mem::take(&mut *seen.lock().unwrap()); // release the lock: the fake logs under it
        assert!(
            seen.iter()
                .all(|(_, auth)| *auth == format!("Basic {}", STANDARD.encode("id:sec")))
        );
        assert!(
            seen.iter()
                .any(|(url, _)| url.contains("filter=future") && url.contains("order=sort_date"))
        );
        assert!(
            seen.iter()
                .any(|(url, _)| url.contains("include=song%2Carrangement")
                    || url.contains("include=song,arrangement"))
        );

        assert!(
            items(&base, &c, "5", "404")
                .unwrap_err()
                .contains("no such plan")
        );
        assert!(
            items(&base, &Creds::default(), "5", "9")
                .unwrap_err()
                .contains("Enter the Planning Center")
        );
    }
}
