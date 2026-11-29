// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's own Scheme configuration, read without a shell and without a
//! display: the keys the language names, the defaults it leaves, and the errors
//! a broken file produces.
//!
//! Guile is global and thread-affine, so this binary reads every file from one
//! `main` on one thread rather than from libtest's workers.

use std::path::{Path, PathBuf};

use hittir::document::LauncherDocument;
use hittir::settings::Settings;
use hittir::style::{LauncherSettings, LauncherStyle};

fn write(directory: &Path, name: &str, body: &str) -> PathBuf {
    let path = directory.join(name);

    std::fs::write(&path, body).expect("write the settings file");

    path
}

fn read(settings: &Settings, path: &Path) -> LauncherDocument {
    settings
        .read(path)
        .unwrap_or_else(|error| panic!("{} is read: {error}", path.display()))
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
       #:icon-font "Symbols")
"##,
    );
    let document = read(&guile, &config);
    let style = &document.style;

    assert_eq!(
        style.settings,
        LauncherSettings {
            width: 700,
            height: 520,
            icon_size: 32,
            font_scale: 90,
        }
    );
    assert_eq!(style.foreground.as_deref(), Some("#e6e8ef"));
    assert_eq!(style.background.as_deref(), Some("rgba(18, 20, 26, 0.94)"));
    assert_eq!(style.accent.as_deref(), Some("#7aa2f7"));
    assert_eq!(
        style.border_color.as_deref(),
        Some("rgba(122, 162, 247, 0.28)")
    );
    assert_eq!(style.radius, 20);
    assert_eq!(style.opacity, 0.94);
    assert_eq!(style.blur, 8);
    assert_eq!(style.shine, 0.2);
    assert_eq!(style.reflection, 0.1);
    assert_eq!(style.flare, 0.05);
    assert_eq!(style.font.as_deref(), Some("Inter"));
    assert_eq!(style.font_size.as_deref(), Some("11pt"));
    assert_eq!(style.icon_font.as_deref(), Some("Symbols"));
    assert_eq!(style.css, None);
    assert_eq!(guile.default_mode().as_deref(), Some("web"));

    // The palette became the stylesheet, because no shell is here to make one.
    assert!(
        document
            .host_css
            .contains("window#hittir-launcher .hittir {")
    );
    assert!(
        document
            .host_css
            .contains("background-color: rgba(18, 20, 26")
    );
    assert!(document.host_css.contains("border-radius: 20px;"));
    assert!(document.host_css.contains("font-family: Inter;"));
    assert!(document.host_css.contains("border-color: #7aa2f7;"));

    // A settings file that says nothing yields the defaults, and does so on a
    // reload too: the card of the file before it is forgotten, not inherited.
    let silent = write(
        directory.path(),
        "silent.scm",
        "(use-modules (hittir config))\n",
    );

    assert_eq!(read(&guile, &silent).style, LauncherStyle::default_style());
    assert_eq!(
        read(&guile, &silent).style.settings,
        LauncherSettings::default()
    );
    assert_eq!(guile.default_mode().as_deref(), Some("app"));

    // An empty file is a settings file that says nothing, not a broken one.
    let empty = write(directory.path(), "empty.scm", "");

    assert_eq!(read(&guile, &empty).style, LauncherStyle::default_style());

    // Every value is optional and `#f` means unset.
    let partial = write(
        directory.path(),
        "partial.scm",
        r#"
(use-modules (hittir config))
(hittir! #:width 480 #:font #f #:background #f #:opacity 0.5)
"#,
    );
    let document = read(&guile, &partial);

    assert_eq!(document.style.settings.width, 480);
    assert_eq!(document.style.settings.height, 640);
    assert_eq!(document.style.font, None);
    assert_eq!(document.style.background, None);
    assert_eq!(document.style.opacity, 0.5);

    // A key the language does not know is ignored: a newer settings file loads
    // on an older program instead of raising.
    let extended = write(
        directory.path(),
        "extended.scm",
        r#"
(use-modules (hittir config))
(hittir! #:radius 18 #:future-material 'holographic)
"#,
    );
    let document = read(&guile, &extended);

    assert_eq!(document.style.radius, 18);
    assert_eq!(document.style.opacity, 1.0);

    // A file that raises is an error the caller can report, not a panic.
    let broken = write(
        directory.path(),
        "broken.scm",
        "(use-modules (hittir config)) (hittir! #:width",
    );

    assert!(guile.read(&broken).is_err());

    // A file that names a procedure the language does not export raises too.
    let unknown = write(
        directory.path(),
        "unknown.scm",
        "(use-modules (hittir config)) (hittir! #:width 1 2 3)",
    );

    assert!(guile.read(&unknown).is_err());

    // A missing file is an error the caller can report; the program decides to
    // draw its defaults instead.
    assert!(guile.read(&directory.path().join("absent.scm")).is_err());

    // The language itself, checked by Guile rather than through Rust: the
    // defaults the module declares are the defaults this program draws with.
    let defaults = write(
        directory.path(),
        "defaults.scm",
        r#"
(use-modules (hittir config))
(hittir!)

(define (expect key value)
  (let ((found (assq-ref (hittir-style->alist) key)))
    (if (equal? found value)
        #t
        (error "expected" key value found))))

(expect 'width 660)
(expect 'height 640)
(expect 'icon-size 24)
(expect 'font-scale 100)
(expect 'default-mode 'app)
(expect 'radius 0)
(expect 'opacity 1)
(expect 'foreground #f)
(expect 'font #f)
(expect 'font-size #f)
(expect 'icon-font #f)

;; The mode the launcher opens in is read by its own accessor, because the
;; launcher's document type has no field for it.
(unless (equal? (hittir-default-mode) "app")
  (error "default mode" (hittir-default-mode)))
"#,
    );

    read(&guile, &defaults);

    println!("hittir config: ok");
}
