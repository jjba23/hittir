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

/// The palette and material a host gives the launcher card.
#[derive(Debug, Clone, PartialEq, Default)]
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
    pub settings: LauncherSettings,
}

impl LauncherStyle {
    pub fn with_settings(mut self, settings: LauncherSettings) -> Self {
        self.settings = settings;

        self
    }

    /// The launcher's own defaults, which differ from
    /// [`LauncherStyle::default`] in one way that matters: an omitted opacity is
    /// an opaque card, not an invisible one.
    pub fn default_style() -> Self {
        Self {
            opacity: 1.0,
            ..Self::default()
        }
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

#[cfg(test)]
mod tests {
    use super::{LauncherSettings, LauncherStyle, SchemeValue};

    fn alist(entries: Vec<(&str, SchemeValue)>) -> Vec<(String, SchemeValue)> {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()
    }

    #[test]
    fn an_empty_settings_file_is_the_launcher_default() {
        let style = LauncherStyle::from_alist(&[]);

        assert_eq!(style, LauncherStyle::default_style());
        assert_eq!(style.opacity, 1.0);
        assert_eq!(style.settings, LauncherSettings::default());
        assert_eq!(style.settings.width, 660);
    }

    #[test]
    fn every_key_is_read_and_an_unknown_one_is_ignored() {
        let style = LauncherStyle::from_alist(&alist(vec![
            ("width", SchemeValue::Integer(700)),
            ("height", SchemeValue::Integer(500)),
            ("icon-size", SchemeValue::Integer(32)),
            ("font-scale", SchemeValue::Integer(90)),
            ("foreground", SchemeValue::Text("#ffffff".to_owned())),
            ("background", SchemeValue::Text("#101010".to_owned())),
            ("accent", SchemeValue::Text("#7aa2f7".to_owned())),
            ("border-color", SchemeValue::Text("#303030".to_owned())),
            ("radius", SchemeValue::Integer(16)),
            ("opacity", SchemeValue::Number(0.94)),
            ("blur", SchemeValue::Integer(8)),
            ("shine", SchemeValue::Number(0.2)),
            ("reflection", SchemeValue::Number(0.1)),
            ("flare", SchemeValue::Number(0.05)),
            ("font", SchemeValue::Text("Inter".to_owned())),
            ("font-size", SchemeValue::Text("11pt".to_owned())),
            ("icon-font", SchemeValue::Text("Symbols".to_owned())),
            (
                "css",
                SchemeValue::Text(".hittir { color: red; }".to_owned()),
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
    }

    #[test]
    fn false_is_unset_and_an_empty_string_is_unset_too() {
        let style = LauncherStyle::from_alist(&alist(vec![
            ("font", SchemeValue::Bool(false)),
            ("font-size", SchemeValue::Text(String::new())),
            ("background", SchemeValue::Other),
        ]));

        assert_eq!(style.font, None);
        assert_eq!(style.font_size, None);
        assert_eq!(style.background, None);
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
}
