//! One vocabulary for everything outside the window that drives the service: the phone remote's
//! REST routes, OSC messages and MIDI buttons all end up as the same short text, parsed here.
//!
//! `next`, `prev`, `clear`, `undo`, `item:3` (service item 3), `slide:2` (slide 2 of the live item)
//! and `obs:Scene name`. Numbers count from 1, the way a person counts.

use showcore_protocol::Command;

#[derive(Debug, PartialEq, Clone)]
pub enum Action {
    Cmd(Command),
    ObsScene(String),
}

pub fn parse(text: &str) -> Option<Action> {
    let text = text.trim();
    let (name, arg) = text.split_once(':').map_or((text, ""), |(n, a)| (n, a));
    let number = || {
        arg.trim()
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .map(|n| n - 1)
    };
    Some(match name {
        "next" if arg.is_empty() => Action::Cmd(Command::Next),
        "prev" if arg.is_empty() => Action::Cmd(Command::Prev),
        "clear" if arg.is_empty() => Action::Cmd(Command::Clear),
        "undo" if arg.is_empty() => Action::Cmd(Command::Undo),
        "item" => Action::Cmd(Command::Goto { index: number()? }),
        "slide" => Action::Cmd(Command::GotoSlide { slide: number()? }),
        "obs" if !arg.trim().is_empty() => Action::ObsScene(arg.trim().to_string()),
        _ => return None,
    })
}

/// Decodes `%20`-style escapes (and `+`) in a URL query value; `None` when the result is not UTF-8.
pub fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

const OSC_PREFIX: &str = "/showcore/";

/// The action texts in an OSC packet. `/showcore/next` is `next`; the rest of the address and the
/// arguments become the argument, so `/showcore/slide 3`, `/showcore/slide/3` and
/// `/showcore/obs "Main"` are `slide:3` and `obs:Main`. Messages for other programs are ignored.
// shortcut: no bundle time tags (everything runs on arrival), no blobs, arrays or 64-bit
// arguments; add them if a controller needs them.
pub fn osc_actions(packet: &[u8]) -> Vec<String> {
    let mut out = vec![];
    osc_walk(packet, &mut out);
    out
}

fn osc_walk(packet: &[u8], out: &mut Vec<String>) {
    if let Some(rest) = packet.strip_prefix(b"#bundle\0") {
        // 8 bytes of time tag, then size-prefixed elements.
        let mut rest = rest.get(8..).unwrap_or_default();
        while let Some((size, tail)) = rest.split_first_chunk::<4>() {
            let size = u32::from_be_bytes(*size) as usize;
            let Some(element) = tail.get(..size) else {
                return;
            };
            osc_walk(element, out);
            rest = &tail[size..];
        }
    } else if let Some(text) = osc_message(packet) {
        out.push(text);
    }
}

/// Reads a padded OSC string, returning it and the bytes after it.
fn osc_string(b: &[u8]) -> Option<(&str, &[u8])> {
    let end = b.iter().position(|&c| c == 0)?;
    let text = std::str::from_utf8(&b[..end]).ok()?;
    Some((text, b.get((end + 4) & !3..)?))
}

fn osc_message(packet: &[u8]) -> Option<String> {
    let (address, rest) = osc_string(packet)?;
    let mut parts: Vec<String> = address
        .strip_prefix(OSC_PREFIX)?
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    // A message without a type tag string is a pre-1.0 sender with no arguments.
    if let Some((tags, mut data)) = osc_string(rest).filter(|(t, _)| t.starts_with(',')) {
        for tag in tags[1..].chars() {
            match tag {
                'i' => {
                    let (n, tail) = data.split_first_chunk::<4>()?;
                    parts.push(i32::from_be_bytes(*n).to_string());
                    data = tail;
                }
                'f' => {
                    let (n, tail) = data.split_first_chunk::<4>()?;
                    parts.push((f32::from_be_bytes(*n).round() as i64).to_string());
                    data = tail;
                }
                's' => {
                    let (s, tail) = osc_string(data)?;
                    parts.push(s.to_string());
                    data = tail;
                }
                'T' | 'F' | 'N' | 'I' => {}
                _ => return None,
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join(":"))
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct MidiBinding {
    /// "note" or "cc".
    pub kind: String,
    /// 1 to 16; 0 matches any channel.
    pub channel: u8,
    pub number: u8,
    pub action: String,
}

/// What a MIDI message is: note-on (with velocity) or a controller change, and which one.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct MidiKey {
    pub kind: &'static str,
    pub channel: u8,
    pub number: u8,
}

/// The key pressed by a raw MIDI message; releases (note-off, velocity 0, controller 0) are not presses.
pub fn midi_key(msg: &[u8]) -> Option<MidiKey> {
    let [status, number, value] = *msg.get(..3)? else {
        return None;
    };
    let kind = match status & 0xf0 {
        0x90 => "note",
        0xb0 => "cc",
        _ => return None,
    };
    (value > 0).then_some(MidiKey {
        kind,
        channel: (status & 0x0f) + 1,
        number,
    })
}

pub fn midi_action<'a>(bindings: &'a [MidiBinding], key: &MidiKey) -> Option<&'a str> {
    bindings
        .iter()
        .find(|b| {
            b.kind == key.kind
                && b.number == key.number
                && (b.channel == 0 || b.channel == key.channel)
        })
        .map(|b| b.action.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(s: &str) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        while !v.len().is_multiple_of(4) {
            v.push(0);
        }
        v
    }

    fn osc(address: &str, tags: &str, args: &[&[u8]]) -> Vec<u8> {
        let mut v = pad(address);
        v.extend(pad(tags));
        for a in args {
            v.extend_from_slice(a);
        }
        v
    }

    #[test]
    fn parses_the_vocabulary() {
        assert_eq!(parse("next"), Some(Action::Cmd(Command::Next)));
        assert_eq!(parse(" undo "), Some(Action::Cmd(Command::Undo)));
        assert_eq!(
            parse("item:3"),
            Some(Action::Cmd(Command::Goto { index: 2 }))
        );
        assert_eq!(
            parse("slide:1"),
            Some(Action::Cmd(Command::GotoSlide { slide: 0 }))
        );
        assert_eq!(
            parse("obs:Main: Cam"),
            Some(Action::ObsScene("Main: Cam".into()))
        );
        for bad in [
            "", "nope", "slide", "slide:0", "slide:x", "next:1", "obs:", "item:-1",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(
            percent_decode("obs:Main%20Cam+2").as_deref(),
            Some("obs:Main Cam 2")
        );
        assert_eq!(percent_decode("caf%C3%A9").as_deref(), Some("café"));
        assert_eq!(percent_decode("bad%2"), None);
        assert_eq!(percent_decode("%FF"), None);
    }

    #[test]
    fn osc_address_and_arguments_make_the_action() {
        assert_eq!(osc_actions(&osc("/showcore/next", ",", &[])), ["next"]);
        assert_eq!(
            osc_actions(&osc("/showcore/slide", ",i", &[&3i32.to_be_bytes()])),
            ["slide:3"]
        );
        // TouchOSC sends floats.
        assert_eq!(
            osc_actions(&osc("/showcore/item", ",f", &[&2.0f32.to_be_bytes()])),
            ["item:2"]
        );
        assert_eq!(
            osc_actions(&osc("/showcore/slide/4", ",", &[])),
            ["slide:4"]
        );
        assert_eq!(
            osc_actions(&osc("/showcore/obs", ",s", &[&pad("Main")])),
            ["obs:Main"]
        );
        assert!(osc_actions(&osc("/other/next", ",", &[])).is_empty());
        assert!(osc_actions(&osc("/showcore/", ",", &[])).is_empty());
        // Truncated arguments are dropped, not guessed.
        assert!(osc_actions(&osc("/showcore/slide", ",i", &[&[0, 0]])).is_empty());
        assert!(osc_actions(b"").is_empty());
    }

    #[test]
    fn osc_bundles_run_every_message() {
        let a = osc("/showcore/next", ",", &[]);
        let b = osc("/showcore/prev", ",", &[]);
        let mut bundle = pad("#bundle");
        bundle.extend([0u8; 8]);
        for m in [&a, &b] {
            bundle.extend((m.len() as u32).to_be_bytes());
            bundle.extend(m.iter());
        }
        assert_eq!(osc_actions(&bundle), ["next", "prev"]);
        // A size that runs past the packet ends the bundle quietly.
        bundle.extend(99u32.to_be_bytes());
        assert_eq!(osc_actions(&bundle), ["next", "prev"]);
    }

    #[test]
    fn midi_presses_match_bindings() {
        let bindings = vec![
            MidiBinding {
                kind: "note".into(),
                channel: 1,
                number: 60,
                action: "next".into(),
            },
            MidiBinding {
                kind: "cc".into(),
                channel: 0,
                number: 7,
                action: "clear".into(),
            },
        ];
        let press =
            |m: &[u8]| midi_key(m).and_then(|k| midi_action(&bindings, &k).map(str::to_string));
        assert_eq!(press(&[0x90, 60, 100]).as_deref(), Some("next"));
        assert_eq!(press(&[0x91, 60, 100]), None); // channel 2
        assert_eq!(press(&[0x90, 60, 0]), None); // note-on with velocity 0 is a release
        assert_eq!(press(&[0x80, 60, 64]), None); // note-off
        assert_eq!(press(&[0xb5, 7, 127]).as_deref(), Some("clear")); // any channel
        assert_eq!(press(&[0xb5, 7, 0]), None);
        assert_eq!(press(&[0xf8]), None); // clock
        assert_eq!(press(&[0xc0, 3]), None); // program change
    }
}
