// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's own Scheme configuration, read without a shell and without a
//! display: the keys the language names, the defaults it leaves, the way calls
//! compose, palettes, includes, and the findings a broken or careless file
//! produces.
//!
//! Guile is global and thread-affine, so this binary reads every file from one
//! `main` on one thread rather than from libtest's workers.

use std::path::{Path, PathBuf};

use hittir::document::LauncherDocument;
use hittir::settings::{self, LoadedConfig, Settings};
use hittir::style::{CardAnchor, LauncherSettings, LauncherStyle};

fn write(directory: &Path, name: &str, body: &str) -> PathBuf {
    let path = directory.join(name);

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create the settings directory");
    }

    std::fs::write(&path, body).expect("write the settings file");

    path
}

fn loaded(settings: &Settings, path: &Path) -> LoadedConfig {
    settings
        .read(path)
        .unwrap_or_else(|error| panic!("{} is read: {error}", path.display()))
}

fn read(settings: &Settings, path: &Path) -> LauncherDocument {
    loaded(settings, path).document
}

/// The findings of one file, as a reader sees them.
fn findings(settings: &Settings, path: &Path) -> Vec<String> {
    loaded(settings, path).diagnostics
}

fn main() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let guile = Settings::open().expect("Guile starts");

    // A complete configuration, written the way the module documents it: a
    // settings file imports the language, says what the card is, and nothing
    // else is needed.
    let config = write(
        directory.path(),
        "settings.scm",
        r##"
(use-modules (hittir config))

(hittir! #:width 700
       #:height 520
       #:icon-size 32
       #:font-scale 90
       #:default-mode 'web
       #:foreground "#e6e8ef"
       #:background "rgba(18, 20, 26, 0.94)"
       #:accent "#7aa2f7"
       #:border-color "rgba(122, 162, 247, 0.28)"
       #:radius 20
       #:opacity 0.94
       #:blur 8
       #:shine 0.2
       #:reflection 0.1
       #:flare 0.05
       #:font "Inter"
       #:font-size "11pt"
       #:icon-font "Symbols"
       #:anchor 'bottom
       #:margin 48
       #:result-limit 25
       #:app-limit 320
       #:web-search "https://search.example/?q="
       #:terminal "foot"
       #:prefixes '((window . "~") (run . "")))
"##,
    );
    let complete = loaded(&guile, &config);
    let style = &complete.document.style;

    assert_eq!(
        style.behaviour.settings,
        LauncherSettings {
            width: 700,
            height: 520,
            icon_size: 32,
            font_scale: 90,
        }
    );
    assert_eq!(style.appearance.foreground.as_deref(), Some("#e6e8ef"));
    assert_eq!(
        style.appearance.background.as_deref(),
        Some("rgba(18, 20, 26, 0.94)")
    );
    assert_eq!(style.appearance.accent.as_deref(), Some("#7aa2f7"));
    assert_eq!(
        style.appearance.border_color.as_deref(),
        Some("rgba(122, 162, 247, 0.28)")
    );
    assert_eq!(style.appearance.radius, 20);
    assert_eq!(style.appearance.opacity, 0.94);
    assert_eq!(style.appearance.blur, 8);
    assert_eq!(style.appearance.shine, 0.2);
    assert_eq!(style.appearance.reflection, 0.1);
    assert_eq!(style.appearance.flare, 0.05);
    assert_eq!(style.appearance.font.as_deref(), Some("Inter"));
    assert_eq!(style.appearance.font_size.as_deref(), Some("11pt"));
    assert_eq!(style.appearance.icon_font.as_deref(), Some("Symbols"));
    assert_eq!(style.appearance.css, None);
    assert_eq!(style.behaviour.anchor, CardAnchor::Bottom);
    assert_eq!(style.behaviour.margin, 48);
    assert_eq!(style.behaviour.result_limit, 25);
    assert_eq!(style.behaviour.app_limit, 320);
    assert_eq!(
        style.behaviour.web_search.as_deref(),
        Some("https://search.example/?q=")
    );
    assert_eq!(style.behaviour.terminal.as_deref(), Some("foot"));
    assert_eq!(
        style.behaviour.prefixes,
        Some(vec![
            ("window".to_owned(), "~".to_owned()),
            ("run".to_owned(), String::new()),
        ])
    );
    assert_eq!(guile.default_mode().as_deref(), Some("web"));

    // A complete, valid file is a clean one: the checker has nothing to say.
    assert_eq!(complete.diagnostics, Vec::<String>::new());

    // The palette became the stylesheet, because no shell is here to make one.
    assert!(
        complete
            .document
            .host_css
            .contains("window#hittir-launcher .hittir {")
    );
    assert!(
        complete
            .document
            .host_css
            .contains("background-color: rgba(18, 20, 26")
    );
    assert!(complete.document.host_css.contains("border-radius: 20px;"));
    assert!(complete.document.host_css.contains("font-family: Inter;"));
    assert!(
        complete
            .document
            .host_css
            .contains("border-color: #7aa2f7;")
    );

    // A settings file that says nothing yields the defaults, and does so on a
    // reload too: the card of the file before it is forgotten, not inherited.
    let silent = write(
        directory.path(),
        "silent.scm",
        "(use-modules (hittir config))\n",
    );

    assert_eq!(read(&guile, &silent).style, LauncherStyle::default_style());
    assert_eq!(
        read(&guile, &silent).style.behaviour.settings,
        LauncherSettings::default()
    );
    assert_eq!(guile.default_mode(), None);
    assert_eq!(findings(&guile, &silent), Vec::<String>::new());

    // An empty file is a settings file that says nothing, not a broken one.
    let empty = write(directory.path(), "empty.scm", "");

    assert_eq!(read(&guile, &empty).style, LauncherStyle::default_style());

    // Every value is optional and `#f` means unset.
    let partial = write(
        directory.path(),
        "partial.scm",
        r##"
(use-modules (hittir config))
(hittir! #:width 480 #:font #f #:background #f #:opacity 0.5)
"##,
    );
    let document = read(&guile, &partial);

    assert_eq!(document.style.behaviour.settings.width, 480);
    assert_eq!(document.style.behaviour.settings.height, 640);
    assert_eq!(document.style.appearance.font, None);
    assert_eq!(document.style.appearance.background, None);
    assert_eq!(document.style.appearance.opacity, 0.5);

    // Calls compose: a second call sets the keys it names and leaves the rest
    // of the card alone, so a base, a palette and one override read as three
    // lines instead of one long call.
    let composed = write(
        directory.path(),
        "composed.scm",
        r##"
(use-modules (hittir config))
(hittir! #:width 640 #:height 500)
(hittir! #:width 650 #:accent "#abcdef")
"##,
    );
    let document = read(&guile, &composed);

    assert_eq!(document.style.behaviour.settings.width, 650);
    assert_eq!(document.style.behaviour.settings.height, 500);
    assert_eq!(document.style.appearance.accent.as_deref(), Some("#abcdef"));

    // A palette is four colours in one word, and a key beside it wins.
    let palette = write(
        directory.path(),
        "palette.scm",
        r##"
(use-modules (hittir config))
(hittir! #:palette 'nord)
"##,
    );
    let document = read(&guile, &palette);

    assert_eq!(
        document.style.appearance.background.as_deref(),
        Some("rgba(46, 52, 64, 0.96)")
    );
    assert_eq!(document.style.appearance.accent.as_deref(), Some("#88c0d0"));

    let overridden = write(
        directory.path(),
        "overridden.scm",
        r##"
(use-modules (hittir config))
(hittir! #:palette 'nord #:accent "#ffffff")
"##,
    );

    assert_eq!(
        read(&guile, &overridden).style.appearance.accent.as_deref(),
        Some("#ffffff")
    );

    // `hittir-palette` is the same palette as keyword pairs, for a file that
    // composes it by hand.
    let composed_palette = write(
        directory.path(),
        "composed-palette.scm",
        r##"
(use-modules (hittir config))
(apply hittir!
       (append (hittir-palette 'dracula) (list #:radius 22)))
"##,
    );
    let document = read(&guile, &composed_palette);

    assert_eq!(
        document.style.appearance.background.as_deref(),
        Some("rgba(40, 42, 54, 0.96)")
    );
    assert_eq!(document.style.appearance.radius, 22);

    // An unknown palette is reported, not raised: the rest of the file loads.
    let bad_palette = write(
        directory.path(),
        "bad-palette.scm",
        r##"
(use-modules (hittir config))
(hittir! #:width 500 #:palette 'no-such-palette)
"##,
    );
    let document = read(&guile, &bad_palette);

    assert_eq!(document.style.behaviour.settings.width, 500);
    assert_eq!(document.style.appearance.background, None);
    assert!(
        findings(&guile, &bad_palette)
            .iter()
            .any(|line| line.contains("no-such-palette"))
    );

    // An include is resolved against the file that asks for it, and an included
    // file may include another one the same way.
    write(
        directory.path(),
        "fragments/palette.scm",
        r##"
(hittir! #:background "#010203")
(hittir-include "nested.scm")
"##,
    );
    write(
        directory.path(),
        "fragments/nested.scm",
        r##"(hittir! #:terminal "foot")"##,
    );
    let including = write(
        directory.path(),
        "including.scm",
        r##"
(use-modules (hittir config))
(hittir! #:width 500)
(hittir-include "fragments/palette.scm")
(hittir! #:terminal "kitty")
"##,
    );
    let document = read(&guile, &including);

    assert_eq!(document.style.behaviour.settings.width, 500);
    assert_eq!(
        document.style.appearance.background.as_deref(),
        Some("#010203")
    );
    // The include ran between the two calls, and the later call wins.
    assert_eq!(document.style.behaviour.terminal.as_deref(), Some("kitty"));

    // The same fragment may be included twice from two places; only a file
    // that is its own ancestor is a cycle.
    let twice = write(
        directory.path(),
        "twice.scm",
        r##"
(use-modules (hittir config))
(hittir-include "fragments/nested.scm")
(hittir-include "fragments/nested.scm")
"##,
    );

    assert_eq!(
        read(&guile, &twice).style.behaviour.terminal.as_deref(),
        Some("foot")
    );

    // A file that is its own include, directly or through another file, is a
    // cycle the reader refuses instead of a loop it enters.
    write(
        directory.path(),
        "cycle-a.scm",
        r##"(hittir-include "cycle-b.scm")"##,
    );
    write(
        directory.path(),
        "cycle-b.scm",
        r##"(hittir-include "cycle-a.scm")"##,
    );
    let cycle = write(
        directory.path(),
        "cycle.scm",
        r##"
(use-modules (hittir config))
(hittir-include "cycle-a.scm")
"##,
    );

    assert!(guile.read(&cycle).is_err());

    let missing_include = write(
        directory.path(),
        "missing-include.scm",
        r##"
(use-modules (hittir config))
(hittir-include "not-there.scm")
"##,
    );

    assert!(guile.read(&missing_include).is_err());

    // A key the language does not know is ignored, and the checker names it: a
    // newer settings file loads on an older program, and a typo stops being
    // silent.
    let extended = write(
        directory.path(),
        "extended.scm",
        r##"
(use-modules (hittir config))
(hittir! #:radius 18 #:future-material 'holographic)
"##,
    );
    let document = read(&guile, &extended);
    let reported = findings(&guile, &extended);

    assert_eq!(document.style.appearance.radius, 18);
    assert_eq!(document.style.appearance.opacity, 1.0);
    assert!(
        reported.iter().any(|line| line.contains("future-material")),
        "{reported:?}"
    );

    // A value of the wrong type is reported and the default stands, rather than
    // painting a card with a silently made-up value.
    let wrong_types = write(
        directory.path(),
        "wrong-types.scm",
        r##"
(use-modules (hittir config))
(hittir! #:width "wide" #:opacity "half")
"##,
    );
    let document = read(&guile, &wrong_types);
    let reported = findings(&guile, &wrong_types);

    assert_eq!(document.style.behaviour.settings.width, 660);
    assert_eq!(document.style.appearance.opacity, 1.0);
    assert_eq!(reported.len(), 2, "{reported:?}");
    assert!(reported.iter().any(|line| line.contains("#:width")));
    assert!(reported.iter().any(|line| line.contains("#:opacity")));

    // A placement, a mode and a search base that do not exist are reported and
    // fall back; a prefix map is checked against the modes this launcher has.
    let bad_values = write(
        directory.path(),
        "bad-values.scm",
        r##"
(use-modules (hittir config))
(hittir! #:anchor 'sideways
         #:default-mode 'telepathy
         #:web-search "example.com/?q="
         #:prefixes '((window . "~") (file . "~") (telepathy . "!")))
"##,
    );
    let document = read(&guile, &bad_values);
    let reported = findings(&guile, &bad_values);

    assert_eq!(document.style.behaviour.anchor, CardAnchor::Top);
    assert!(
        reported.iter().any(|line| line.contains("sideways")),
        "{reported:?}"
    );
    assert!(reported.iter().any(|line| line.contains("telepathy")));
    assert!(reported.iter().any(|line| line.contains("web-search")));
    assert!(
        reported.iter().any(|line| line.contains("window wins")),
        "{reported:?}"
    );
    // The unusable base is not only reported: the field is unset, so the
    // launcher actually uses its default search instead of opening the string.
    assert_eq!(document.style.behaviour.web_search, None);

    // An empty prefix list is a map that changes nothing, not an unsupported
    // value: the Guile bridge has to know Scheme's `'()` from a null pointer.
    let empty_prefixes = write(
        directory.path(),
        "empty-prefixes.scm",
        r##"
(use-modules (hittir config))
(hittir! #:prefixes '())
"##,
    );
    let document = read(&guile, &empty_prefixes);

    assert_eq!(document.style.behaviour.prefixes, Some(Vec::new()));
    assert_eq!(findings(&guile, &empty_prefixes), Vec::<String>::new());

    // Both spellings of an alist key cross the bridge, and a prefix value that
    // is not text is reported and dropped instead of failing the whole read.
    let prefix_shapes = write(
        directory.path(),
        "prefix-shapes.scm",
        r##"
(use-modules (hittir config))
(hittir! #:prefixes '(("window" . "~") (file . "/") (run . 5)))
"##,
    );
    let document = read(&guile, &prefix_shapes);
    let reported = findings(&guile, &prefix_shapes);

    assert_eq!(
        document.style.behaviour.prefixes,
        Some(vec![
            ("window".to_owned(), "~".to_owned()),
            ("file".to_owned(), "/".to_owned()),
        ])
    );
    assert!(
        reported
            .iter()
            .any(|line| line.contains("run") && line.contains("not a prefix string")),
        "{reported:?}"
    );

    // A key that is neither a symbol nor a string is skipped, and the walk
    // still advances: an ignored entry must not stall the reader.
    let mixed_keys = write(
        directory.path(),
        "mixed-keys.scm",
        r##"
(use-modules (hittir config))
(hittir! #:prefixes '((window . "~") (5 . "!")))
"##,
    );
    let document = read(&guile, &mixed_keys);

    assert_eq!(
        document.style.behaviour.prefixes,
        Some(vec![("window".to_owned(), "~".to_owned())])
    );

    // A positional argument is reported and skipped, and an unknown procedure
    // is the error it always was.
    let stray = write(
        directory.path(),
        "stray.scm",
        r##"
(use-modules (hittir config))
(hittir! #:width 500 42)
"##,
    );
    let document = read(&guile, &stray);

    assert_eq!(document.style.behaviour.settings.width, 500);
    assert!(
        findings(&guile, &stray)
            .iter()
            .any(|line| line.contains("42"))
    );

    let unknown_procedure = write(
        directory.path(),
        "unknown-procedure.scm",
        "(use-modules (hittir config)) (this-does-not-exist)",
    );

    assert!(guile.read(&unknown_procedure).is_err());

    // A file that raises is an error the caller can report, not a panic.
    let broken = write(
        directory.path(),
        "broken.scm",
        "(use-modules (hittir config)) (hittir! #:width",
    );

    assert!(guile.read(&broken).is_err());

    // A missing file is an error the caller can report; the program decides to
    // draw its defaults instead.
    assert!(guile.read(&directory.path().join("absent.scm")).is_err());

    // The generated starter file is a real settings file: it reads back as the
    // defaults, with nothing for the checker to report.
    let dumped = write(
        directory.path(),
        "dumped.scm",
        &settings::default_config_source(),
    );
    let document = loaded(&guile, &dumped);

    assert_eq!(document.document.style, LauncherStyle::default_style());
    assert_eq!(document.diagnostics, Vec::<String>::new());

    // Three inventories have to agree: the keys the checker reads, the keys the
    // Scheme file produces, and the keys the starter file documents.  A key
    // added to one and forgotten in another fails here.
    let mut produced: Vec<String> = guile
        .style_alist()
        .expect("the loaded style is an alist")
        .into_iter()
        .map(|(key, _)| key)
        .collect();
    let source = settings::default_config_source();
    let mut expected: Vec<String> = hittir::style::config_keys()
        .into_iter()
        .map(str::to_owned)
        .collect();

    produced.sort_unstable();
    expected.sort_unstable();
    assert_eq!(produced, expected);

    for key in &expected {
        assert!(
            source.contains(&format!("#:{key}")),
            "the starter file documents #:{key}"
        );
    }

    // The language carries no defaults of its own: a file that names nothing
    // produces an empty alist, and the Rust key table fills every field.
    let defaults = write(
        directory.path(),
        "defaults.scm",
        r##"
(use-modules (hittir config))
(hittir!)

(unless (null? (hittir-style->alist))
  (error "the module must not carry defaults" (hittir-style->alist)))

;; The mode the launcher opens in is read by its own accessor, because the
;; launcher's document type has no field for it.  An empty file names none, so
;; the Rust key map's default stands.
(unless (eq? (hittir-default-mode) #f)
  (error "default mode" (hittir-default-mode)))

;; A clean file reports no findings.
(unless (null? (hittir-diagnostics))
  (error "unexpected findings" (hittir-diagnostics)))
"##,
    );

    assert_eq!(
        read(&guile, &defaults).style,
        LauncherStyle::default_style()
    );

    println!("hittir config: ok");
}
