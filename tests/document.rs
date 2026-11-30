// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! Reading the shell's launcher snapshot: the wire names it uses, the defaults
//! an absent field falls back to, and the versions this program refuses.

use hittir::document::{decode, read};
use hittir::style::{Appearance, Behaviour, LauncherSettings, LauncherStyle};

/// The document the shell published for its launcher, verbatim.
const DOCUMENTED: &str = r##"{
  "version": 1, "generation": 4, "whelk": "0.59.0", "config": "settings.scm",
  "style": {
    "foreground": null, "background": "#181b22", "accent": null,
    "border_color": null, "radius": 12, "opacity": 0.94, "blur": 0,
    "shine": 0, "reflection": 0, "flare": 0,
    "font": null, "font_size": null, "icon_font": null, "css": null,
    "settings": {"width": 660, "height": 640, "icon_size": 24, "font_scale": 100}
  },
  "host_css": "window#whelk-hittir-main .hittir { background: #181b22; }"
}"##;

#[test]
fn the_documented_snapshot_decodes_into_a_launcher_style() {
    let document = decode(DOCUMENTED).expect("the documented snapshot decodes");
    let expected = LauncherStyle {
        appearance: Appearance {
            foreground: None,
            background: Some("#181b22".to_owned()),
            accent: None,
            border_color: None,
            radius: 12,
            opacity: 0.94,
            blur: 0,
            shine: 0.0,
            reflection: 0.0,
            flare: 0.0,
            font: None,
            font_size: None,
            icon_font: None,
            css: None,
        },
        behaviour: Behaviour {
            settings: LauncherSettings {
                width: 660,
                height: 640,
                icon_size: 24,
                font_scale: 100,
            },
            ..Behaviour::default()
        },
    };

    assert_eq!(document.style, expected);
    assert_eq!(
        document.host_css,
        "window#whelk-hittir-main .hittir { background: #181b22; }"
    );
}

#[test]
fn every_optional_field_is_read_from_its_wire_name() {
    // Every key set, because the interesting failure is a field read from a name
    // the shell does not write: it decodes as absent and nobody notices.
    let text = r##"{
      "version": 1,
      "style": {
        "foreground": "#e6e8ee", "background": "#181b22", "accent": "#7aa2f7",
        "border_color": "#2a2f3a", "radius": 18, "opacity": 0.88, "blur": 6,
        "shine": 0.4, "reflection": 0.3, "flare": 0.2,
        "font": "Inter 11", "font_size": "1.05em", "icon_font": "Symbols Nerd Font 12",
        "css": ".hittir { color: pink; }",
        "anchor": "bottom", "margin": 24,
        "result_limit": 25, "app_limit": 300,
        "web_search": "https://example.test/?q=", "terminal": "foot",
        "prefixes": {"window": "~", "run": ""},
        "settings": {"width": 720, "height": 700, "icon_size": 32, "font_scale": 115}
      },
      "host_css": "window#whelk-hittir-main .hittir { }"
    }"##;
    let style = decode(text).expect("the snapshot decodes").style;

    assert_eq!(style.appearance.foreground.as_deref(), Some("#e6e8ee"));
    assert_eq!(style.appearance.background.as_deref(), Some("#181b22"));
    assert_eq!(style.appearance.accent.as_deref(), Some("#7aa2f7"));
    assert_eq!(style.appearance.border_color.as_deref(), Some("#2a2f3a"));
    assert_eq!(style.appearance.radius, 18);
    assert_eq!(style.appearance.opacity, 0.88);
    assert_eq!(style.appearance.blur, 6);
    assert_eq!(style.appearance.shine, 0.4);
    assert_eq!(style.appearance.reflection, 0.3);
    assert_eq!(style.appearance.flare, 0.2);
    assert_eq!(style.appearance.font.as_deref(), Some("Inter 11"));
    assert_eq!(style.appearance.font_size.as_deref(), Some("1.05em"));
    assert_eq!(
        style.appearance.icon_font.as_deref(),
        Some("Symbols Nerd Font 12")
    );
    assert_eq!(
        style.appearance.css.as_deref(),
        Some(".hittir { color: pink; }")
    );
    assert_eq!(style.behaviour.anchor, hittir::style::CardAnchor::Bottom);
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
    assert_eq!(
        style.behaviour.settings,
        LauncherSettings {
            width: 720,
            height: 700,
            icon_size: 32,
            font_scale: 115,
        }
    );
}

#[test]
fn an_unknown_version_is_refused_and_named() {
    let error = decode(r#"{"version": 2, "style": {}, "host_css": ""}"#)
        .expect_err("a version this program does not read is refused");

    assert!(error.message.contains("version 2"), "{}", error.message);
    assert!(error.message.contains("version 1"), "{}", error.message);
}

#[test]
fn a_snapshot_without_a_style_still_decodes() {
    let document = decode(r#"{"version": 1}"#).expect("the version is all that is required");

    // An omitted opacity is an opaque card, not an invisible one, and the
    // geometry falls back to the launcher's own defaults.
    assert_eq!(document.style.appearance.opacity, 1.0);
    assert_eq!(document.style.appearance.radius, 0);
    assert_eq!(document.style.appearance.background, None);
    assert_eq!(
        document.style.behaviour.settings,
        LauncherSettings::default()
    );
    assert_eq!(document.host_css, "");
}

#[test]
fn a_style_without_settings_falls_back_to_the_launcher_defaults() {
    let document =
        decode(r#"{"version": 1, "style": {"radius": 20}}"#).expect("the settings are optional");

    assert_eq!(document.style.appearance.radius, 20);
    assert_eq!(
        document.style.behaviour.settings,
        LauncherSettings::default()
    );
}

#[test]
fn keys_this_version_does_not_paint_are_ignored() {
    let text = r#"{
      "version": 1,
      "generation": 9,
      "future": {"nested": [1, 2, 3]},
      "style": {"glass": true, "radius": 4, "settings": {"width": 600, "depth": 3}},
      "host_css": "",
      "another": null
    }"#;
    let document = decode(text).expect("an unknown key is not a reason to refuse the file");

    assert_eq!(document.style.appearance.radius, 4);
    assert_eq!(document.style.behaviour.settings.width, 600);
    // A key inside `settings` that this version does not know keeps the default.
    assert_eq!(
        document.style.behaviour.settings.height,
        LauncherSettings::default().height
    );
}

#[test]
fn a_document_without_a_version_is_refused() {
    let error = decode(r#"{"style": {}, "host_css": ""}"#).expect_err("the version is required");

    assert!(error.message.contains("version"), "{}", error.message);
}

#[test]
fn something_that_is_not_json_is_refused() {
    let error = decode("not a snapshot").expect_err("a broken file is refused");

    assert!(error.message.contains("not JSON"), "{}", error.message);
}

#[test]
fn the_file_is_read_from_disk_and_a_missing_one_is_an_error() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("launcher.json");

    std::fs::write(&path, DOCUMENTED).expect("the snapshot is written");

    let document = read(&path).expect("the snapshot is read");

    assert_eq!(document.style.appearance.radius, 12);

    let error =
        read(&directory.path().join("absent.json")).expect_err("a missing file is an error");

    // The message names the file, because the shell writes it and a user looking
    // at the log has to know which one is missing.
    assert!(error.message.contains("absent.json"), "{}", error.message);
}
