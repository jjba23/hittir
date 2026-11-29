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
use crate::guile::{Guile, GuileError};
use crate::style::{self, LauncherStyle};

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

    /// Read `config` and return the card it describes, ready to draw.
    pub fn read(&self, config: &Path) -> Result<LauncherDocument, String> {
        if !config.is_file() {
            return Err(format!("no settings file at {}", config.display()));
        }

        self.guile
            .load(config)
            .map_err(|error| describe(&format!("read {}", config.display()), error))?;

        let alist = self
            .guile
            .style()
            .map_err(|error| describe("read the style", error))?;

        Ok(document_for(LauncherStyle::from_alist(&alist)))
    }

    /// The mode the configuration last read opens in, when it chose one.
    pub fn default_mode(&self) -> Option<String> {
        self.guile.default_mode().ok().flatten()
    }
}

/// The card a configuration-less program draws: the launcher's own defaults,
/// with the stylesheet this crate can produce for them.
pub fn default_document() -> LauncherDocument {
    document_for(LauncherStyle::default_style())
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
