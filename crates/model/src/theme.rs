//! How the audience screen looks: font, colours and background.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Background {
    /// `#rrggbb`.
    Color(String),
    /// Absolute path of an image file.
    // shortcut: absolute path; store a file name relative to the media dir if the data dir ever moves.
    Image(String),
    /// Absolute path of a video file; played muted and looped behind the text.
    Video(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    /// A CSS `font-family` list.
    pub font: String,
    /// `#rrggbb`.
    pub text_color: String,
    pub background: Background,
    /// 0-100: how much black is laid over an image or video background so text stays readable.
    pub dim: u8,
    /// 40-100: percent of the largest size that fits the screen. 100 fills the screen.
    #[serde(default = "full_size")]
    pub text_size: u8,
}

fn full_size() -> u8 {
    100
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            font: "Georgia, serif".into(),
            text_color: "#ffffff".into(),
            background: Background::Color("#000000".into()),
            dim: 0,
            text_size: 100,
        }
    }
}

pub fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

impl Theme {
    /// The values end up in CSS, so only plain colours and font names are accepted.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("a theme needs a name".into());
        }
        let font_ok = !self.font.trim().is_empty()
            && self.font.len() <= 100
            && self
                .font
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " ,-".contains(c));
        if !font_ok {
            return Err(
                "font must be a list of font names (letters, digits, spaces, commas)".into(),
            );
        }
        if !is_hex_color(&self.text_color) {
            return Err("text colour must look like #rrggbb".into());
        }
        if !(40..=100).contains(&self.text_size) {
            return Err("text size must be between 40 and 100".into());
        }
        match &self.background {
            Background::Color(c) if !is_hex_color(c) => {
                return Err("background colour must look like #rrggbb".into());
            }
            Background::Image(path) if path.is_empty() => {
                return Err("choose a background image".into());
            }
            Background::Video(path) if path.is_empty() => {
                return Err("choose a background video".into());
            }
            _ => {}
        }
        if self.dim > 100 {
            return Err("dim must be 0-100".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_saved_before_text_size_existed_loads_at_full_size() {
        let old = r##"{"name":"Old","font":"Georgia, serif","text_color":"#ffffff","background":{"kind":"color","value":"#000000"},"dim":0}"##;
        assert_eq!(serde_json::from_str::<Theme>(old).unwrap().text_size, 100);
    }

    #[test]
    fn default_is_valid_and_json_shape_is_stable() {
        let t = Theme::default();
        assert_eq!(t.validate(), Ok(()));
        assert_eq!(
            serde_json::to_string(&t).unwrap(),
            r##"{"name":"Default","font":"Georgia, serif","text_color":"#ffffff","background":{"kind":"color","value":"#000000"},"dim":0,"text_size":100}"##
        );
        let image = Background::Image("/m/a.png".into());
        assert_eq!(
            serde_json::to_string(&image).unwrap(),
            r#"{"kind":"image","value":"/m/a.png"}"#
        );
        let video = Background::Video("/m/a.mp4".into());
        assert_eq!(
            serde_json::to_string(&video).unwrap(),
            r#"{"kind":"video","value":"/m/a.mp4"}"#
        );
    }

    #[test]
    fn validation_rejects_anything_that_could_break_out_of_css() {
        let bad = |edit: fn(&mut Theme)| {
            let mut t = Theme::default();
            edit(&mut t);
            assert!(t.validate().is_err(), "{t:?}");
        };
        bad(|t| t.name = "  ".into());
        bad(|t| t.font = "Georgia; background: url(x)".into());
        bad(|t| t.font = "".into());
        bad(|t| t.text_color = "red".into());
        bad(|t| t.text_color = "#fffff".into());
        bad(|t| t.text_color = "#ggghhh".into());
        bad(|t| t.background = Background::Color("#12345".into()));
        bad(|t| t.background = Background::Image(String::new()));
        bad(|t| t.background = Background::Video(String::new()));
        bad(|t| t.dim = 101);
        bad(|t| t.text_size = 39);
        bad(|t| t.text_size = 101);

        let ok = Theme {
            font: "Trebuchet MS, Arial-Black, sans-serif".into(),
            background: Background::Image("/any/where.png".into()),
            dim: 100,
            ..Theme::default()
        };
        assert_eq!(ok.validate(), Ok(()));
    }
}
