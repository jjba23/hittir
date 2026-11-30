// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher split out of [whelk](https://github.com/jjba23/whelk).
//!
//! The project owns the launcher overlay, its modes and key map, application,
//! command, SSH, window, file and menu data, fuzzy ranking, the calculator and
//! the card geometry.  A host supplies clipboard history, the focused
//! application's menus, a stylesheet and its theme; without those the launcher
//! still starts and shows its own empty states.
//!
//! The `hittir` program in `src/main.rs` is that host: it reads the snapshot
//! through [`document`], or its own Scheme settings through [`settings`] and
//! [`guile`], takes clipboard history from [`cliphist`] -- `cliphist` and
//! `wl-clipboard`, with no shell in between -- and runs the programs its
//! actions name through [`actions`].  There is no control bus: the shell that
//! used to answer one is gone, and nothing here talks to a socket.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod actions;
pub mod calc;
pub mod cliphist;
pub mod command;
pub mod document;
pub mod filesearch;
pub mod format;
pub mod fuzzy;
pub mod guile;
pub mod host;
pub mod json;
pub mod launcher;
pub mod launcherdata;
pub mod launcherkeys;
pub mod launcherpanel;
mod panelconfig;
pub mod power;
pub mod settings;
pub mod sources;
pub mod style;

pub use cliphist::Cliphist;
pub use document::{DocumentError, LauncherDocument};
pub use host::{ClipboardPort, ClipboardRow, ClipboardStatus, LauncherHost, MenuRow, MenuSnapshot};
pub use launcherpanel::Launcher;
pub use style::{Appearance, Behaviour, LauncherSettings, LauncherStyle, SchemeValue};

/// The version of this crate, for a host's about page.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
