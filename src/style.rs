// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's own configuration and palette.
//!
//! A host maps its bar or theme into [`LauncherStyle`].  Nothing here imports a
//! bar crate: the launcher can run beside any shell, or without one.
//!
//! The same values arrive by two roads: a host's `launcher.json` snapshot
//! ([`crate::document`]) and the launcher's own Scheme settings file
//! ([`crate::settings`]).  [`SchemeValue`] is the small vocabulary the second
//! road speaks, and [`LauncherStyle::from_alist`] is where it lands, so the
//! decoder stays testable without Guile and without a display.
//!
//! [`diagnose`] is the settings file's other half.  Decoding is deliberately
//! forgiving -- a value that cannot be read falls back to the default, because
//! the launcher re-reads its file on every save and must not disappear over one
//! typo -- and this is where the findings a person can act on are produced.

use crate::launcher;
use crate::launcherkeys::LauncherKeys;

/// A Scheme value crossing the host boundary.
///
/// A launcher does not need Guile: it needs the small value vocabulary a
/// configuration reader already produces.  Keeping it here lets another host
/// read a settings alist without importing hittir's Guile module.
#[derive(Debug, Clone, PartialEq)]
pub enum SchemeValue {
    Bool(bool),
    Integer(i64),
    Number(f64),
    Text(String),
    Symbol(String),
    List(Vec<SchemeValue>),
    Alist(Vec<(String, SchemeValue)>),
    Other,
}

/// The smallest corner radius the card is drawn with: a launcher overlay is a
/// card, and a square one reads as a broken window.
pub const MIN_RADIUS: i32 = 16;

/// The distance from the output's edge a top- or bottom-anchored card keeps.
pub const DEFAULT_MARGIN: i32 = 120;

/// How many matches a typed query asks for.
pub const DEFAULT_RESULT_LIMIT: i32 = 40;

/// How many applications an empty entry lists, so a normal machine can be
/// browsed rather than searched blind.
pub const DEFAULT_APP_LIMIT: i32 = 600;

pub use crate::launcher::CardAnchor;

/// The four geometry values a settings file writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LauncherSettings {
    pub width: i32,
    pub height: i32,
    pub icon_size: i32,
    pub font_scale: i32,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            width: 660,
            height: 640,
            icon_size: 24,
            font_scale: 100,
        }
    }
}

/// The palette, material, behaviour and placement a host gives the launcher
/// card.
#[derive(Debug, Clone, PartialEq)]
pub struct LauncherStyle {
    pub foreground: Option<String>,
    pub background: Option<String>,
    pub accent: Option<String>,
    pub border_color: Option<String>,
    pub radius: i32,
    pub opacity: f64,
    pub blur: i32,
    pub shine: f64,
    pub reflection: f64,
    pub flare: f64,
    pub font: Option<String>,
    pub font_size: Option<String>,
    pub icon_font: Option<String>,
    pub css: Option<String>,

    /// Where the card sits on the output.
    pub anchor: CardAnchor,
    /// The gap between the card and the output's edge, for `top` and `bottom`.
    pub margin: i32,
    /// How many matches a typed query asks for.
    pub result_limit: i32,
    /// How many applications an empty entry lists.
    pub app_limit: i32,
    /// The search URL a `?` query is appended to, instead of the environment's.
    pub web_search: Option<String>,
    /// The terminal command an SSH row runs in, instead of `$TERMINAL`.
    pub terminal: Option<String>,
    /// The mode prefixes, when the file names its own.  An omitted mode keeps
    /// the built-in prefix; an empty string disables one.
    pub prefixes: Option<Vec<(String, String)>>,

    pub settings: LauncherSettings,
}

impl Default for LauncherStyle {
    fn default() -> Self {
        Self {
            foreground: None,
            background: None,
            accent: None,
            border_color: None,
            radius: 0,
            opacity: 1.0,
            blur: 0,
            shine: 0.0,
            reflection: 0.0,
            flare: 0.0,
            font: None,
            font_size: None,
            icon_font: None,
            css: None,
            anchor: CardAnchor::Top,
            margin: DEFAULT_MARGIN,
            result_limit: DEFAULT_RESULT_LIMIT,
            app_limit: DEFAULT_APP_LIMIT,
            web_search: None,
            terminal: None,
            prefixes: None,
            settings: LauncherSettings::default(),
        }
    }
}

impl LauncherStyle {
    pub fn with_settings(mut self, settings: LauncherSettings) -> Self {
        self.settings = settings;

        self
    }

    /// The launcher's own defaults: an opaque card, top-anchored, with the
    /// ranked list limits a launcher is usable at.
    pub fn default_style() -> Self {
        Self::default()
    }

    /// The style `(hittir config)` described, with the launcher's own defaults
    /// for every key the settings file left out.
    ///
    /// An unknown key is ignored, and `#f` -- how Scheme spells "unset" -- is
    /// the same as an omitted one: a settings file that says nothing is the
    /// card this program draws before it is told anything.
    pub fn from_alist(alist: &[(String, SchemeValue)]) -> Self {
        let fallback = Self::default_style();

        Self {
            foreground: text(alist, "foreground"),
            background: text(alist, "background"),
            accent: text(alist, "accent"),
            border_color: text(alist, "border-color"),
            radius: integer(alist, "radius", fallback.radius),
            opacity: number(alist, "opacity", fallback.opacity),
            blur: integer(alist, "blur", fallback.blur),
            shine: number(alist, "shine", fallback.shine),
            reflection: number(alist, "reflection", fallback.reflection),
            flare: number(alist, "flare", fallback.flare),
            font: text(alist, "font"),
            font_size: text(alist, "font-size"),
            icon_font: text(alist, "icon-font"),
            css: text(alist, "css"),
            anchor: text(alist, "anchor")
                .and_then(|anchor| CardAnchor::parse(&anchor))
                .unwrap_or(fallback.anchor),
            margin: integer(alist, "margin", fallback.margin),
            result_limit: integer(alist, "result-limit", fallback.result_limit),
            app_limit: integer(alist, "app-limit", fallback.app_limit),
            web_search: text(alist, "web-search").filter(|base| valid_search_base(base)),
            terminal: text(alist, "terminal"),
            prefixes: prefixes(alist, "prefixes"),
            settings: LauncherSettings {
                width: integer(alist, "width", LauncherSettings::default().width),
                height: integer(alist, "height", LauncherSettings::default().height),
                icon_size: integer(alist, "icon-size", LauncherSettings::default().icon_size),
                font_scale: integer(alist, "font-scale", LauncherSettings::default().font_scale),
            },
        }
    }

    /// The corner radius the card is actually painted with: a settings file may
    /// ask for a sharper corner, and the card stays a card.
    pub fn card_radius(&self) -> i32 {
        self.radius.max(MIN_RADIUS)
    }

    /// The stylesheet this style asks for, for a launcher that read its own
    /// settings and has no shell to generate one.
    ///
    /// The sheet only says what a stylesheet can say: the palette, the corner
    /// radius, the opacity and the font family.  A blur, a shine, a reflection
    /// and a flare are things a compositor draws behind the card, so they stay
    /// values a host reads rather than declarations invented here.
    pub fn card_css(&self, widget_id: &str) -> String {
        let mut declarations = String::new();

        if let Some(background) = &self.background {
            declarations.push_str(&format!("    background-color: {background};\n"));
        }

        if let Some(foreground) = &self.foreground {
            declarations.push_str(&format!("    color: {foreground};\n"));
        }

        if let Some(border) = &self.border_color {
            declarations.push_str(&format!("    border: 1px solid {border};\n"));
        }

        if let Some(font) = &self.font {
            declarations.push_str(&format!("    font-family: {font};\n"));
        }

        declarations.push_str(&format!("    border-radius: {}px;\n", self.card_radius()));

        if self.opacity.is_finite() && self.opacity < 1.0 {
            declarations.push_str(&format!("    opacity: {};\n", self.opacity.clamp(0.0, 1.0)));
        }

        let mut sheet = format!("window#{widget_id} .hittir {{\n{declarations}}}\n");

        if let Some(accent) = &self.accent {
            sheet.push_str(&format!(
                "window#{widget_id} .hittir-entry:focus {{\n    border-color: {accent};\n}}\n"
            ));
        }

        sheet
    }
}

/// The CSS id for a named surface.
pub fn widget_id(name: &str) -> String {
    let source = if name.is_empty() { "surface" } else { name };
    let mut id = String::from("hittir-");

    for character in source.chars() {
        id.push(
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            },
        );
    }

    id
}

/// A key's value, or nothing when the settings file did not name it.
fn value_at<'a>(alist: &'a [(String, SchemeValue)], key: &str) -> Option<&'a SchemeValue> {
    alist
        .iter()
        .find_map(|(candidate, value)| (candidate == key).then_some(value))
}

/// A text value.  A symbol is read as its name, and an empty string is "unset"
/// so a host can clear a colour by writing `""`.
fn text(alist: &[(String, SchemeValue)], key: &str) -> Option<String> {
    match value_at(alist, key) {
        Some(SchemeValue::Text(value) | SchemeValue::Symbol(value)) if !value.is_empty() => {
            Some(value.clone())
        }
        _ => None,
    }
}

fn integer(alist: &[(String, SchemeValue)], key: &str, fallback: i32) -> i32 {
    match value_at(alist, key) {
        Some(SchemeValue::Integer(value)) => *value,
        Some(SchemeValue::Number(value)) if value.is_finite() => value.round() as i64,
        _ => i64::from(fallback),
    }
    .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

fn number(alist: &[(String, SchemeValue)], key: &str, fallback: f64) -> f64 {
    match value_at(alist, key) {
        Some(SchemeValue::Integer(value)) => *value as f64,
        Some(SchemeValue::Number(value)) if value.is_finite() => *value,
        _ => fallback,
    }
}

/// A mode-prefix map.  `#f` (an absent key) is "the built-in map", and so is an
/// empty map: a map names only the modes it changes.
fn prefixes(alist: &[(String, SchemeValue)], key: &str) -> Option<Vec<(String, String)>> {
    match value_at(alist, key)? {
        SchemeValue::Alist(entries) => Some(
            entries
                .iter()
                .filter_map(|(mode, value)| match value {
                    SchemeValue::Text(prefix) | SchemeValue::Symbol(prefix) => {
                        Some((mode.clone(), prefix.clone()))
                    }
                    _ => None,
                })
                .collect(),
        ),
        SchemeValue::List(items) if items.is_empty() => Some(Vec::new()),
        _ => None,
    }
}

/// What a key's value is expected to be, for [`diagnose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Integer,
    Number,
    Mode,
    Anchor,
    Prefixes,
}

impl Kind {
    fn accepts(self, value: &SchemeValue) -> bool {
        // `#f` is Scheme's "unset" for every key, and an empty string clears a
        // text value; neither is a mistake to report.
        if matches!(value, SchemeValue::Bool(false)) {
            return true;
        }

        match self {
            Self::Text => matches!(value, SchemeValue::Text(_) | SchemeValue::Symbol(_)),
            Self::Integer => match value {
                SchemeValue::Integer(_) => true,
                SchemeValue::Number(number) => number.is_finite(),
                _ => false,
            },
            Self::Number => matches!(value, SchemeValue::Integer(_) | SchemeValue::Number(_)),
            Self::Mode | Self::Anchor => {
                matches!(value, SchemeValue::Text(_) | SchemeValue::Symbol(_))
            }
            Self::Prefixes => match value {
                SchemeValue::Alist(_) => true,
                SchemeValue::List(items) => items.is_empty(),
                _ => false,
            },
        }
    }

    fn expected(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Integer => "an integer",
            Self::Number => "a number",
            Self::Mode => "a mode name",
            Self::Anchor => "one of top, center or bottom",
            Self::Prefixes => "an alist of mode to prefix",
        }
    }
}

/// Every key this version reads, and what it holds.
const KEYS: &[(&str, Kind)] = &[
    ("width", Kind::Integer),
    ("height", Kind::Integer),
    ("icon-size", Kind::Integer),
    ("font-scale", Kind::Integer),
    ("default-mode", Kind::Mode),
    ("foreground", Kind::Text),
    ("background", Kind::Text),
    ("accent", Kind::Text),
    ("border-color", Kind::Text),
    ("radius", Kind::Integer),
    ("opacity", Kind::Number),
    ("blur", Kind::Integer),
    ("shine", Kind::Number),
    ("reflection", Kind::Number),
    ("flare", Kind::Number),
    ("font", Kind::Text),
    ("font-size", Kind::Text),
    ("icon-font", Kind::Text),
    ("css", Kind::Text),
    ("anchor", Kind::Anchor),
    ("margin", Kind::Integer),
    ("result-limit", Kind::Integer),
    ("app-limit", Kind::Integer),
    ("web-search", Kind::Text),
    ("terminal", Kind::Text),
    ("prefixes", Kind::Prefixes),
];

/// One clamped integer setting: the key, the same clamp the card is drawn
/// with, and the range a person can write.
type Bound = (&'static str, fn(i32) -> i32, i64, i64);

/// Every key the settings vocabulary reads, in the order the checker knows
/// them.  The Scheme defaults and `--dump-default-config` should cover exactly
/// this set; a test keeps the three lists from drifting apart.
pub fn config_keys() -> Vec<&'static str> {
    KEYS.iter().map(|(key, _)| *key).collect()
}

/// Whether a `#:web-search` base is one the launcher can open.
pub fn valid_search_base(base: &str) -> bool {
    base.starts_with("https://") || base.starts_with("http://")
}

fn kind_of(key: &str) -> Option<Kind> {
    KEYS.iter()
        .find_map(|(candidate, kind)| (*candidate == key).then_some(*kind))
}

/// How a value reads in a diagnostic.
fn describe(value: &SchemeValue) -> &'static str {
    match value {
        SchemeValue::Bool(_) => "a boolean",
        SchemeValue::Integer(_) | SchemeValue::Number(_) => "a number",
        SchemeValue::Text(_) => "text",
        SchemeValue::Symbol(_) => "a symbol",
        SchemeValue::List(_) => "a list",
        SchemeValue::Alist(_) => "an alist",
        SchemeValue::Other => "an unsupported value",
    }
}

/// What a settings file says that this launcher cannot honour.
///
/// The findings are lines meant for a person, in the order the keys appear.
/// They are warnings, not errors: the file still loads, with the default where
/// a value could not be read and the clamped value where it could not be
/// drawn.  `hittir --check-config` prints them and answers a failed exit status
/// when there is at least one, which is how a typo stops being silent.
pub fn diagnose(alist: &[(String, SchemeValue)]) -> Vec<String> {
    let mut findings = Vec::new();

    for (key, value) in alist {
        let Some(kind) = kind_of(key) else {
            findings.push(format!(
                "warning: #:{key} is not a setting this version reads; it is ignored"
            ));
            continue;
        };

        if !kind.accepts(value) {
            findings.push(format!(
                "warning: #:{key} is {}, not {}; the launcher uses its default",
                describe(value),
                kind.expected()
            ));
        }
    }

    let bounds: [Bound; 6] = [
        ("width", launcher::clamp_width, 360, 1600),
        ("height", launcher::clamp_height, 300, 1200),
        ("icon-size", launcher::clamp_icon_size, 16, 64),
        ("font-scale", launcher::clamp_font_scale, 75, 200),
        ("result-limit", launcher::clamp_result_limit, 1, 500),
        ("app-limit", launcher::clamp_app_limit, 1, 5000),
    ];

    for (key, clamp, low, high) in bounds {
        let asked = match value_at(alist, key) {
            Some(SchemeValue::Integer(value)) => Some(*value),
            Some(SchemeValue::Number(value)) if value.is_finite() => Some(*value as i64),
            _ => None,
        };
        let Some(asked) = asked else {
            continue;
        };
        let drawn = clamp(integer(alist, key, low as i32));

        if i64::from(drawn) != asked {
            findings.push(format!(
                "warning: #:{key} {asked} is outside {low}..{high}; it is drawn as {drawn}"
            ));
        }
    }

    if let Some(radius) = value_at(alist, "radius").and_then(|value| match value {
        SchemeValue::Integer(value) => Some(*value as i32),
        _ => None,
    }) && radius > 0
        && radius < MIN_RADIUS
    {
        findings.push(format!(
            "warning: #:radius {radius} is smaller than the card's {MIN_RADIUS}px corner; it is drawn as {MIN_RADIUS}"
        ));
    }

    for key in ["opacity", "shine", "reflection", "flare"] {
        let Some(value) = value_at(alist, key) else {
            continue;
        };
        let value = match value {
            SchemeValue::Integer(value) => *value as f64,
            SchemeValue::Number(value) => *value,
            _ => continue,
        };

        if !(0.0..=1.0).contains(&value) {
            findings.push(format!(
                "warning: #:{key} {value} is outside 0..1; it is treated as {}",
                value.clamp(0.0, 1.0)
            ));
        }
    }

    if let Some(margin) = value_at(alist, "margin").and_then(|value| match value {
        SchemeValue::Integer(value) => Some(*value as i32),
        _ => None,
    }) && margin < 0
    {
        findings.push(format!(
            "warning: #:margin {margin} is negative; the card keeps its edge at 0"
        ));
    }

    if let Some(anchor) = text(alist, "anchor")
        && CardAnchor::parse(&anchor).is_none()
    {
        findings.push(format!(
            "warning: #:anchor \"{anchor}\" is not top, center or bottom; the card stays at the top"
        ));
    }

    if let Some(mode) = text(alist, "default-mode")
        && !LauncherKeys::is_mode(&mode)
    {
        findings.push(format!(
            "warning: #:default-mode \"{mode}\" is not one of {}; the launcher opens in app",
            crate::launcherkeys::MODES.join(", ")
        ));
    }

    if let Some(base) = text(alist, "web-search")
        && !valid_search_base(&base)
    {
        findings.push(format!(
            "warning: #:web-search \"{base}\" is not an http(s) URL; the launcher uses its default search"
        ));
    }

    findings.extend(prefix_findings(alist));

    findings
}

/// What a prefix map gets wrong: a mode this launcher does not have, a prefix
/// that is not text, and two modes on one key.  A longer prefix is not a clash:
/// the launcher tries the longest match first, so `~` and `~~` are both
/// reachable.  Equal prefixes are a clash, and the winner is the mode the
/// launcher's mode table lists first -- not the map's order.
fn prefix_findings(alist: &[(String, SchemeValue)]) -> Vec<String> {
    let Some(SchemeValue::Alist(prefixes)) = value_at(alist, "prefixes") else {
        return Vec::new();
    };

    let mut findings = Vec::new();
    let mut by_prefix: Vec<(&str, Vec<&str>)> = Vec::new();

    for (mode, value) in prefixes {
        if !LauncherKeys::is_mode(mode) {
            findings.push(format!(
                "warning: #:prefixes names \"{mode}\", which is not a mode; it is ignored"
            ));
            continue;
        }

        let prefix = match value {
            SchemeValue::Text(prefix) | SchemeValue::Symbol(prefix) => prefix.as_str(),
            other => {
                findings.push(format!(
                    "warning: #:prefixes gives {mode} {}, not a prefix string; it is ignored",
                    describe(other)
                ));
                continue;
            }
        };

        if prefix.is_empty() {
            continue;
        }

        if let Some((_, modes)) = by_prefix.iter_mut().find(|(seen, _)| *seen == prefix) {
            modes.push(mode);
        } else {
            by_prefix.push((prefix, vec![mode]));
        }
    }

    for (prefix, modes) in by_prefix {
        if modes.len() < 2 {
            continue;
        }

        let winner = modes
            .iter()
            .min_by_key(|mode| {
                crate::launcherkeys::MODES
                    .iter()
                    .position(|candidate| *candidate == **mode)
                    .unwrap_or(usize::MAX)
            })
            .expect("a clash has at least two modes");

        findings.push(format!(
            "warning: #:prefixes gives \"{prefix}\" to {}; {winner} wins, so the others cannot be reached with it",
            modes.join(", ")
        ));
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::{CardAnchor, LauncherSettings, LauncherStyle, SchemeValue, diagnose};

    fn alist(entries: Vec<(&str, SchemeValue)>) -> Vec<(String, SchemeValue)> {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()
    }

    fn text(value: &str) -> SchemeValue {
        SchemeValue::Text(value.to_owned())
    }

    #[test]
    fn an_empty_settings_file_is_the_launcher_default() {
        let style = LauncherStyle::from_alist(&[]);

        assert_eq!(style, LauncherStyle::default_style());
        assert_eq!(style.opacity, 1.0);
        assert_eq!(style.settings, LauncherSettings::default());
        assert_eq!(style.settings.width, 660);
        assert_eq!(style.anchor, CardAnchor::Top);
        assert_eq!(style.margin, 120);
        assert_eq!(style.result_limit, 40);
        assert_eq!(style.app_limit, 600);
        assert_eq!(style.prefixes, None);
    }

    #[test]
    fn every_key_is_read_and_an_unknown_one_is_ignored() {
        let style = LauncherStyle::from_alist(&alist(vec![
            ("width", SchemeValue::Integer(700)),
            ("height", SchemeValue::Integer(500)),
            ("icon-size", SchemeValue::Integer(32)),
            ("font-scale", SchemeValue::Integer(90)),
            ("foreground", text("#ffffff")),
            ("background", text("#101010")),
            ("accent", text("#7aa2f7")),
            ("border-color", text("#303030")),
            ("radius", SchemeValue::Integer(16)),
            ("opacity", SchemeValue::Number(0.94)),
            ("blur", SchemeValue::Integer(8)),
            ("shine", SchemeValue::Number(0.2)),
            ("reflection", SchemeValue::Number(0.1)),
            ("flare", SchemeValue::Number(0.05)),
            ("font", text("Inter")),
            ("font-size", text("11pt")),
            ("icon-font", text("Symbols")),
            ("css", text(".hittir { color: red; }")),
            ("anchor", SchemeValue::Symbol("bottom".to_owned())),
            ("margin", SchemeValue::Integer(24)),
            ("result-limit", SchemeValue::Integer(25)),
            ("app-limit", SchemeValue::Integer(300)),
            ("web-search", text("https://example.test/?q=")),
            ("terminal", text("foot")),
            (
                "prefixes",
                SchemeValue::Alist(vec![
                    ("window".to_owned(), text("~")),
                    ("run".to_owned(), text("")),
                ]),
            ),
            ("future-field", SchemeValue::Integer(3)),
        ]));

        assert_eq!(style.settings.width, 700);
        assert_eq!(style.settings.height, 500);
        assert_eq!(style.settings.icon_size, 32);
        assert_eq!(style.settings.font_scale, 90);
        assert_eq!(style.foreground.as_deref(), Some("#ffffff"));
        assert_eq!(style.background.as_deref(), Some("#101010"));
        assert_eq!(style.accent.as_deref(), Some("#7aa2f7"));
        assert_eq!(style.border_color.as_deref(), Some("#303030"));
        assert_eq!(style.radius, 16);
        assert_eq!(style.opacity, 0.94);
        assert_eq!(style.blur, 8);
        assert_eq!(style.shine, 0.2);
        assert_eq!(style.reflection, 0.1);
        assert_eq!(style.flare, 0.05);
        assert_eq!(style.font.as_deref(), Some("Inter"));
        assert_eq!(style.font_size.as_deref(), Some("11pt"));
        assert_eq!(style.icon_font.as_deref(), Some("Symbols"));
        assert_eq!(style.css.as_deref(), Some(".hittir { color: red; }"));
        assert_eq!(style.anchor, CardAnchor::Bottom);
        assert_eq!(style.margin, 24);
        assert_eq!(style.result_limit, 25);
        assert_eq!(style.app_limit, 300);
        assert_eq!(
            style.web_search.as_deref(),
            Some("https://example.test/?q=")
        );
        assert_eq!(style.terminal.as_deref(), Some("foot"));
        assert_eq!(
            style.prefixes,
            Some(vec![
                ("window".to_owned(), "~".to_owned()),
                ("run".to_owned(), String::new()),
            ])
        );
    }

    #[test]
    fn false_is_unset_and_an_empty_string_is_unset_too() {
        let style = LauncherStyle::from_alist(&alist(vec![
            ("font", SchemeValue::Bool(false)),
            ("font-size", text("")),
            ("background", SchemeValue::Other),
            ("prefixes", SchemeValue::Bool(false)),
        ]));

        assert_eq!(style.font, None);
        assert_eq!(style.font_size, None);
        assert_eq!(style.background, None);
        assert_eq!(style.prefixes, None);
    }

    #[test]
    fn an_empty_prefix_list_is_a_map_that_changes_nothing() {
        let style =
            LauncherStyle::from_alist(&alist(vec![("prefixes", SchemeValue::List(Vec::new()))]));

        assert_eq!(style.prefixes, Some(Vec::new()));
    }

    #[test]
    fn the_generated_sheet_names_the_card_and_its_palette() {
        let style = LauncherStyle {
            background: Some("#101010".to_owned()),
            accent: Some("#7aa2f7".to_owned()),
            radius: 20,
            opacity: 0.9,
            ..LauncherStyle::default_style()
        };
        let sheet = style.card_css("hittir-launcher");

        assert!(sheet.contains("window#hittir-launcher .hittir {"));
        assert!(sheet.contains("background-color: #101010;"));
        assert!(sheet.contains("border-radius: 20px;"));
        assert!(sheet.contains("opacity: 0.9;"));
        assert!(sheet.contains("border-color: #7aa2f7;"));
        // An unset colour says nothing rather than a made-up one.
        assert!(!sheet.contains("color:;"));
    }

    #[test]
    fn a_clean_settings_file_has_no_findings() {
        let entries = alist(vec![
            ("width", SchemeValue::Integer(700)),
            ("opacity", SchemeValue::Number(0.9)),
            ("anchor", SchemeValue::Symbol("center".to_owned())),
            (
                "prefixes",
                SchemeValue::Alist(vec![("window".to_owned(), text("@"))]),
            ),
        ]);

        assert_eq!(diagnose(&entries), Vec::<String>::new());
    }

    #[test]
    fn a_typo_and_a_wrong_type_are_both_reported() {
        let findings = diagnose(&alist(vec![
            (
                "future-material",
                SchemeValue::Symbol("holographic".to_owned()),
            ),
            ("width", text("wide")),
        ]));

        assert_eq!(findings.len(), 2);
        assert!(findings[0].contains("#:future-material"));
        assert!(findings[1].contains("#:width"));
        assert!(findings[1].contains("integer"));
    }

    #[test]
    fn a_value_that_is_drawn_differently_is_reported() {
        let findings = diagnose(&alist(vec![
            ("width", SchemeValue::Integer(100)),
            ("radius", SchemeValue::Integer(2)),
            ("opacity", SchemeValue::Number(1.4)),
            ("result-limit", SchemeValue::Integer(0)),
        ]));

        assert_eq!(findings.len(), 4, "{findings:?}");
        assert!(findings.iter().any(|line| line.contains("drawn as 360")));
        assert!(findings.iter().any(|line| line.contains("16px")));
        assert!(findings.iter().any(|line| line.contains("0..1")));
        assert!(findings.iter().any(|line| line.contains("drawn as 1")));
    }

    #[test]
    fn an_unknown_anchor_and_mode_are_reported() {
        let findings = diagnose(&alist(vec![
            ("anchor", SchemeValue::Symbol("sideways".to_owned())),
            ("default-mode", SchemeValue::Symbol("telepathy".to_owned())),
        ]));

        assert_eq!(findings.len(), 2);
        assert!(findings[0].contains("sideways"));
        assert!(findings[1].contains("telepathy"));
    }

    #[test]
    fn a_prefix_map_is_checked_against_the_modes() {
        // An unknown mode is one finding on its own: it is dropped before the
        // duplicate-prefix rule looks at it.
        let findings = diagnose(&alist(vec![(
            "prefixes",
            SchemeValue::Alist(vec![
                ("window".to_owned(), text("~")),
                ("telepathy".to_owned(), text("~")),
            ]),
        )]));

        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("telepathy"));

        // Two known modes on one key are ambiguous, because the later one is
        // never reached.
        let findings = diagnose(&alist(vec![(
            "prefixes",
            SchemeValue::Alist(vec![
                ("window".to_owned(), text("~")),
                ("file".to_owned(), text("~")),
            ]),
        )]));

        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("window wins"), "{findings:?}");
        assert!(findings[0].contains("file"), "{findings:?}");

        // The map's order does not decide the winner: the mode table does, so
        // listing `file` first still names `window` as the one that wins.
        let findings = diagnose(&alist(vec![(
            "prefixes",
            SchemeValue::Alist(vec![
                ("file".to_owned(), text("~")),
                ("window".to_owned(), text("~")),
            ]),
        )]));

        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("window wins"), "{findings:?}");

        // A longer prefix that begins with a shorter one is not a clash: the
        // launcher tries the longest match, so both modes stay reachable.
        let findings = diagnose(&alist(vec![(
            "prefixes",
            SchemeValue::Alist(vec![
                ("window".to_owned(), text("~~")),
                ("file".to_owned(), text("~")),
            ]),
        )]));

        assert!(findings.is_empty(), "{findings:?}");

        // A value that is not text cannot become a prefix, and is reported
        // rather than silently dropped after the type check has passed.
        let findings = diagnose(&alist(vec![(
            "prefixes",
            SchemeValue::Alist(vec![("window".to_owned(), SchemeValue::Integer(5))]),
        )]));

        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("not a prefix string"));
    }

    #[test]
    fn an_unusable_search_base_is_unset_and_reported() {
        let entries = alist(vec![("web-search", text("example.com/?q="))]);
        let style = LauncherStyle::from_alist(&entries);
        let findings = diagnose(&entries);

        assert_eq!(style.web_search, None);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("default search"));

        // A base the launcher can open is kept.
        let entries = alist(vec![("web-search", text("https://example.test/?q="))]);

        assert_eq!(
            LauncherStyle::from_alist(&entries).web_search.as_deref(),
            Some("https://example.test/?q=")
        );
        assert!(diagnose(&entries).is_empty());
    }
}
