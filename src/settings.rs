// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's own settings: a Scheme file read by this program.
//!
//! A launcher that is started by a shell can be handed a snapshot
//! ([`crate::document`]); a launcher that is started by the session, or with no
//! shell at all, reads its own Scheme.  This module is that second path, and it
//! needs no other program: libguile evaluates `$XDG_CONFIG_HOME/hittir/settings.scm`
//! (or `--config PATH`), `(hittir config)` builds the alist, and
//! [`LauncherStyle::from_alist`] turns it into the type the card paints with.
//!
//! A missing settings file is not an error: the launcher draws its defaults.  A
//! file that raises is reported and the launcher keeps what it has, exactly as a
//! rejected snapshot does.

use std::path::{Path, PathBuf};

use crate::document::LauncherDocument;
use crate::guile::{Guile, GuileError, scheme_string_literal};
use crate::style::{self, LauncherStyle, SchemeValue};

/// The settings file a launcher reads when no path is given.
pub fn default_config_path() -> PathBuf {
    config_directory().join("hittir/settings.scm")
}

/// `$XDG_CONFIG_HOME`, or `~/.config` when it is unset.
pub fn config_directory() -> PathBuf {
    if let Some(directory) = std::env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(directory);
    }

    if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(home).join(".config");
    }

    PathBuf::from(".")
}

/// The directories `(hittir config)` may live in, most specific first.
///
/// Only paths the user or the installer chose: a packaged launcher must not
/// load whatever happens to sit beside the caller.
pub fn scheme_paths() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Some(directory) = std::env::var_os("HITTIR_SCHEME_DIR").filter(|value| !value.is_empty())
    {
        candidates.push(PathBuf::from(directory));
    }

    if let Ok(executable) = std::env::current_exe()
        && let Some(bin) = executable.parent()
        && let Some(prefix) = bin.parent()
    {
        candidates.push(prefix.join("share/guile/site/3.0"));
    }

    // A development build finds the checkout's own Scheme, which is where the
    // language is written; a packaged build never has this path.
    #[cfg(debug_assertions)]
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scheme"));

    candidates.push(PathBuf::from("/usr/share/guile/site/3.0"));

    let mut paths = Vec::new();

    for candidate in candidates {
        let directory = std::fs::canonicalize(&candidate).unwrap_or(candidate);

        if directory.is_dir() && !paths.contains(&directory) {
            paths.push(directory);
        }
    }

    paths
}

/// A Guile runtime with the launcher's configuration language on its load path.
pub struct Settings {
    guile: Guile,
}

impl Settings {
    pub fn open() -> Result<Self, String> {
        let guile = Guile::init(&scheme_paths()).map_err(|error| describe("start", error))?;

        Ok(Self { guile })
    }

    /// Read `config` and return the card it describes, ready to draw, with the
    /// findings the file produced.
    pub fn read(&self, config: &Path) -> Result<LoadedConfig, String> {
        if !config.is_file() {
            return Err(format!("no settings file at {}", config.display()));
        }

        self.guile
            .load(config)
            .map_err(|error| describe(&format!("read {}", config.display()), error))?;

        let alist = self.style_alist()?;

        // Two kinds of finding, in the order they were met: what the Scheme
        // language refused (an unknown key, a missing value, a file that could
        // not be included) and what the Rust side had to clamp or ignore.
        let mut diagnostics = self.guile.diagnostics();

        diagnostics.extend(style::diagnose(&alist));

        Ok(LoadedConfig {
            document: document_for(LauncherStyle::from_alist(&alist)),
            diagnostics,
        })
    }

    /// The style alist the file last read built, before it is turned into a
    /// card.  Exposed so a host -- or a test -- can see exactly which keys the
    /// settings language produced.
    pub fn style_alist(&self) -> Result<Vec<(String, SchemeValue)>, String> {
        self.guile
            .style()
            .map_err(|error| describe("read the style", error))
    }

    /// The mode the configuration last read opens in, when it chose one.
    pub fn default_mode(&self) -> Option<String> {
        self.guile.default_mode().ok().flatten()
    }
}

/// One settings file, read: the card it describes and what was wrong with it.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedConfig {
    pub document: LauncherDocument,
    /// Lines a person can act on, oldest first.  Empty for a clean file.
    pub diagnostics: Vec<String>,
}

/// The card a configuration-less program draws: the launcher's own defaults,
/// with the stylesheet this crate can produce for them.
pub fn default_document() -> LauncherDocument {
    document_for(LauncherStyle::default_style())
}

/// A complete settings file that describes the defaults.
///
/// `hittir --dump-default-config` prints this, which is how a user starts a
/// file with every key in front of them instead of copying a key list out of
/// the manual.  It is a real settings file: reading it back yields
/// [`LauncherStyle::default_style`].
pub fn default_config_source() -> String {
    let style = LauncherStyle::default_style();
    let text = |value: &Option<String>| match value {
        Some(value) => scheme_string_literal(value),
        None => "#f".to_owned(),
    };

    format!(
        "\
;; hittir settings -- the launcher's own configuration.
;;
;; This file describes the card hittir draws when it is told nothing.  Every
;; key is optional; a key you remove goes back to the default written here.
;; `hittir --check-config' reads the file and reports what it cannot use, and
;; `hittir --print-style' prints the values it resolved.
;;
;; A palette is one word for the four colours: put `#:palette 'nord' beside the
;; keys below, or compose one by hand with `(hittir-palette 'nord)'.  The names
;; are: nord, gruvbox-dark, catppuccin-mocha, tokyo-night, rose-pine, dracula,
;; solarized-dark and solarized-light.
;;
;; A fragment of another file is `(hittir-include \"fragment.scm\")', resolved
;; against this file's directory.  Calls to `hittir!' compose, so a fragment may
;; set one key without undoing the rest.

(use-modules (hittir config))

(hittir!
 #:width {width}
 #:height {height}
 #:icon-size {icon_size}
 #:font-scale {font_scale}
 #:default-mode '{default_mode}
 #:foreground {foreground}
 #:background {background}
 #:accent {accent}
 #:border-color {border_color}
 #:radius {radius}
 #:opacity {opacity}
 #:blur {blur}
 #:shine {shine}
 #:reflection {reflection}
 #:flare {flare}
 #:font {font}
 #:font-size {font_size}
 #:icon-font {icon_font}
 #:css {css}
 #:anchor '{anchor}
 #:margin {margin}
 #:result-limit {result_limit}
 #:app-limit {app_limit}
 #:web-search {web_search}
 #:terminal {terminal}
 ;; A prefix map names only the modes it changes; `\"\"' disables one.
 #:prefixes {prefixes})
",
        width = style.settings.width,
        height = style.settings.height,
        icon_size = style.settings.icon_size,
        font_scale = style.settings.font_scale,
        default_mode = "app",
        foreground = text(&style.foreground),
        background = text(&style.background),
        accent = text(&style.accent),
        border_color = text(&style.border_color),
        radius = style.radius,
        opacity = style.opacity,
        blur = style.blur,
        shine = style.shine,
        reflection = style.reflection,
        flare = style.flare,
        font = text(&style.font),
        font_size = text(&style.font_size),
        icon_font = text(&style.icon_font),
        css = text(&style.css),
        anchor = style.anchor.name(),
        margin = style.margin,
        result_limit = style.result_limit,
        app_limit = style.app_limit,
        web_search = text(&style.web_search),
        terminal = text(&style.terminal),
        prefixes = "#f",
    )
}

/// The snapshot shape the rest of the program already knows, built from a
/// style the launcher read itself.
///
/// A settings file that carries a stylesheet is a file that wants its own;
/// otherwise the palette becomes the small sheet [`LauncherStyle::card_css`]
/// can write, because without a shell there is no other program to generate it.
fn document_for(style: LauncherStyle) -> LauncherDocument {
    let host_css = match &style.css {
        Some(css) => css.clone(),
        None => style.card_css(&style::widget_id("launcher")),
    };

    LauncherDocument { style, host_css }
}

fn describe(what: &str, error: GuileError) -> String {
    format!("could not {what}: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_config_path_is_under_the_config_directory() {
        let path = default_config_path();

        assert!(path.ends_with("hittir/settings.scm"));
    }

    #[test]
    fn a_configuration_less_launcher_draws_its_defaults() {
        let document = default_document();

        assert_eq!(document.style, LauncherStyle::default_style());
        assert_eq!(document.style.settings.width, 660);
        assert!(document.host_css.contains("window#hittir-launcher .hittir"));
        // A card is a card: the default radius is the smallest one drawn.
        assert!(document.host_css.contains("border-radius: 16px;"));
    }

    #[test]
    fn a_settings_stylesheet_wins_over_the_generated_one() {
        let style = LauncherStyle {
            css: Some(".hittir { color: red; }".to_owned()),
            ..LauncherStyle::default_style()
        };
        let document = document_for(style);

        assert_eq!(document.host_css, ".hittir { color: red; }");
    }

    #[test]
    fn the_scheme_paths_never_include_the_working_directory() {
        for path in scheme_paths() {
            assert!(path.is_absolute(), "{} is relative", path.display());
        }
    }
}
