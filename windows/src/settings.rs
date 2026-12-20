//! The store is shared with the original Tauri build. Decode each preference
//! independently so one obsolete value can't reset the rest of the clock.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{fs, io, path::PathBuf};

pub const DEFAULT_SHORTCUT: &str = "CommandOrControl+Shift+C";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    #[serde(rename = "12h")]
    Twelve,
    #[serde(rename = "24h")]
    TwentyFour,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateFormat {
    None,
    Short,
    Long,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FontSize {
    Small,
    Medium,
    Large,
    XLarge,
}

impl FontSize {
    pub fn pixels(self) -> f32 {
        match self {
            Self::Small => 16.,
            Self::Medium => 20.,
            Self::Large => 28.,
            Self::XLarge => 40.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    Neon,
    Minimal,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color(pub u32);

impl TryFrom<String> for Color {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        let hex = value.strip_prefix('#').unwrap_or(&value);
        if hex.len() == 6 && hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            Ok(Self(u32::from_str_radix(hex, 16).unwrap()))
        } else {
            Err("Expected a six-digit RGB color")
        }
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        format!("#{:06X}", color.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub time_format: TimeFormat,
    pub show_seconds: bool,
    pub date_format: DateFormat,
    pub font_size: FontSize,
    pub text_color: Color,
    pub background_color: Color,
    pub background_opacity: f32,
    pub text_opacity: f32,
    pub active_theme: Theme,
    pub global_shortcut: String,
    pub launch_on_startup: bool,
    pub window_position: Option<Position>,
    pub window_size: Option<Size>,
    pub pinned: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            time_format: TimeFormat::Twelve,
            show_seconds: false,
            date_format: DateFormat::None,
            font_size: FontSize::Medium,
            text_color: Color(0xfefefe),
            background_color: Color(0x0b0c0e),
            background_opacity: 0.75,
            text_opacity: 1.,
            active_theme: Theme::Dark,
            global_shortcut: DEFAULT_SHORTCUT.into(),
            launch_on_startup: false,
            window_position: None,
            window_size: None,
            pinned: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Change {
    Format(TimeFormat),
    Seconds(bool),
    Date(DateFormat),
    Size(FontSize),
    Theme(Theme),
    TextColor(Color),
    BackgroundColor(Color),
    TextOpacity(f32),
    BackgroundOpacity(f32),
    Shortcut(String),
    Startup(bool),
    Reset,
}

impl Settings {
    pub fn changed(&self, change: Change) -> Self {
        let mut next = self.clone();
        match change {
            Change::Format(value) => next.time_format = value,
            Change::Seconds(value) => next.show_seconds = value,
            Change::Date(value) => next.date_format = value,
            Change::Size(value) => next.font_size = value,
            Change::Theme(theme) => next.apply_theme(theme),
            Change::TextColor(value) => {
                next.text_color = value;
                next.active_theme = Theme::Custom;
            }
            Change::BackgroundColor(value) => {
                next.background_color = value;
                next.active_theme = Theme::Custom;
            }
            Change::TextOpacity(value) => next.text_opacity = value,
            Change::BackgroundOpacity(value) => {
                next.background_opacity = value;
                next.active_theme = Theme::Custom;
            }
            Change::Shortcut(value) => next.global_shortcut = value,
            Change::Startup(value) => next.launch_on_startup = value,
            Change::Reset => return self.reset(),
        }
        next
    }

    pub fn apply_theme(&mut self, theme: Theme) {
        self.active_theme = theme;
        let (text, bg, opacity) = match theme {
            Theme::Dark => (0xfefefe, 0x0b0c0e, 0.75),
            Theme::Light => (0x1a1a1a, 0xffffff, 0.85),
            Theme::Neon => (0x00ff88, 0x0a0a0a, 0.65),
            Theme::Minimal => (0xffffff, 0x000000, 0.),
            Theme::Custom => return,
        };
        self.text_color = Color(text);
        self.background_color = Color(bg);
        self.background_opacity = opacity;
    }

    pub fn reset(&self) -> Self {
        Self {
            window_position: self.window_position,
            window_size: self.window_size,
            pinned: self.pinned,
            ..Self::default()
        }
    }

    fn decode(values: &Map<String, Value>) -> Self {
        let mut result = Self::default();
        let legacy = values.get("settings").and_then(Value::as_object);
        macro_rules! read {
            ($($field:ident => $key:literal),* $(,)?) => {$(
                for value in [legacy.and_then(|obj| obj.get($key)), values.get(concat!("settings.", $key))].into_iter().flatten() {
                    if let Ok(parsed) = serde_json::from_value(value.clone()) {
                        result.$field = parsed;
                    }
                }
            )*};
        }
        read!(
            time_format => "timeFormat", show_seconds => "showSeconds",
            date_format => "dateFormat", font_size => "fontSize",
            text_color => "textColor", background_color => "backgroundColor",
            background_opacity => "backgroundOpacity", text_opacity => "textOpacity",
            active_theme => "activeTheme", global_shortcut => "globalShortcut",
            launch_on_startup => "launchOnStartup", window_position => "windowPosition",
            window_size => "windowSize", pinned => "pinned",
        );
        result.background_opacity = result.background_opacity.clamp(0., 1.);
        result.text_opacity = result.text_opacity.clamp(0.1, 1.);
        result.window_size = result.window_size.filter(|s| s.width > 0 && s.height > 0);
        result
    }
}

pub struct Store {
    path: PathBuf,
    values: Map<String, Value>,
}

impl Store {
    pub fn open(path: PathBuf) -> Result<(Self, Settings)> {
        let values = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("Invalid settings.json")?,
            Err(err) if err.kind() == io::ErrorKind::NotFound => Map::new(),
            Err(err) => return Err(err.into()),
        };
        let settings = Settings::decode(&values);
        Ok((Self { path, values }, settings))
    }

    pub fn save(&mut self, settings: &Settings) -> Result<()> {
        for (key, value) in serde_json::to_value(settings)?.as_object().unwrap() {
            self.values.insert(format!("settings.{key}"), value.clone());
        }
        fs::create_dir_all(self.path.parent().context("Missing settings directory")?)?;
        let temp = self.path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(&self.values)?)?;
        fs::rename(temp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dotted_keys_override_legacy_without_losing_valid_fields() {
        let data = json!({
            "settings": {"timeFormat":"24h","fontSize":"large","textColor":"#ff0011","showSeconds":true},
            "settings.showSeconds": false, "settings.fontSize":"huge",
            "settings.textOpacity":-1, "settings.backgroundOpacity":12,
            "settings.textColor":"#garbage", "settings.windowSize":{"width":0,"height":200}
        });
        let s = Settings::decode(data.as_object().unwrap());
        assert_eq!(s.time_format, TimeFormat::TwentyFour);
        assert_eq!(s.font_size, FontSize::Large);
        assert!(!s.show_seconds);
        assert_eq!(s.text_color, Color(0xff0011));
        assert_eq!(s.text_opacity, 0.1);
        assert_eq!(s.background_opacity, 1.);
        assert!(s.window_size.is_none());
    }

    #[test]
    fn appearance_edits_keep_format_and_reset_keeps_geometry() {
        let mut s = Settings::default();
        for change in [
            Change::Format(TimeFormat::TwentyFour),
            Change::Seconds(true),
            Change::Date(DateFormat::Short),
            Change::Size(FontSize::XLarge),
            Change::Shortcut("Ctrl+Alt+X".into()),
            Change::Startup(true),
            Change::Theme(Theme::Light),
            Change::TextOpacity(0.8),
        ] {
            s = s.changed(change);
        }
        assert_eq!(s.font_size.pixels(), 40.);
        assert_eq!(s.active_theme, Theme::Light);
        for change in [
            Change::BackgroundOpacity(0.4),
            Change::BackgroundColor(Color(0x222222)),
            Change::TextColor(Color(0xffffff)),
        ] {
            let custom = s.changed(change);
            assert_eq!(custom.active_theme, Theme::Custom);
            assert_eq!(custom.time_format, TimeFormat::TwentyFour);
            assert!(custom.show_seconds && custom.launch_on_startup);
            assert_eq!(custom.global_shortcut, "Ctrl+Alt+X");
            assert_eq!(custom.text_opacity, 0.8);
        }
        s.pinned = true;
        s.window_position = Some(Position { x: -200, y: 100 });
        let reset = s.changed(Change::Reset);
        assert!(reset.pinned);
        assert_eq!(reset.window_position, s.window_position);
        assert_eq!(reset.global_shortcut, DEFAULT_SHORTCUT);
    }

    #[test]
    fn malformed_store_is_left_untouched() {
        let path = std::env::temp_dir().join(format!("aoc-{}-invalid.json", std::process::id()));
        let bytes = br#"{"settings.fontSize":"large","unfinished"#;
        fs::write(&path, bytes).unwrap();
        assert!(Store::open(path.clone()).is_err());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn store_round_trips_and_preserves_unknown_values() {
        let path = std::env::temp_dir().join(format!("aoc-{}-settings.json", std::process::id()));
        fs::write(&path, br#"{"future":15,"settings":{"dateFormat":"full"}}"#).unwrap();
        let (mut store, mut s) = Store::open(path.clone()).unwrap();
        assert_eq!(s.date_format, DateFormat::Full);
        s.window_position = Some(Position { x: -450, y: 23 });
        s.window_size = Some(Size {
            width: 440,
            height: 200,
        });
        s.pinned = true;
        s.font_size = FontSize::XLarge;
        s.apply_theme(Theme::Neon);
        store.save(&s).unwrap();
        store.save(&s).unwrap();
        let (store, loaded) = Store::open(path.clone()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(store.values["future"], 15);
        assert_eq!(store.values["settings.fontSize"], "xlarge");
        assert_eq!(loaded, s);
        assert_eq!(s.reset().window_position, s.window_position);
        assert_eq!(s.reset().window_size, s.window_size);
        assert!(s.reset().pinned);
        assert_eq!(s.reset().active_theme, Theme::Dark);
    }
}
