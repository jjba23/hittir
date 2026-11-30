// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! Reading `launcher.json`.
//!
//! A snapshot is a settings source, not a protocol: a shell that is still
//! installed writes it, and `--settings` reads it the way `--config` reads the
//! Scheme file.  A document this program does not understand is refused rather
//! than guessed at: a newer snapshot that moved a field would otherwise paint a
//! launcher with silently wrong defaults, and the user would have no way to tell
//! that from a bug.
//!
//! Everything below the version is optional.  A snapshot without a `style` is a
//! launcher in its own colours, and a snapshot without `host_css` is one the
//! generator has not styled yet; both are named empty states, not errors.

use std::path::Path;

use crate::json::Json;
use crate::style::{
    CardAnchor, Field, Kind, LauncherStyle, set_anchor, set_integer, set_number, set_prefixes,
    set_text,
};

/// The snapshot version this program reads.  A document that names another one
/// is refused, with the number in the message.
pub const VERSION: f64 = 1.0;

/// One decoded launcher snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct LauncherDocument {
    pub style: LauncherStyle,
    /// The shell's generated stylesheet for this card, kept verbatim: it is the
    /// one thing here this program cannot compute, because the palette, the
    /// blur and the layer rule belong to the shell.
    pub host_css: String,
}

impl Default for LauncherDocument {
    fn default() -> Self {
        Self {
            style: LauncherStyle::default_style(),
            host_css: String::new(),
        }
    }
}

/// Why a snapshot was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentError {
    pub message: String,
}

impl DocumentError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for DocumentError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for DocumentError {}

/// Read and decode the snapshot at `path`.
pub fn read(path: &Path) -> Result<LauncherDocument, DocumentError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        DocumentError::new(format!("{} cannot be read: {error}", path.display()))
    })?;

    decode(&text).map_err(|error| DocumentError::new(format!("{}: {error}", path.display())))
}

/// Decode one snapshot.
pub fn decode(text: &str) -> Result<LauncherDocument, DocumentError> {
    let value = Json::parse(text)
        .map_err(|error| DocumentError::new(format!("the snapshot is not JSON: {error}")))?;

    decode_value(&value)
}

fn decode_value(value: &Json) -> Result<LauncherDocument, DocumentError> {
    let version = value
        .get("version")
        .and_then(Json::as_f64)
        .ok_or_else(|| DocumentError::new("the snapshot has no numeric 'version'".to_owned()))?;

    if version != VERSION {
        return Err(DocumentError::new(format!(
            "the snapshot is version {}, and this hittir reads version {}",
            render_version(version),
            render_version(VERSION)
        )));
    }

    let style = value
        .get("style")
        .filter(|style| style.object().is_some())
        .map(decode_style)
        .unwrap_or_else(LauncherStyle::default_style);

    Ok(LauncherDocument {
        style,
        host_css: value.get_str("host_css").unwrap_or_default().to_owned(),
    })
}

/// The appearance and behaviour, with a default for every field the snapshot
/// left out.  An unknown key is ignored: the shell may publish a field this
/// version does not paint, and refusing the file over it would break the
/// launcher for a change that is none of its business.
///
/// The walk is the key table's: `snapshot` names the wire key, `nested` puts
/// `settings` keys inside their object, and `field` is the Rust field the value
/// lands in.  A key added to the table without a destination is a failed test,
/// not a silently dropped field.
fn decode_style(value: &Json) -> LauncherStyle {
    let mut style = LauncherStyle::default_style();

    for spec in crate::style::key_specs() {
        let (Some(field), Some(wire)) = (spec.field, spec.snapshot) else {
            continue;
        };
        let source = if spec.nested {
            value.get("settings")
        } else {
            Some(value)
        };
        let Some(source) = source.filter(|source| source.object().is_some()) else {
            continue;
        };

        match spec.kind {
            Kind::Integer => {
                if let Some(number) = integer_at(source, wire) {
                    set_integer(&mut style, field, number);
                }
            }
            Kind::Number => {
                if let Some(number) = number_at(source, wire) {
                    set_number(&mut style, field, number);
                }
            }
            Kind::Text => {
                if let Some(text) = text_at(source, wire)
                    && (field != Field::WebSearch || crate::style::valid_search_base(&text))
                {
                    set_text(&mut style, field, Some(text));
                }
            }
            Kind::Anchor => {
                if let Some(anchor) =
                    text_at(source, wire).and_then(|anchor| CardAnchor::parse(&anchor))
                {
                    set_anchor(&mut style, field, anchor);
                }
            }
            Kind::Prefixes => {
                if let Some(entries) = source.get(wire).and_then(Json::object) {
                    set_prefixes(
                        &mut style,
                        field,
                        entries
                            .iter()
                            .filter_map(|(mode, prefix)| {
                                prefix
                                    .as_str()
                                    .map(|prefix| (mode.clone(), prefix.to_owned()))
                            })
                            .collect(),
                    );
                }
            }
            Kind::Mode => {}
        }
    }

    style
}

fn text_at(value: &Json, key: &str) -> Option<String> {
    value.get(key).and_then(Json::as_str).map(str::to_owned)
}

fn number_at(value: &Json, key: &str) -> Option<f64> {
    value.get(key).and_then(Json::as_f64)
}

fn integer_at(value: &Json, key: &str) -> Option<i32> {
    number_at(value, key).map(|number| number.round() as i32)
}

/// `1` rather than `1.0`, so the error names the version the way the shell wrote
/// it.
fn render_version(version: f64) -> String {
    if version.fract() == 0.0 {
        format!("{}", version as i64)
    } else {
        format!("{version}")
    }
}

#[cfg(test)]
mod table_tests {
    use super::decode;
    use crate::style::{CardAnchor, KeySpec, Kind, LauncherStyle, key_specs};

    /// A value for every key that is different from that key's default, so a
    /// decoder that forgets a field cannot pass by leaving the default in
    /// place.
    #[derive(Clone)]
    enum Sentinel {
        Integer(i64),
        Number(f64),
        Text(String),
        Anchor(&'static str),
        Prefixes,
    }

    fn sentinel(index: usize, spec: &KeySpec) -> Sentinel {
        match spec.kind {
            // A distinct value per key catches a decoder that writes the wrong
            // field of the same type, not only one that drops the field.
            Kind::Integer => Sentinel::Integer(4_000 + index as i64),
            Kind::Number => Sentinel::Number(0.25 + index as f64 / 100.0),
            Kind::Text => Sentinel::Text(format!("https://example.test/{}", spec.scheme)),
            Kind::Anchor => Sentinel::Anchor("bottom"),
            Kind::Mode => panic!("#:{} has no snapshot key", spec.scheme),
            Kind::Prefixes => Sentinel::Prefixes,
        }
    }

    fn json(sentinel: &Sentinel) -> String {
        match sentinel {
            Sentinel::Integer(value) => value.to_string(),
            Sentinel::Number(value) => value.to_string(),
            Sentinel::Text(value) => format!("\"{value}\""),
            Sentinel::Anchor(value) => format!("\"{value}\""),
            Sentinel::Prefixes => "{\"window\": \"~\"}".to_owned(),
        }
    }

    fn integer(sentinel: Sentinel) -> i32 {
        match sentinel {
            Sentinel::Integer(value) => i32::try_from(value).expect("the sentinel is an i32"),
            _ => panic!("the fixture's value is not an integer"),
        }
    }

    fn number(sentinel: Sentinel) -> f64 {
        match sentinel {
            Sentinel::Number(value) => value,
            _ => panic!("the fixture's value is not a number"),
        }
    }

    fn text(sentinel: Sentinel) -> Option<String> {
        match sentinel {
            Sentinel::Text(value) => Some(value),
            _ => panic!("the fixture's value is not text"),
        }
    }

    fn expect(spec: &KeySpec, sentinel: Sentinel, style: &mut LauncherStyle) {
        match spec.scheme {
            "width" => style.behaviour.settings.width = integer(sentinel),
            "height" => style.behaviour.settings.height = integer(sentinel),
            "icon-size" => style.behaviour.settings.icon_size = integer(sentinel),
            "font-scale" => style.behaviour.settings.font_scale = integer(sentinel),
            "foreground" => style.appearance.foreground = text(sentinel),
            "background" => style.appearance.background = text(sentinel),
            "accent" => style.appearance.accent = text(sentinel),
            "border-color" => style.appearance.border_color = text(sentinel),
            "radius" => style.appearance.radius = integer(sentinel),
            "opacity" => style.appearance.opacity = number(sentinel),
            "blur" => style.appearance.blur = integer(sentinel),
            "shine" => style.appearance.shine = number(sentinel),
            "reflection" => style.appearance.reflection = number(sentinel),
            "flare" => style.appearance.flare = number(sentinel),
            "font" => style.appearance.font = text(sentinel),
            "font-size" => style.appearance.font_size = text(sentinel),
            "icon-font" => style.appearance.icon_font = text(sentinel),
            "css" => style.appearance.css = text(sentinel),
            "anchor" => {
                let Sentinel::Anchor(value) = sentinel else {
                    panic!("#:anchor is not an anchor in this fixture");
                };
                style.behaviour.anchor = CardAnchor::parse(value).expect("the anchor parses");
            }
            "margin" => style.behaviour.margin = integer(sentinel),
            "result-limit" => style.behaviour.result_limit = integer(sentinel),
            "app-limit" => style.behaviour.app_limit = integer(sentinel),
            "web-search" => style.behaviour.web_search = text(sentinel),
            "terminal" => style.behaviour.terminal = text(sentinel),
            "prefixes" => {
                style.behaviour.prefixes = Some(vec![("window".to_owned(), "~".to_owned())])
            }
            other => panic!("the snapshot guard needs a case for #:{other}"),
        }
    }

    /// Every key the table says a snapshot carries is decoded into the field it
    /// names.  A key added to the struct and the table but forgotten in
    /// `decode_style` leaves the default behind and fails here.
    /// The wire shape, written out rather than derived from the table, so a
    /// typo in a new `snapshot` or `nested` value cannot define both the input
    /// and the expectation of the decode guard.
    #[test]
    fn the_table_wire_names_match_the_snapshot_format() {
        let expected: &[(&str, Option<&str>, bool)] = &[
            ("width", Some("width"), true),
            ("height", Some("height"), true),
            ("icon-size", Some("icon_size"), true),
            ("font-scale", Some("font_scale"), true),
            ("default-mode", None, false),
            ("foreground", Some("foreground"), false),
            ("background", Some("background"), false),
            ("accent", Some("accent"), false),
            ("border-color", Some("border_color"), false),
            ("radius", Some("radius"), false),
            ("opacity", Some("opacity"), false),
            ("blur", Some("blur"), false),
            ("shine", Some("shine"), false),
            ("reflection", Some("reflection"), false),
            ("flare", Some("flare"), false),
            ("font", Some("font"), false),
            ("font-size", Some("font_size"), false),
            ("icon-font", Some("icon_font"), false),
            ("css", Some("css"), false),
            ("anchor", Some("anchor"), false),
            ("margin", Some("margin"), false),
            ("result-limit", Some("result_limit"), false),
            ("app-limit", Some("app_limit"), false),
            ("web-search", Some("web_search"), false),
            ("terminal", Some("terminal"), false),
            ("prefixes", Some("prefixes"), false),
        ];
        let actual: Vec<_> = key_specs()
            .iter()
            .map(|spec| (spec.scheme, spec.snapshot, spec.nested))
            .collect();

        assert_eq!(actual, expected);
    }

    #[test]
    fn every_snapshot_key_changes_the_decoded_style() {
        let mut expected = LauncherStyle::default_style();
        let mut top_level = Vec::new();
        let mut nested = Vec::new();

        for (index, spec) in key_specs().iter().enumerate() {
            let Some(snapshot) = spec.snapshot else {
                // `default-mode` is the only key a snapshot does not carry.
                assert_eq!(spec.scheme, "default-mode");
                continue;
            };
            let sentinel = sentinel(index, spec);
            let field = format!("\"{snapshot}\": {}", json(&sentinel));

            if spec.nested {
                nested.push(field);
            } else {
                top_level.push(field);
            }

            expect(spec, sentinel, &mut expected);
        }

        top_level.push(format!("\"settings\": {{{}}}", nested.join(", ")));

        let text = format!(
            "{{\"version\": 1, \"style\": {{{}}}}}",
            top_level.join(", ")
        );
        let style = decode(&text).expect("the full snapshot decodes").style;

        assert_eq!(style, expected);
        assert_ne!(style, LauncherStyle::default_style());
    }
}
