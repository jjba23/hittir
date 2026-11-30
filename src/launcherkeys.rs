// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's own key map, ported from `util/launcherkeys.c`.
//!
//! hittir does not own the session's keyboard: a compositor binding opens the
//! launcher.  Once it is open, the launcher reads one key of its own -- the
//! prefix that chooses a mode, `@` for windows, `>` for a command, and so on --
//! and that map is hittir's to change.

/// The modes in the order the settings window lists them.
pub const MODES: [&str; 10] = [
    "app",
    "window",
    "run",
    "calc",
    "file",
    "web",
    "ssh",
    "quit",
    "clipboard",
    "menuitem",
];

const DEFAULT_PREFIXES: [&str; 10] = ["", "@", ">", "=", "/", "?", "%", "!", ";", ":"];

/// The mode `hittir` opens in when nothing else names one.
pub const DEFAULT_MODE: &str = "app";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherKeys {
    default_mode: String,
    prefixes: Vec<String>,
}

impl Default for LauncherKeys {
    fn default() -> Self {
        Self::new()
    }
}

impl LauncherKeys {
    /// The built-in map: the prefixes above and `app` as the mode `hittir
    /// --launcher` opens with.
    pub fn new() -> Self {
        Self {
            default_mode: DEFAULT_MODE.to_owned(),
            prefixes: DEFAULT_PREFIXES
                .iter()
                .map(|prefix| (*prefix).to_owned())
                .collect(),
        }
    }

    /// Whether `mode` is one of the launcher's modes.  An unknown mode in the
    /// override file is ignored rather than opening an empty overlay.
    pub fn is_mode(mode: &str) -> bool {
        MODES.contains(&mode)
    }

    pub fn mode_count() -> usize {
        MODES.len()
    }

    pub fn mode_at(index: usize) -> Option<&'static str> {
        MODES.get(index).copied()
    }

    /// Sets the mode `hittir --launcher` opens with; an unknown mode is ignored
    /// and the current one is kept.
    pub fn set_default_mode(&mut self, mode: &str) {
        if Self::is_mode(mode) {
            self.default_mode = mode.to_owned();
        }
    }

    pub fn default_mode(&self) -> &str {
        if self.default_mode.is_empty() {
            DEFAULT_MODE
        } else {
            &self.default_mode
        }
    }

    /// Replaces the prefix map with the entries a settings file named.
    ///
    /// `None` keeps the built-in map.  A map that is present names only the
    /// modes it changes, so an omitted mode keeps its built-in prefix and an
    /// empty string disables one; the mode the launcher opens with is kept.
    pub fn apply_prefixes(&mut self, prefixes: Option<&[(String, String)]>) {
        let default = self.default_mode.clone();

        self.prefixes = DEFAULT_PREFIXES
            .iter()
            .map(|prefix| (*prefix).to_owned())
            .collect();

        if let Some(prefixes) = prefixes {
            for (mode, prefix) in prefixes {
                self.set_prefix(mode, prefix);
            }
        }

        self.default_mode = default;
    }

    /// Replaces the prefix for `mode`; an empty string disables it.  A prefix
    /// may be longer than one character, and the longer match wins.
    pub fn set_prefix(&mut self, mode: &str, prefix: &str) {
        let Some(index) = MODES.iter().position(|candidate| *candidate == mode) else {
            return;
        };

        self.prefixes[index] = prefix.to_owned();
    }

    /// The configured prefix, or the built-in one when this map has none (and
    /// an empty string for an unknown mode).
    pub fn prefix(&self, mode: &str) -> &str {
        let Some(index) = MODES.iter().position(|candidate| *candidate == mode) else {
            return "";
        };

        self.prefixes
            .get(index)
            .map(String::as_str)
            .unwrap_or(DEFAULT_PREFIXES[index])
    }

    /// The footer line for this map.
    ///
    /// A hint that lists `>` for run while the file has moved run to `:` is
    /// worse than no hint at all, so the line is built from the prefixes this
    /// map actually has, and a prefix that is disabled loses its entry.
    pub fn hint(&self) -> String {
        // The mode list has one owner (`MODES`), so a mode added there appears
        // in the footer without a second edit here.  Only the words differ: a
        // footer says "files" where a mode is called `file`.
        let parts: Vec<String> = MODES
            .iter()
            .filter_map(|mode| {
                let prefix = self.prefix(mode);

                (!prefix.is_empty()).then(|| format!("{prefix} {}", mode_label(mode)))
            })
            .collect();

        if parts.is_empty() {
            "Tab completes   ·   Esc closes".to_owned()
        } else {
            format!("{}   ·   Tab completes   ·   Esc closes", parts.join("   "))
        }
    }

    /// The mode a prefix selects, with the text after the prefix.  An empty
    /// prefix is a disabled one: `app` has no key of its own.
    pub fn mode_for_text<'a>(&self, text: &'a str) -> Option<(&'static str, &'a str)> {
        let mut best: Option<(&'static str, usize)> = None;

        for mode in MODES {
            let prefix = self.prefix(mode);

            if prefix.is_empty() {
                continue;
            }

            let length = prefix.len();

            if best.is_some_and(|(_, best_length)| length <= best_length)
                || !text.starts_with(prefix)
            {
                continue;
            }

            best = Some((mode, length));
        }

        best.map(|(mode, length)| (mode, &text[length..]))
    }
}

/// The footer's word for a mode.
fn mode_label(mode: &str) -> &str {
    match mode {
        "file" => "files",
        "window" => "windows",
        "quit" => "close",
        "menuitem" => "menu items",
        other => other,
    }
}
