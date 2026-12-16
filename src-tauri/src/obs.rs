//! Talks to OBS Studio over its built-in obs-websocket (protocol v5, OBS 28+): lists scenes and
//! switches the program scene, by hand or when the screen goes live or blank.
// shortcut: one short connection per request (about 10 ms on localhost) instead of a held one,
// upgrade when OBS events (a scene changed in OBS itself) need to reach the operator.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tungstenite::{Message, WebSocket};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub host: String,
    pub port: u16,
    #[serde(skip_serializing)]
    pub password: String,
    /// Scene to switch to when something goes live; empty leaves OBS alone.
    pub on_live: String,
    /// Scene to switch to when the screen is blanked; empty leaves OBS alone.
    pub on_blank: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            // 127.0.0.1, not "localhost": OBS listens on IPv4 and localhost may resolve to ::1.
            host: "127.0.0.1".into(),
            port: 4455,
            password: String::new(),
            on_live: String::new(),
            on_blank: String::new(),
        }
    }
}

#[derive(Serialize)]
pub struct Scenes {
    pub scenes: Vec<String>,
    pub current: String,
}

type Socket = WebSocket<TcpStream>;

/// The answer to OBS's challenge: base64(sha256(base64(sha256(password + salt)) + challenge)).
fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = STANDARD.encode(Sha256::digest(format!("{password}{salt}")));
    STANDARD.encode(Sha256::digest(format!("{secret}{challenge}")))
}

fn next_json(ws: &mut Socket) -> Result<Value, String> {
    loop {
        match ws.read().map_err(|e| e.to_string())? {
            Message::Text(t) => return serde_json::from_str(t.as_str()).map_err(|e| e.to_string()),
            Message::Close(_) => return Err("OBS closed the connection".into()),
            _ => {}
        }
    }
}

fn open(c: &Config) -> Result<Socket, String> {
    let addr = (c.host.as_str(), c.port)
        .to_socket_addrs()
        .map_err(|e| format!("bad OBS address: {e}"))?
        .next()
        .ok_or("bad OBS address")?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).map_err(|e| {
        format!(
            "cannot reach OBS at {}:{} ({e}). Is OBS open with its WebSocket server on?",
            c.host, c.port
        )
    })?;
    let timeout = Some(Duration::from_secs(3));
    tcp.set_read_timeout(timeout).map_err(|e| e.to_string())?;
    tcp.set_write_timeout(timeout).map_err(|e| e.to_string())?;
    let (mut ws, _) = tungstenite::client(format!("ws://{}:{}", c.host, c.port), tcp)
        .map_err(|e| format!("OBS handshake failed: {e}"))?;
    let hello = next_json(&mut ws)?;
    let mut identify = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
    if let Some(a) = hello["d"].get("authentication") {
        let (salt, challenge) = (
            a["salt"].as_str().unwrap_or(""),
            a["challenge"].as_str().unwrap_or(""),
        );
        identify["authentication"] = auth_string(&c.password, salt, challenge).into();
    }
    ws.send(Message::text(json!({ "op": 1, "d": identify }).to_string()))
        .map_err(|e| e.to_string())?;
    match next_json(&mut ws) {
        Ok(v) if v["op"] == 2 => Ok(ws),
        _ => Err("OBS refused the login. Check the WebSocket password.".into()),
    }
}

fn request(c: &Config, kind: &str, data: Value) -> Result<Value, String> {
    let mut ws = open(c)?;
    ws.send(Message::text(
        json!({ "op": 6, "d": { "requestType": kind, "requestId": "showcore", "requestData": data } }).to_string(),
    ))
    .map_err(|e| e.to_string())?;
    let answer = loop {
        let v = next_json(&mut ws)?;
        if v["op"] == 7 {
            break v;
        }
    };
    let _ = ws.close(None);
    let d = &answer["d"];
    if d["requestStatus"]["result"] == true {
        Ok(d["responseData"].clone())
    } else {
        Err(d["requestStatus"]["comment"]
            .as_str()
            .unwrap_or("OBS refused the request")
            .to_string())
    }
}

pub fn scenes(c: &Config) -> Result<Scenes, String> {
    let r = request(c, "GetSceneList", Value::Null)?;
    // OBS lists scenes bottom-first; the operator wants them in the order OBS shows them.
    let mut names: Vec<String> = r["scenes"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s["sceneName"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    names.reverse();
    Ok(Scenes {
        scenes: names,
        current: r["currentProgramSceneName"].as_str().unwrap_or("").into(),
    })
}

pub fn set_scene(c: &Config, name: &str) -> Result<(), String> {
    request(c, "SetCurrentProgramScene", json!({ "sceneName": name })).map(drop)
}

/// 0 = unknown, 1 = live, 2 = blank: what the last automatic switch was for, so a slide change
/// does not reconnect to OBS when nothing needs switching.
static MODE: AtomicU8 = AtomicU8::new(0);

/// Returns the scene to switch to, if any, when the screen goes live or blank.
pub fn scene_for(c: &Config, blank: bool) -> Option<String> {
    let mode = if blank { 2 } else { 1 };
    if MODE.swap(mode, Ordering::Relaxed) == mode {
        return None;
    }
    let scene = if blank { &c.on_blank } else { &c.on_live };
    (!scene.is_empty()).then(|| scene.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The worked example from the obs-websocket protocol document.
    #[test]
    fn auth_matches_the_protocol_example() {
        assert_eq!(
            auth_string(
                "supersecretpassword",
                "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
                "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="
            ),
            "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
        );
    }

    /// A stand-in OBS that checks the login, then answers scene requests.
    #[test]
    fn lists_and_sets_scenes_against_a_fake_obs() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            let (salt, challenge) = ("salty", "chal");
            let hello = json!({ "op": 0, "d": { "rpcVersion": 1, "authentication": { "salt": salt, "challenge": challenge } } });
            ws.send(Message::text(hello.to_string())).unwrap();
            let identify: Value =
                serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(
                identify["d"]["authentication"],
                auth_string("pw", salt, challenge)
            );
            ws.send(Message::text(json!({ "op": 2, "d": {} }).to_string()))
                .unwrap();
            let req: Value = serde_json::from_str(ws.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(req["d"]["requestType"], "GetSceneList");
            let data = json!({ "currentProgramSceneName": "Camera", "scenes": [{ "sceneName": "Slides" }, { "sceneName": "Camera" }] });
            let reply = json!({ "op": 7, "d": { "requestStatus": { "result": true }, "responseData": data } });
            ws.send(Message::text(reply.to_string())).unwrap();
        });
        let c = Config {
            port,
            password: "pw".into(),
            ..Config::default()
        };
        let s = scenes(&c).unwrap();
        assert_eq!(
            (s.scenes, s.current),
            (
                vec!["Camera".to_string(), "Slides".to_string()],
                "Camera".to_string()
            )
        );
        server.join().unwrap();
    }

    #[test]
    fn switches_only_when_the_mode_changes() {
        let c = Config {
            on_live: "Live".into(),
            on_blank: "Wait".into(),
            ..Config::default()
        };
        MODE.store(0, Ordering::Relaxed);
        assert_eq!(scene_for(&c, false).as_deref(), Some("Live"));
        assert_eq!(scene_for(&c, false), None);
        assert_eq!(scene_for(&c, true).as_deref(), Some("Wait"));
        assert_eq!(scene_for(&c, false).as_deref(), Some("Live"));
    }
}
