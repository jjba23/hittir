// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The command-line contract around the settings file, tested by running the
//! real binary: a dumped starter file reads back clean, a typo is reported with
//! a failing exit status, and `--print-style` answers with the values the card
//! is actually drawn with.

use std::path::Path;
use std::process::{Command, Output};

fn hittir(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hittir"))
        .args(arguments)
        .output()
        .expect("the hittir binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("the output is UTF-8")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("the output is UTF-8")
}

fn write(directory: &Path, body: &str) -> std::path::PathBuf {
    let path = directory.join("settings.scm");

    std::fs::write(&path, body).expect("write the settings file");

    path
}

#[test]
fn the_version_is_the_package_version() {
    let output = hittir(&["--version"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(
        stdout(&output).trim(),
        format!("hittir {}", hittir::VERSION)
    );
}

#[test]
fn the_starter_file_reads_back_clean() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let dumped = hittir(&["--dump-default-config"]);

    assert!(dumped.status.success(), "{}", stderr(&dumped));

    let source = stdout(&dumped);

    assert!(source.contains("(hittir!"), "{source}");
    // Every key the checker knows is in the file a user starts from.
    for key in hittir::style::config_keys() {
        assert!(source.contains(&format!("#:{key}")), "#:{key} in {source}");
    }

    let path = write(directory.path(), &source);
    // A cold cache is the state a new installation is in.  Ask for compilation
    // explicitly so the assertion on stderr below covers the compiler note as
    // well as the launcher's own output.
    let checked = Command::new(env!("CARGO_BIN_EXE_hittir"))
        .env("XDG_CACHE_HOME", directory.path().join("cache"))
        .env("GUILE_AUTO_COMPILE", "1")
        .args([
            "--check-config",
            "--config",
            path.to_str().expect("a UTF-8 settings path"),
        ])
        .output()
        .expect("the hittir binary runs");

    assert!(checked.status.success(), "{}", stderr(&checked));
    assert!(stdout(&checked).contains("has no findings"));
    assert!(stderr(&checked).is_empty(), "{}", stderr(&checked));
}

#[test]
fn a_careless_file_is_reported_with_a_failing_status() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = write(
        directory.path(),
        "(use-modules (hittir config))\n(hittir! #:widht 700 #:result-limit 900)\n",
    );
    let output = hittir(&["--check-config", "--config", path.to_str().unwrap()]);

    assert!(!output.status.success());
    let reported = stdout(&output);

    assert!(reported.contains("#:widht"), "{reported}");
    assert!(reported.contains("drawn as 500"), "{reported}");
    assert!(
        stderr(&output).contains("2 finding(s)"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_broken_or_missing_file_fails_without_a_panic() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let broken = write(
        directory.path(),
        "(use-modules (hittir config)) (hittir! #:width",
    );

    for path in [
        broken.as_path(),
        directory.path().join("absent.scm").as_path(),
    ] {
        let output = hittir(&["--check-config", "--config", path.to_str().unwrap()]);

        assert!(!output.status.success());
        assert!(
            stderr(&output).starts_with("hittir:"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn print_style_answers_with_the_values_the_card_uses() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = write(
        directory.path(),
        r#"
(use-modules (hittir config))
(hittir! #:width 100
         #:anchor 'bottom
         #:margin -5
         #:result-limit 900
         #:web-search "example.com/?q="
         #:default-mode 'telepathy)
"#,
    );
    let output = hittir(&["--print-style", "--config", path.to_str().unwrap()]);

    assert!(output.status.success(), "{}", stderr(&output));
    let style = stdout(&output);

    for line in [
        "width: 360",
        "anchor: bottom",
        "margin: 0",
        "result-limit: 500",
        "web-search: -",
        "default-mode: app",
    ] {
        assert!(
            style.lines().any(|printed| printed == line),
            "{line} in {style}"
        );
    }

    // The raw numbers are not lost: the findings still name what the file asked
    // for, and why it is not what the card uses.
    let reported = stderr(&output);

    assert!(reported.contains("900"), "{reported}");
    assert!(reported.contains("negative"), "{reported}");
}
