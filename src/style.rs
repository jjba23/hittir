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
            width: default_integer("width"),
            height: default_integer("height"),
            icon_size: default_integer("icon-size"),
            font_scale: default_integer("font-scale"),
        }
    }
}

/// The palette, material and typography of the card.
///
/// This is the half a theme owns: the four colours, the corner, the opacity and
/// the font.  A host that only wants to restyle a launcher can build an
/// [`Appearance`] and leave [`Behaviour`] at its defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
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
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            foreground: default_text("foreground"),
            background: default_text("background"),
            accent: default_text("accent"),
            border_color: default_text("border-color"),
            radius: default_integer("radius"),
            opacity: default_number("opacity"),
            blur: default_integer("blur"),
            shine: default_number("shine"),
            reflection: default_number("reflection"),
            flare: default_number("flare"),
            font: default_text("font"),
            font_size: default_text("font-size"),
            icon_font: default_text("icon-font"),
            css: default_text("css"),
        }
    }
}

impl Appearance {
    /// The corner radius the card is actually painted with: a settings file may
    /// ask for a sharper corner, and the card stays a card.
    pub fn card_radius(&self) -> i32 {
        self.radius.max(MIN_RADIUS)
    }

    /// The stylesheet this appearance asks for, for a launcher that read its own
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

/// How the card is laid out and behaves: its geometry, its placement, the list
/// limits, the environment overrides and the mode prefixes.
///
/// This is the half a session owns.  A theme can be swapped without touching
/// it, and a host that only supplies placement and limits leaves [`Appearance`]
/// at its defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Behaviour {
    /// The width, height, icon size and font scale the card is drawn at.
    pub settings: LauncherSettings,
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
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            settings: LauncherSettings::default(),
            anchor: default_anchor("anchor"),
            margin: default_integer("margin"),
            result_limit: default_integer("result-limit"),
            app_limit: default_integer("app-limit"),
            web_search: default_text("web-search"),
            terminal: default_text("terminal"),
            prefixes: None,
        }
    }
}

/// The appearance and behaviour a host gives the launcher card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LauncherStyle {
    pub appearance: Appearance,
    pub behaviour: Behaviour,
}

impl LauncherStyle {
    /// A convenience for a host that has geometry but no other behaviour: it
    /// sets [`Behaviour::settings`] and leaves the appearance alone.
    pub fn with_settings(mut self, settings: LauncherSettings) -> Self {
        self.behaviour.settings = settings;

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
        let mut style = Self::default_style();

        for spec in KEY_SPECS {
            let (Some(field), Some(value)) = (spec.field, value_at(alist, spec.scheme)) else {
                continue;
            };

            match spec.kind {
                Kind::Integer => {
                    if let Some(value) = scheme_integer(value) {
                        set_integer(&mut style, field, value);
                    }
                }
                Kind::Number => {
                    if let Some(value) = scheme_number(value) {
                        set_number(&mut style, field, value);
                    }
                }
                Kind::Text => {
                    if let Some(value) = scheme_text(value)
                        && (field != Field::WebSearch || valid_search_base(&value))
                    {
                        set_text(&mut style, field, Some(value));
                    }
                }
                Kind::Anchor => {
                    if let Some(anchor) =
                        scheme_text(value).and_then(|text| CardAnchor::parse(&text))
                    {
                        set_anchor(&mut style, field, anchor);
                    }
                }
                Kind::Prefixes => {
                    if let Some(prefixes) = scheme_prefixes(value) {
                        set_prefixes(&mut style, field, prefixes);
                    }
                }
                Kind::Mode => {}
            }
        }

        style
    }

    /// The corner radius the card is actually painted with.
    ///
    /// A convenience delegation to [`Appearance::card_radius`], kept on the
    /// whole style for callers that hold one.
    pub fn card_radius(&self) -> i32 {
        self.appearance.card_radius()
    }

    /// The stylesheet this style asks for.
    ///
    /// A convenience delegation to [`Appearance::card_css`].
    pub fn card_css(&self, widget_id: &str) -> String {
        self.appearance.card_css(widget_id)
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
    value_at(alist, key).and_then(scheme_text)
}

fn integer(alist: &[(String, SchemeValue)], key: &str, fallback: i32) -> i32 {
    value_at(alist, key)
        .and_then(scheme_integer)
        .unwrap_or(fallback)
}

fn scheme_integer(value: &SchemeValue) -> Option<i32> {
    let integer = match value {
        SchemeValue::Integer(value) => *value,
        SchemeValue::Number(value) if value.is_finite() => value.round() as i64,
        _ => return None,
    };

    Some(integer.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
}

fn scheme_number(value: &SchemeValue) -> Option<f64> {
    match value {
        SchemeValue::Integer(value) => Some(*value as f64),
        SchemeValue::Number(value) if value.is_finite() => Some(*value),
        _ => None,
    }
}

fn scheme_text(value: &SchemeValue) -> Option<String> {
    match value {
        SchemeValue::Text(value) | SchemeValue::Symbol(value) if !value.is_empty() => {
            Some(value.clone())
        }
        _ => None,
    }
}

fn scheme_prefixes(value: &SchemeValue) -> Option<Vec<(String, String)>> {
    match value {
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

pub(crate) fn set_integer(style: &mut LauncherStyle, field: Field, value: i32) {
    match field {
        Field::Width => style.behaviour.settings.width = value,
        Field::Height => style.behaviour.settings.height = value,
        Field::IconSize => style.behaviour.settings.icon_size = value,
        Field::FontScale => style.behaviour.settings.font_scale = value,
        Field::Radius => style.appearance.radius = value,
        Field::Blur => style.appearance.blur = value,
        Field::Margin => style.behaviour.margin = value,
        Field::ResultLimit => style.behaviour.result_limit = value,
        Field::AppLimit => style.behaviour.app_limit = value,
        other => panic!("{other:?} is not an integer field"),
    }
}

pub(crate) fn set_number(style: &mut LauncherStyle, field: Field, value: f64) {
    match field {
        Field::Opacity => style.appearance.opacity = value,
        Field::Shine => style.appearance.shine = value,
        Field::Reflection => style.appearance.reflection = value,
        Field::Flare => style.appearance.flare = value,
        other => panic!("{other:?} is not a number field"),
    }
}

pub(crate) fn set_text(style: &mut LauncherStyle, field: Field, value: Option<String>) {
    match field {
        Field::Foreground => style.appearance.foreground = value,
        Field::Background => style.appearance.background = value,
        Field::Accent => style.appearance.accent = value,
        Field::BorderColor => style.appearance.border_color = value,
        Field::Font => style.appearance.font = value,
        Field::FontSize => style.appearance.font_size = value,
        Field::IconFont => style.appearance.icon_font = value,
        Field::Css => style.appearance.css = value,
        Field::WebSearch => style.behaviour.web_search = value,
        Field::Terminal => style.behaviour.terminal = value,
        other => panic!("{other:?} is not a text field"),
    }
}

pub(crate) fn set_anchor(style: &mut LauncherStyle, field: Field, value: CardAnchor) {
    match field {
        Field::Anchor => style.behaviour.anchor = value,
        other => panic!("{other:?} is not an anchor field"),
    }
}

pub(crate) fn set_prefixes(style: &mut LauncherStyle, field: Field, value: Vec<(String, String)>) {
    match field {
        Field::Prefixes => style.behaviour.prefixes = Some(value),
        other => panic!("{other:?} is not a prefix field"),
    }
}

/// What a key's value is expected to be, for [`diagnose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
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

/// A key's default, in the small vocabulary the starter file and both
/// decoders understand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum DefaultValue {
    Integer(i64),
    Number(f64),
    Symbol(&'static str),
    /// `#f` in Scheme, `null` in a snapshot: a value the card inherits.
    Unset,
}

/// The clamp one integer key is drawn with, and the range a person can write.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Clamp {
    pub(crate) draw: fn(i32) -> i32,
    pub(crate) low: i64,
    pub(crate) high: i64,
}

/// The Rust field a table entry writes.  Both the Scheme decoder and the
/// snapshot decoder switch on this, so a key has one destination rather than
/// one arm per source format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Field {
    Width,
    Height,
    IconSize,
    FontScale,
    Foreground,
    Background,
    Accent,
    BorderColor,
    Radius,
    Opacity,
    Blur,
    Shine,
    Reflection,
    Flare,
    Font,
    FontSize,
    IconFont,
    Css,
    Anchor,
    Margin,
    ResultLimit,
    AppLimit,
    WebSearch,
    Terminal,
    Prefixes,
}

/// One setting this version reads: its name in Scheme, its name in a snapshot,
/// what it holds, and the default when neither source names it.
///
/// This table is the one inventory.  `LauncherStyle`'s defaults, the checker,
/// `--dump-default-config`, both decoders and the guards in this module and
/// `document` all read it, so a key added here cannot be forgotten in one of
/// them without a test failing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeySpec {
    pub(crate) scheme: &'static str,
    /// The style field this key writes; `None` for `default-mode`, which the
    /// key map owns instead of the style.
    pub(crate) field: Option<Field>,
    /// `None` for a key the snapshot format does not carry (`default-mode`).
    pub(crate) snapshot: Option<&'static str>,
    /// Whether a snapshot key sits inside its `settings` object.
    pub(crate) nested: bool,
    pub(crate) kind: Kind,
    pub(crate) default: DefaultValue,
    pub(crate) clamp: Option<Clamp>,
    /// Whether a number is a unit-interval value the checker reports outside
    /// `0..1` (opacity and the three material amounts).
    pub(crate) unit: bool,
}

/// Every key this version reads, in the order the settings file and the starter
/// dump list them.
pub(crate) const KEY_SPECS: &[KeySpec] = &[
    KeySpec {
        scheme: "width",
        field: Some(Field::Width),
        snapshot: Some("width"),
        nested: true,
        kind: Kind::Integer,
        default: DefaultValue::Integer(660),
        clamp: Some(Clamp {
            draw: launcher::clamp_width,
            low: 360,
            high: 1600,
        }),
        unit: false,
    },
    KeySpec {
        scheme: "height",
        field: Some(Field::Height),
        snapshot: Some("height"),
        nested: true,
        kind: Kind::Integer,
        default: DefaultValue::Integer(640),
        clamp: Some(Clamp {
            draw: launcher::clamp_height,
            low: 300,
            high: 1200,
        }),
        unit: false,
    },
    KeySpec {
        scheme: "icon-size",
        field: Some(Field::IconSize),
        snapshot: Some("icon_size"),
        nested: true,
        kind: Kind::Integer,
        default: DefaultValue::Integer(24),
        clamp: Some(Clamp {
            draw: launcher::clamp_icon_size,
            low: 16,
            high: 64,
        }),
        unit: false,
    },
    KeySpec {
        scheme: "font-scale",
        field: Some(Field::FontScale),
        snapshot: Some("font_scale"),
        nested: true,
        kind: Kind::Integer,
        default: DefaultValue::Integer(100),
        clamp: Some(Clamp {
            draw: launcher::clamp_font_scale,
            low: 75,
            high: 200,
        }),
        unit: false,
    },
    KeySpec {
        scheme: "default-mode",
        field: None,
        snapshot: None,
        nested: false,
        kind: Kind::Mode,
        default: DefaultValue::Symbol(crate::launcherkeys::DEFAULT_MODE),
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "foreground",
        field: Some(Field::Foreground),
        snapshot: Some("foreground"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "background",
        field: Some(Field::Background),
        snapshot: Some("background"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "accent",
        field: Some(Field::Accent),
        snapshot: Some("accent"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "border-color",
        field: Some(Field::BorderColor),
        snapshot: Some("border_color"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "radius",
        field: Some(Field::Radius),
        snapshot: Some("radius"),
        nested: false,
        kind: Kind::Integer,
        default: DefaultValue::Integer(0),
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "opacity",
        field: Some(Field::Opacity),
        snapshot: Some("opacity"),
        nested: false,
        kind: Kind::Number,
        default: DefaultValue::Number(1.0),
        clamp: None,
        unit: true,
    },
    KeySpec {
        scheme: "blur",
        field: Some(Field::Blur),
        snapshot: Some("blur"),
        nested: false,
        kind: Kind::Integer,
        default: DefaultValue::Integer(0),
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "shine",
        field: Some(Field::Shine),
        snapshot: Some("shine"),
        nested: false,
        kind: Kind::Number,
        default: DefaultValue::Number(0.0),
        clamp: None,
        unit: true,
    },
    KeySpec {
        scheme: "reflection",
        field: Some(Field::Reflection),
        snapshot: Some("reflection"),
        nested: false,
        kind: Kind::Number,
        default: DefaultValue::Number(0.0),
        clamp: None,
        unit: true,
    },
    KeySpec {
        scheme: "flare",
        field: Some(Field::Flare),
        snapshot: Some("flare"),
        nested: false,
        kind: Kind::Number,
        default: DefaultValue::Number(0.0),
        clamp: None,
        unit: true,
    },
    KeySpec {
        scheme: "font",
        field: Some(Field::Font),
        snapshot: Some("font"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "font-size",
        field: Some(Field::FontSize),
        snapshot: Some("font_size"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "icon-font",
        field: Some(Field::IconFont),
        snapshot: Some("icon_font"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "css",
        field: Some(Field::Css),
        snapshot: Some("css"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "anchor",
        field: Some(Field::Anchor),
        snapshot: Some("anchor"),
        nested: false,
        kind: Kind::Anchor,
        default: DefaultValue::Symbol("top"),
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "margin",
        field: Some(Field::Margin),
        snapshot: Some("margin"),
        nested: false,
        kind: Kind::Integer,
        default: DefaultValue::Integer(DEFAULT_MARGIN as i64),
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "result-limit",
        field: Some(Field::ResultLimit),
        snapshot: Some("result_limit"),
        nested: false,
        kind: Kind::Integer,
        default: DefaultValue::Integer(DEFAULT_RESULT_LIMIT as i64),
        clamp: Some(Clamp {
            draw: launcher::clamp_result_limit,
            low: 1,
            high: 500,
        }),
        unit: false,
    },
    KeySpec {
        scheme: "app-limit",
        field: Some(Field::AppLimit),
        snapshot: Some("app_limit"),
        nested: false,
        kind: Kind::Integer,
        default: DefaultValue::Integer(DEFAULT_APP_LIMIT as i64),
        clamp: Some(Clamp {
            draw: launcher::clamp_app_limit,
            low: 1,
            high: 5000,
        }),
        unit: false,
    },
    KeySpec {
        scheme: "web-search",
        field: Some(Field::WebSearch),
        snapshot: Some("web_search"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "terminal",
        field: Some(Field::Terminal),
        snapshot: Some("terminal"),
        nested: false,
        kind: Kind::Text,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
    KeySpec {
        scheme: "prefixes",
        field: Some(Field::Prefixes),
        snapshot: Some("prefixes"),
        nested: false,
        kind: Kind::Prefixes,
        default: DefaultValue::Unset,
        clamp: None,
        unit: false,
    },
];

/// The one key inventory, for sibling modules that build a snapshot or a
/// starter file from it.
pub(crate) fn key_specs() -> &'static [KeySpec] {
    KEY_SPECS
}

fn spec(key: &str) -> &'static KeySpec {
    KEY_SPECS
        .iter()
        .find(|spec| spec.scheme == key)
        .unwrap_or_else(|| panic!("no key spec for {key}"))
}

fn default_integer(key: &str) -> i32 {
    match spec(key).default {
        DefaultValue::Integer(value) => value as i32,
        other => panic!("{key} has no integer default: {other:?}"),
    }
}

fn default_number(key: &str) -> f64 {
    match spec(key).default {
        DefaultValue::Integer(value) => value as f64,
        DefaultValue::Number(value) => value,
        other => panic!("{key} has no number default: {other:?}"),
    }
}

fn default_text(key: &str) -> Option<String> {
    match spec(key).default {
        DefaultValue::Unset => None,
        other => panic!("{key} has no textual default: {other:?}"),
    }
}

fn default_anchor(key: &str) -> CardAnchor {
    match spec(key).default {
        DefaultValue::Symbol(value) => CardAnchor::parse(value)
            .unwrap_or_else(|| panic!("{key} names an unknown anchor: {value}")),
        other => panic!("{key} has no symbolic default: {other:?}"),
    }
}

/// Every key the settings vocabulary reads, in the order the checker knows
/// them.  The starter dump and both decoders cover exactly this set; tests keep
/// the copies from drifting apart.
pub fn config_keys() -> Vec<&'static str> {
    KEY_SPECS.iter().map(|spec| spec.scheme).collect()
}

/// Whether a `#:web-search` base is one the launcher can open.
pub fn valid_search_base(base: &str) -> bool {
    base.starts_with("https://") || base.starts_with("http://")
}

fn kind_of(key: &str) -> Option<Kind> {
    KEY_SPECS
        .iter()
        .find_map(|spec| (spec.scheme == key).then_some(spec.kind))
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

    for spec in KEY_SPECS.iter().filter(|spec| spec.clamp.is_some()) {
        let Some(bound) = spec.clamp else {
            continue;
        };
        let Some(asked) = value_at(alist, spec.scheme).and_then(|value| match value {
            SchemeValue::Integer(value) => Some(*value),
            SchemeValue::Number(value) if value.is_finite() => Some(*value as i64),
            _ => None,
        }) else {
            continue;
        };
        let drawn = (bound.draw)(integer(alist, spec.scheme, bound.low as i32));

        if i64::from(drawn) != asked {
            findings.push(format!(
                "warning: #:{} {asked} is outside {}..{}; it is drawn as {drawn}",
                spec.scheme, bound.low, bound.high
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

    for spec in KEY_SPECS.iter().filter(|spec| spec.unit) {
        let Some(value) = value_at(alist, spec.scheme) else {
            continue;
        };
        let value = match value {
            SchemeValue::Integer(value) => *value as f64,
            SchemeValue::Number(value) => *value,
            _ => continue,
        };

        if !(0.0..=1.0).contains(&value) {
            findings.push(format!(
                "warning: #:{} {value} is outside 0..1; it is treated as {}",
                spec.scheme,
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
            "warning: #:default-mode \"{mode}\" is not one of {}; the launcher opens in {}",
            crate::launcherkeys::MODES.join(", "),
            crate::launcherkeys::DEFAULT_MODE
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
    use super::{
        Appearance, Behaviour, CardAnchor, DefaultValue, Field, KEY_SPECS, Kind, LauncherKeys,
        LauncherSettings, LauncherStyle, SchemeValue, diagnose, set_anchor, set_integer,
        set_number, set_prefixes, set_text,
    };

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
    fn settings_live_in_the_behaviour_half() {
        let settings = LauncherSettings {
            width: 700,
            height: 500,
            icon_size: 32,
            font_scale: 90,
        };
        let style = LauncherStyle::default_style().with_settings(settings);

        assert_eq!(style.behaviour.settings, settings);
        assert_eq!(style.appearance, Appearance::default());
    }

    #[test]
    fn an_empty_settings_file_is_the_launcher_default() {
        let style = LauncherStyle::from_alist(&[]);

        assert_eq!(style, LauncherStyle::default_style());
        assert_eq!(style.appearance.opacity, 1.0);
        assert_eq!(style.behaviour.settings, LauncherSettings::default());
        assert_eq!(style.behaviour.settings.width, 660);
        assert_eq!(style.behaviour.anchor, CardAnchor::Top);
        assert_eq!(style.behaviour.margin, 120);
        assert_eq!(style.behaviour.result_limit, 40);
        assert_eq!(style.behaviour.app_limit, 600);
        assert_eq!(style.behaviour.prefixes, None);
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

        assert_eq!(style.behaviour.settings.width, 700);
        assert_eq!(style.behaviour.settings.height, 500);
        assert_eq!(style.behaviour.settings.icon_size, 32);
        assert_eq!(style.behaviour.settings.font_scale, 90);
        assert_eq!(style.appearance.foreground.as_deref(), Some("#ffffff"));
        assert_eq!(style.appearance.background.as_deref(), Some("#101010"));
        assert_eq!(style.appearance.accent.as_deref(), Some("#7aa2f7"));
        assert_eq!(style.appearance.border_color.as_deref(), Some("#303030"));
        assert_eq!(style.appearance.radius, 16);
        assert_eq!(style.appearance.opacity, 0.94);
        assert_eq!(style.appearance.blur, 8);
        assert_eq!(style.appearance.shine, 0.2);
        assert_eq!(style.appearance.reflection, 0.1);
        assert_eq!(style.appearance.flare, 0.05);
        assert_eq!(style.appearance.font.as_deref(), Some("Inter"));
        assert_eq!(style.appearance.font_size.as_deref(), Some("11pt"));
        assert_eq!(style.appearance.icon_font.as_deref(), Some("Symbols"));
        assert_eq!(
            style.appearance.css.as_deref(),
            Some(".hittir { color: red; }")
        );
        assert_eq!(style.behaviour.anchor, CardAnchor::Bottom);
        assert_eq!(style.behaviour.margin, 24);
        assert_eq!(style.behaviour.result_limit, 25);
        assert_eq!(style.behaviour.app_limit, 300);
        assert_eq!(
            style.behaviour.web_search.as_deref(),
            Some("https://example.test/?q=")
        );
        assert_eq!(style.behaviour.terminal.as_deref(), Some("foot"));
        assert_eq!(
            style.behaviour.prefixes,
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

        assert_eq!(style.appearance.font, None);
        assert_eq!(style.appearance.font_size, None);
        assert_eq!(style.appearance.background, None);
        assert_eq!(style.behaviour.prefixes, None);
    }

    #[test]
    fn an_empty_prefix_list_is_a_map_that_changes_nothing() {
        let style =
            LauncherStyle::from_alist(&alist(vec![("prefixes", SchemeValue::List(Vec::new()))]));

        assert_eq!(style.behaviour.prefixes, Some(Vec::new()));
    }

    #[test]
    fn the_generated_sheet_names_the_card_and_its_palette() {
        let style = LauncherStyle {
            appearance: Appearance {
                background: Some("#101010".to_owned()),
                accent: Some("#7aa2f7".to_owned()),
                radius: 20,
                opacity: 0.9,
                ..Appearance::default()
            },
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

        assert_eq!(style.behaviour.web_search, None);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("default search"));

        // A base the launcher can open is kept.
        let entries = alist(vec![("web-search", text("https://example.test/?q="))]);

        assert_eq!(
            LauncherStyle::from_alist(&entries)
                .behaviour
                .web_search
                .as_deref(),
            Some("https://example.test/?q=")
        );
        assert!(diagnose(&entries).is_empty());
    }

    #[test]
    fn the_scheme_module_carries_no_defaults() {
        let source = include_str!("../scheme/hittir/config.scm");

        assert!(!source.contains("(define %defaults"));
        assert!(!source.contains("(define %known"));
    }

    #[test]
    fn the_table_default_mode_is_the_key_map_default() {
        let spec = KEY_SPECS
            .iter()
            .find(|spec| spec.scheme == "default-mode")
            .expect("the key map default is in the table");

        let keys = LauncherKeys::default();

        match spec.default {
            DefaultValue::Symbol(mode) => assert_eq!(
                mode,
                keys.default_mode(),
                "the table and the key map must agree on the default mode"
            ),
            other => panic!("default-mode has no symbolic default: {other:?}"),
        }
    }

    #[test]
    fn the_key_table_covers_every_style_field() {
        // Exhaustive destructuring: adding a field to the style without naming
        // it here is a compile error, and the field check below is what makes
        // the table grow with it.
        let LauncherStyle {
            appearance:
                Appearance {
                    foreground: _,
                    background: _,
                    accent: _,
                    border_color: _,
                    radius: _,
                    opacity: _,
                    blur: _,
                    shine: _,
                    reflection: _,
                    flare: _,
                    font: _,
                    font_size: _,
                    icon_font: _,
                    css: _,
                },
            behaviour:
                Behaviour {
                    settings:
                        LauncherSettings {
                            width: _,
                            height: _,
                            icon_size: _,
                            font_scale: _,
                        },
                    anchor: _,
                    margin: _,
                    result_limit: _,
                    app_limit: _,
                    web_search: _,
                    terminal: _,
                    prefixes: _,
                },
        } = LauncherStyle::default_style();

        for field in [
            Field::Width,
            Field::Height,
            Field::IconSize,
            Field::FontScale,
            Field::Foreground,
            Field::Background,
            Field::Accent,
            Field::BorderColor,
            Field::Radius,
            Field::Opacity,
            Field::Blur,
            Field::Shine,
            Field::Reflection,
            Field::Flare,
            Field::Font,
            Field::FontSize,
            Field::IconFont,
            Field::Css,
            Field::Anchor,
            Field::Margin,
            Field::ResultLimit,
            Field::AppLimit,
            Field::WebSearch,
            Field::Terminal,
            Field::Prefixes,
        ] {
            assert!(
                KEY_SPECS.iter().any(|spec| spec.field == Some(field)),
                "{field:?} has no key in the table"
            );
        }
    }

    #[test]
    fn the_key_table_names_each_key_once() {
        let mut schemes: Vec<_> = KEY_SPECS.iter().map(|spec| spec.scheme).collect();
        let scheme_count = schemes.len();

        schemes.sort_unstable();
        schemes.dedup();
        assert_eq!(schemes.len(), scheme_count);

        let mut snapshots: Vec<_> = KEY_SPECS.iter().filter_map(|spec| spec.snapshot).collect();
        let snapshot_count = snapshots.len();

        snapshots.sort_unstable();
        snapshots.dedup();
        assert_eq!(snapshots.len(), snapshot_count);

        let mut fields: Vec<_> = KEY_SPECS.iter().filter_map(|spec| spec.field).collect();
        let field_count = fields.len();

        fields.sort_unstable();
        fields.dedup();
        assert_eq!(fields.len(), field_count);
    }

    fn expected_style(spec: &super::KeySpec, value: SchemeValue) -> LauncherStyle {
        let mut style = LauncherStyle::default_style();
        let field = spec.field.expect("a non-mode key has a field");

        match spec.kind {
            Kind::Integer => set_integer(
                &mut style,
                field,
                super::scheme_integer(&value).expect("the fixture is an integer"),
            ),
            Kind::Number => set_number(
                &mut style,
                field,
                super::scheme_number(&value).expect("the fixture is a number"),
            ),
            Kind::Text => set_text(&mut style, field, super::scheme_text(&value)),
            Kind::Anchor => set_anchor(
                &mut style,
                field,
                super::scheme_text(&value)
                    .and_then(|anchor| CardAnchor::parse(&anchor))
                    .expect("the fixture is an anchor"),
            ),
            Kind::Prefixes => set_prefixes(
                &mut style,
                field,
                super::scheme_prefixes(&value).expect("the fixture is a prefix map"),
            ),
            Kind::Mode => panic!("#:{} is not a style key", spec.scheme),
        }

        style
    }

    #[test]
    fn every_table_key_reaches_from_alist() {
        let mut tested = 0;

        for (index, spec) in KEY_SPECS.iter().enumerate() {
            if spec.kind == Kind::Mode {
                // `default-mode` is read by the key map, not by the style.
                assert_eq!(spec.scheme, "default-mode");
                continue;
            }

            let value = match spec.kind {
                Kind::Integer => SchemeValue::Integer(4_000 + index as i64),
                Kind::Number => SchemeValue::Number(0.25 + index as f64 / 100.0),
                Kind::Text => SchemeValue::Text(format!("https://example.test/{}", spec.scheme)),
                Kind::Anchor => SchemeValue::Symbol("bottom".to_owned()),
                Kind::Prefixes => SchemeValue::Alist(vec![(
                    "window".to_owned(),
                    SchemeValue::Text("~".to_owned()),
                )]),
                Kind::Mode => unreachable!(),
            };
            let style = LauncherStyle::from_alist(&[(spec.scheme.to_owned(), value.clone())]);

            assert_eq!(
                style,
                expected_style(spec, value),
                "#:{} did not reach its own field through from_alist",
                spec.scheme
            );
            tested += 1;
        }

        assert_eq!(tested, KEY_SPECS.len() - 1);
    }
}
