// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The host boundary.
//!
//! The launcher owns its card, search, ranking and actions.  A host supplies
//! the two services the launcher cannot own: clipboard history and the focused
//! application's live menus.  Both are optional; a host without them gets the
//! same named empty states the launcher paints for a service that is absent.
//!
//! The `hittir` program's own host answers the clipboard from
//! [`crate::cliphist`], which delegates to `cliphist` and `wl-clipboard`, and
//! the menus with an empty snapshot: the shell that used to serve them is gone,
//! so menu-item mode opens on its named empty state.  A library host may serve
//! either from wherever it likes.

use std::rc::Rc;

/// One clipboard entry, already reduced to what a row paints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardRow {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub preview: Option<Vec<u8>>,
    pub pinned: bool,
}

/// The clipboard service's state, without leaking its implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardStatus {
    Ready,
    Paused,
    Unavailable,
}

impl ClipboardStatus {
    pub fn text(self) -> &'static str {
        match self {
            Self::Ready => "Clipboard ready",
            Self::Paused => "Clipboard paused",
            Self::Unavailable => "Clipboard unavailable",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Ready => "Copy something and it will appear here",
            Self::Paused => "Resume clipboard capture to see new entries",
            Self::Unavailable => "This host did not install a clipboard service",
        }
    }
}

/// A host's clipboard history.
pub trait ClipboardPort {
    /// Every entry, newest first, as the launcher paints it.
    fn rows(&self) -> Vec<ClipboardRow>;
    fn status(&self) -> ClipboardStatus;
    /// Put the entry `id` back on the clipboard.  The argument names a row, not
    /// text: a row's content is the service's, and a launcher paints a label,
    /// not the whole entry.
    fn copy(&self, id: &str) -> bool;
    /// Restore a removed entry.  A service that keeps no such history answers
    /// `false` and the launcher's clipboard keys do nothing.
    fn restore(&self, id: &str) -> bool;
    fn toggle_pin(&self, id: &str) -> bool;
    fn remove(&self, id: &str) -> bool;
    fn undo_remove(&self) -> bool;

    /// Subscribe to changes.  The returned value is kept alive by the launcher
    /// and dropped to unsubscribe; its concrete type is the host's business.  A
    /// host with no event source -- `cliphist` has none -- returns a value that
    /// does nothing: the launcher reads the rows again every time the overlay
    /// opens.
    fn watch(&self, callback: Rc<dyn Fn()>) -> Box<dyn std::any::Any>;
}

/// One row of the focused application's menu tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuRow {
    pub id: usize,
    pub label: String,
    pub path: String,
    pub accel: Option<String>,
}

/// The focused application's searchable menus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuSnapshot {
    pub app_name: String,
    pub rows: Vec<MenuRow>,
}

/// The host services a launcher overlay needs.
pub trait LauncherHost {
    /// The host's generated skin for this card and window id.
    ///
    /// Only the appearance crosses this boundary: a host styles colours and
    /// type, not the geometry, placement or limits the panel owns.
    fn css(&self, appearance: &crate::style::Appearance, widget_id: &str) -> String;

    /// Clipboard history, or `None` when the host has no service.
    fn clipboard(&self) -> Option<Rc<dyn ClipboardPort>>;

    /// The focused application's current menu snapshot.  The `hittir` program's
    /// own host answers an empty one: the shell that produced it is gone, and
    /// menu-item mode shows its named empty state.
    fn menu(&self) -> MenuSnapshot;

    /// Run the menu row by the id the snapshot assigned.
    fn activate_menu(&self, id: usize);
}
