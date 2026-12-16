//! Phone remote: a tiny HTTP server on the local network. A page with Prev / Next / Clear buttons
//! and the current and next slide, behind a random token in the URL. The operator starts and
//! stops it; it is off at launch.

use crate::actions::{self, Action};
use crate::audience::Audience;
use showcore_protocol::Command;
use std::{
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

const PAGE: &str = include_str!("remote.html");
const OBS_PAGE: &str = include_str!("obs.html");
const STAGE_PAGE: &str = include_str!("stage.html");
const ASK_PAGE: &str = include_str!("ask.html");

/// What a request asks for.
#[derive(Debug, PartialEq)]
pub enum Route {
    Page,
    /// The OBS page; as `/screen` the same page is an opaque full-window output for any browser.
    Obs,
    Stage,
    StageJson,
    /// The main display as a JPEG (screen share).
    ScreenJpg,
    /// The audience page and its API, behind their own token so a phone in the pews cannot run the service.
    Ask,
    AskPost,
    PollGet,
    Vote(usize),
    State,
    Frame,
    /// The image or video behind the live frame, for the OBS page.
    Media,
    Action(Action),
    Forbidden,
    NotFound,
}

/// Decides what `method url` (path and query) means for the server's `token`. A wrong or missing
/// token is `Forbidden` whatever the path; commands need POST so a link or prefetch cannot press a button.
pub fn route(method: &str, url: &str, token: &str, audience: &str) -> Route {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v)
    };
    if let Some(given) = param("a") {
        if !same(given, audience) {
            return Route::Forbidden;
        }
        return match (method, path) {
            ("GET", "/ask") => Route::Ask,
            ("POST", "/api/ask") => Route::AskPost,
            ("GET", "/api/poll") => Route::PollGet,
            ("POST", "/api/vote") => param("o")
                .and_then(|o| o.parse().ok())
                .map_or(Route::NotFound, Route::Vote),
            _ => Route::NotFound,
        };
    }
    if !param("t").is_some_and(|given| same(given, token)) {
        return Route::Forbidden;
    }
    match (method, path) {
        ("GET", "/") => Route::Page,
        ("GET", "/obs" | "/screen") => Route::Obs,
        ("GET", "/stage") => Route::Stage,
        ("GET", "/api/stage") => Route::StageJson,
        ("GET", "/api/screen") => Route::ScreenJpg,
        ("GET", "/api/state") => Route::State,
        ("GET", "/api/frame") => Route::Frame,
        ("GET", "/api/media") => Route::Media,
        // The action vocabulary of `actions::parse`: next, prev, clear, undo, item:N, slide:N, obs:Scene.
        // The phone page's own jump-to-item form, 0-based.
        ("POST", "/api/cmd") if param("c") == Some("goto") => param("i")
            .and_then(|i| i.parse().ok())
            .map_or(Route::NotFound, |index| {
                Route::Action(Action::Cmd(Command::Goto { index }))
            }),
        ("POST", "/api/cmd") => param("c")
            .and_then(actions::percent_decode)
            .and_then(|c| actions::parse(&c))
            .map_or(Route::NotFound, Route::Action),
        _ => Route::NotFound,
    }
}

/// Equality that does not stop at the first differing byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

pub struct Running {
    pub url: String,
    pub audience_url: String,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Running {
    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

/// The file `/api/media` serves: the live picture, video or theme background, never a path from the request.
type MediaPath = Option<PathBuf>;

fn content_type(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        _ => "video/mp4",
    }
}

/// `bytes=a-b`, `bytes=a-` or `bytes=-n` against a file of `len` bytes, as inclusive offsets.
fn byte_range(header: &str, len: u64) -> Option<(u64, u64)> {
    let (from, to) = header.strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = match (from.parse::<u64>(), to.parse::<u64>()) {
        (Ok(f), Ok(t)) => (f, t.min(len.saturating_sub(1))),
        (Ok(f), Err(_)) => (f, len.saturating_sub(1)),
        (Err(_), Ok(n)) if n > 0 => (len.saturating_sub(n), len.saturating_sub(1)),
        _ => return None,
    };
    (from <= to && to < len).then_some((from, to))
}

/// Streams the file (with Range support, which video elements need) instead of loading it whole.
fn media_response(range: Option<&str>, path: MediaPath) -> tiny_http::ResponseBox {
    let missing = || {
        tiny_http::Response::from_string("not found")
            .with_status_code(404)
            .boxed()
    };
    let Some(path) = path else { return missing() };
    let Ok(mut file) = std::fs::File::open(&path) else {
        return missing();
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else {
        return missing();
    };
    let mut headers = vec![
        header("Content-Type", content_type(&path)),
        header("Accept-Ranges", "bytes"),
        header("Cache-Control", "private, max-age=3600"),
    ];
    let (status, from, to) = match range {
        None => (200, 0, len.saturating_sub(1)),
        Some(r) => match byte_range(r, len) {
            Some((from, to)) => {
                headers.push(header("Content-Range", &format!("bytes {from}-{to}/{len}")));
                (206, from, to)
            }
            None => {
                return tiny_http::Response::from_string("bad range")
                    .with_status_code(416)
                    .with_header(header("Content-Range", &format!("bytes */{len}")))
                    .boxed();
            }
        },
    };
    if file.seek(SeekFrom::Start(from)).is_err() {
        return missing();
    }
    let size = if len == 0 { 0 } else { to - from + 1 };
    tiny_http::Response::new(
        status.into(),
        headers,
        file.take(size),
        usize::try_from(size).ok(),
        None,
    )
    .boxed()
}

type Json = Box<dyn Fn() -> Result<String, String> + Send>;

/// What the server asks of the app. `media` names the live image or video file for `/api/media`,
/// `frame_json` and `stage_json` feed the browser screens, `screen` is a screen-share JPEG, `run`
/// presses a button, and `changed` redraws the outputs after the audience moved something (a vote).
pub struct Hooks {
    pub media: Box<dyn Fn() -> MediaPath + Send>,
    pub state_json: Json,
    pub stage_json: Json,
    pub frame_json: Json,
    pub screen: Box<dyn Fn() -> Result<Vec<u8>, String> + Send>,
    pub run: Box<dyn Fn(Action) -> Result<(), String> + Send>,
    pub audience: Arc<Audience>,
    pub changed: Box<dyn Fn() + Send>,
    /// The links' secrets; the caller keeps them between runs so a phone's bookmark keeps working.
    pub token: String,
    pub audience_token: String,
}

pub fn random_token() -> Result<String, String> {
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    Ok(random.iter().map(|b| format!("{b:02x}")).collect())
}

/// A query value that is safe to keep: letters and digits only, at most 40.
fn clean_param(url: &str, name: &str) -> Option<String> {
    let value = url
        .split_once('?')?
        .1
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == name)?
        .1;
    (!value.is_empty() && value.len() <= 40 && value.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| value.to_string())
}

/// Serves until stopped.
pub fn start(hooks: Hooks) -> Result<Running, String> {
    let Hooks {
        media,
        state_json,
        stage_json,
        frame_json,
        screen,
        run,
        audience,
        changed,
        token,
        audience_token,
    } = hooks;
    // shortcut: 8731 is tried first so the address stays the same between runs; any free port otherwise.
    let server = tiny_http::Server::http("0.0.0.0:8731")
        .or_else(|_| tiny_http::Server::http("0.0.0.0:0"))
        .map_err(|e| e.to_string())?;
    let port = server.server_addr().to_ip().map_or(0, |a| a.port());
    let url = format!("http://{}:{port}/?t={token}", lan_ip());
    let audience_url = format!("http://{}:{port}/ask?a={audience_token}", lan_ip());
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            let Ok(Some(mut request)) = server.recv_timeout(Duration::from_millis(250)) else {
                continue;
            };
            let method = request.method().as_str().to_string();
            let routed = route(&method, request.url(), &token, &audience_token);
            if routed == Route::Media {
                let range = request
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Range"))
                    .map(|h| h.value.as_str().to_string());
                // A video streams for as long as it plays; its own thread keeps the buttons answering.
                let path = media();
                std::thread::spawn(move || {
                    let _ = request.respond(media_response(range.as_deref(), path));
                });
                continue;
            }
            if routed == Route::ScreenJpg {
                let response = match screen() {
                    Ok(jpg) => tiny_http::Response::from_data(jpg)
                        .with_header(header("Content-Type", "image/jpeg"))
                        .with_header(header("Cache-Control", "no-store"))
                        .boxed(),
                    Err(e) => tiny_http::Response::from_string(e)
                        .with_status_code(500)
                        .boxed(),
                };
                let _ = request.respond(response);
                continue;
            }
            let phone = clean_param(request.url(), "cid");
            let outcome = match routed {
                Route::Page => Ok((PAGE.to_string(), "text/html; charset=utf-8")),
                Route::Obs => Ok((OBS_PAGE.to_string(), "text/html; charset=utf-8")),
                Route::Stage => Ok((STAGE_PAGE.to_string(), "text/html; charset=utf-8")),
                Route::Ask => Ok((ASK_PAGE.to_string(), "text/html; charset=utf-8")),
                Route::StageJson => stage_json().map(|j| (j, "application/json")),
                Route::PollGet => Ok((
                    serde_json::json!({ "poll": audience.public_poll().map(|(question, options)| serde_json::json!({ "question": question, "options": options })) })
                        .to_string(),
                    "application/json",
                )),
                Route::AskPost => {
                    let mut body = String::new();
                    let _ = request.as_reader().take(2048).read_to_string(&mut body);
                    match phone.as_deref().map(|p| audience.ask(p, &body)) {
                        Some(Ok(())) => Ok(("ok".into(), "text/plain")),
                        Some(Err(why)) => Ok((why.into(), "text/plain")),
                        None => Err("404".into()),
                    }
                }
                Route::Vote(option) => match phone.as_deref() {
                    Some(p) => {
                        let counted = audience.vote(p, option);
                        if counted {
                            changed();
                        }
                        Ok((if counted { "ok" } else { "no" }.into(), "text/plain"))
                    }
                    None => Err("404".into()),
                },
                Route::ScreenJpg => unreachable!("answered above"),
                Route::Frame => frame_json().map(|j| (j, "application/json")),
                Route::State => state_json().map(|j| (j, "application/json")),
                Route::Action(a) => run(a).map(|()| ("ok".into(), "text/plain")),
                Route::Media => unreachable!("answered above"),
                Route::Forbidden => Err("403".into()),
                Route::NotFound => Err("404".into()),
            };
            let response = match outcome {
                Ok((body, kind)) => tiny_http::Response::from_string(body)
                    .with_header(header("Content-Type", kind))
                    .with_header(header("Cache-Control", "no-store"))
                    .boxed(),
                Err(e) if e == "403" => tiny_http::Response::from_string("forbidden")
                    .with_status_code(403)
                    .boxed(),
                Err(e) if e == "404" => tiny_http::Response::from_string("not found")
                    .with_status_code(404)
                    .boxed(),
                Err(e) => tiny_http::Response::from_string(e)
                    .with_status_code(500)
                    .boxed(),
            };
            let _ = request.respond(response);
        }
    });
    Ok(Running {
        url,
        audience_url,
        stop,
        thread,
    })
}

fn header(name: &str, value: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(name, value).expect("static header")
}

/// This machine's address on the local network. Connecting a UDP socket sends nothing; it only
/// makes the OS pick the outgoing interface.
fn lan_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("192.0.2.1:9").and(s.local_addr()))
        .map_or_else(|_| "localhost".into(), |a| a.ip().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_is_the_live_background_file_only_with_ranges_and_the_token() {
        let file = std::env::temp_dir().join(format!("showcore-media-{}.mp4", std::process::id()));
        std::fs::write(&file, b"0123456789").unwrap();
        let served = file.clone();
        let running = start(Hooks {
            media: Box::new(move || Some(served.clone())),
            state_json: Box::new(|| Ok("{}".into())),
            stage_json: Box::new(|| Ok("{}".into())),
            frame_json: Box::new(|| Ok("{}".into())),
            screen: Box::new(|| Ok(vec![0xff, 0xd8])),
            run: Box::new(|_| Ok(())),
            audience: Arc::default(),
            changed: Box::new(|| {}),
            token: random_token().unwrap(),
            audience_token: random_token().unwrap(),
        })
        .unwrap();
        let (base, token) = running.url.split_once("/?t=").unwrap();
        let base = base.replace(&lan_ip(), "127.0.0.1");
        let get = |path: &str, range: Option<&str>| {
            let mut req = ureq::get(format!("{base}{path}"));
            if let Some(r) = range {
                req = req.header("Range", r);
            }
            req.config()
                .http_status_as_error(false)
                .build()
                .call()
                .unwrap()
        };
        let mut whole = get(&format!("/api/media?t={token}"), None);
        assert_eq!(whole.status().as_u16(), 200);
        assert_eq!(whole.body_mut().read_to_string().unwrap(), "0123456789");
        let mut part = get(&format!("/api/media?t={token}"), Some("bytes=2-4"));
        assert_eq!(part.status().as_u16(), 206);
        assert_eq!(part.body_mut().read_to_string().unwrap(), "234");
        assert_eq!(get("/api/media?t=wrong", None).status().as_u16(), 403);
        assert_eq!(
            get(&format!("/api/media?t={token}"), Some("bytes=50-"))
                .status()
                .as_u16(),
            416
        );
        running.stop();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn byte_ranges_are_inclusive_and_bounded_by_the_file() {
        assert_eq!(byte_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(byte_range("bytes=90-", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(byte_range("bytes=100-", 100), None);
        assert_eq!(byte_range("bytes=9-3", 100), None);
        assert_eq!(byte_range("items=0-1", 100), None);
    }

    #[test]
    fn only_the_right_token_reaches_anything_and_commands_need_post() {
        let t = "abc123";
        assert_eq!(route("GET", "/?t=abc123", t, "aud"), Route::Page);
        assert_eq!(route("GET", "/api/state?t=abc123", t, "aud"), Route::State);
        assert_eq!(route("GET", "/obs?t=abc123", t, "aud"), Route::Obs);
        assert_eq!(route("GET", "/api/frame?t=abc123", t, "aud"), Route::Frame);
        assert_eq!(
            route("GET", "/api/media?t=abc123&v=x", t, "aud"),
            Route::Media
        );
        assert_eq!(route("GET", "/api/media", t, "aud"), Route::Forbidden);
        assert_eq!(route("GET", "/obs", t, "aud"), Route::Forbidden);
        assert_eq!(
            route("POST", "/api/cmd?c=next&t=abc123", t, "aud"),
            Route::Action(Action::Cmd(Command::Next))
        );
        assert_eq!(
            route("POST", "/api/cmd?t=abc123&c=clear", t, "aud"),
            Route::Action(Action::Cmd(Command::Clear))
        );
        assert_eq!(
            route("GET", "/api/cmd?c=next&t=abc123", t, "aud"),
            Route::NotFound
        );
        assert_eq!(
            route("POST", "/api/cmd?c=goto&i=2&t=abc123", t, "aud"),
            Route::Action(Action::Cmd(Command::Goto { index: 2 }))
        );
        assert_eq!(
            route("POST", "/api/cmd?c=goto&i=x&t=abc123", t, "aud"),
            Route::NotFound
        );
        assert_eq!(
            route("POST", "/api/cmd?c=slide:3&t=abc123", t, "aud"),
            Route::Action(Action::Cmd(Command::GotoSlide { slide: 2 }))
        );
        assert_eq!(
            route("POST", "/api/cmd?c=obs%3AMain%20Cam&t=abc123", t, "aud"),
            Route::Action(Action::ObsScene("Main Cam".into()))
        );
        assert_eq!(
            route("POST", "/api/cmd?c=bogus&t=abc123", t, "aud"),
            Route::NotFound
        );
        for bad in [
            "/",
            "/?t=",
            "/?t=abc124",
            "/?t=abc1234",
            "/api/state",
            "/api/cmd?c=next",
        ] {
            assert_eq!(route("POST", bad, t, "aud"), Route::Forbidden, "{bad}");
            assert_eq!(route("GET", bad, t, "aud"), Route::Forbidden, "{bad}");
        }
    }

    #[test]
    fn the_audience_token_reaches_only_the_audience_pages() {
        let (t, a) = ("abc123", "aud456");
        assert_eq!(route("GET", "/ask?a=aud456", t, a), Route::Ask);
        assert_eq!(route("GET", "/api/poll?a=aud456", t, a), Route::PollGet);
        assert_eq!(
            route("POST", "/api/vote?a=aud456&o=2", t, a),
            Route::Vote(2)
        );
        assert_eq!(
            route("POST", "/api/vote?a=aud456&o=x", t, a),
            Route::NotFound
        );
        // Not the service controls, not the stage or screens, not the other token's pages.
        for path in [
            "/api/cmd?c=next",
            "/api/state",
            "/api/frame",
            "/stage",
            "/screen",
            "/api/screen",
        ] {
            let url =
                format!("{path}&a=aud456").replacen('&', "?", usize::from(!path.contains('?')));
            assert_eq!(route("POST", &url, t, a), Route::NotFound, "{url}");
            assert_eq!(route("GET", &url, t, a), Route::NotFound, "{url}");
        }
        assert_eq!(route("GET", "/ask?a=wrong", t, a), Route::Forbidden);
        assert_eq!(route("GET", "/ask?t=abc123", t, a), Route::NotFound);
        assert_eq!(route("GET", "/screen?t=abc123", t, a), Route::Obs);
        assert_eq!(route("GET", "/stage?t=abc123", t, a), Route::Stage);
    }
}
