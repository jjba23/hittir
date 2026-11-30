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
use crate::style::{CardAnchor, LauncherSettings, LauncherStyle};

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

/// The palette and material, with a default for every field the snapshot left
/// out.  An unknown key is ignored: the shell may publish a field this version
/// does not paint, and refusing the file over it would break the launcher for a
/// change that is none of its business.
fn decode_style(value: &Json) -> LauncherStyle {
    let fallback = LauncherStyle::default_style();

    LauncherStyle {
        foreground: text(value, "foreground"),
        background: text(value, "background"),
        accent: text(value, "accent"),
        border_color: text(value, "border_color"),
        radius: integer(value, "radius", fallback.radius),
        opacity: number(value, "opacity", fallback.opacity),
        blur: integer(value, "blur", fallback.blur),
        shine: number(value, "shine", fallback.shine),
        reflection: number(value, "reflection", fallback.reflection),
        flare: number(value, "flare", fallback.flare),
        font: text(value, "font"),
        font_size: text(value, "font_size"),
        icon_font: text(value, "icon_font"),
        css: text(value, "css"),
        anchor: value
            .get("anchor")
            .and_then(Json::as_str)
            .and_then(CardAnchor::parse)
            .unwrap_or(fallback.anchor),
        margin: integer(value, "margin", fallback.margin),
        result_limit: integer(value, "result_limit", fallback.result_limit),
        app_limit: integer(value, "app_limit", fallback.app_limit),
        web_search: text(value, "web_search").filter(|base| crate::style::valid_search_base(base)),
        terminal: text(value, "terminal"),
        prefixes: value.get("prefixes").and_then(Json::object).map(|entries| {
            entries
                .iter()
                .filter_map(|(mode, prefix)| {
                    prefix
                        .as_str()
                        .map(|prefix| (mode.clone(), prefix.to_owned()))
                })
                .collect()
        }),
        settings: value
            .get("settings")
            .filter(|settings| settings.object().is_some())
            .map(decode_settings)
            .unwrap_or_default(),
    }
}

fn decode_settings(value: &Json) -> LauncherSettings {
    let fallback = LauncherSettings::default();

    LauncherSettings {
        width: integer(value, "width", fallback.width),
        height: integer(value, "height", fallback.height),
        icon_size: integer(value, "icon_size", fallback.icon_size),
        font_scale: integer(value, "font_scale", fallback.font_scale),
    }
}

fn text(value: &Json, key: &str) -> Option<String> {
    value.get(key).and_then(Json::as_str).map(str::to_owned)
}

fn number(value: &Json, key: &str, fallback: f64) -> f64 {
    value.get(key).and_then(Json::as_f64).unwrap_or(fallback)
}

fn integer(value: &Json, key: &str, fallback: i32) -> i32 {
    value
        .get(key)
        .and_then(Json::as_f64)
        .map(|number| number.round() as i32)
        .unwrap_or(fallback)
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
