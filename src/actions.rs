// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The programs hittir runs for itself.
//!
//! Everything the launcher used to ask a shell to do is now a local action or a
//! direct spawn, and this is the one module that starts them:
//!
//! | Action | What runs |
//! | --- | --- |
//! | `hittir --lock` | `hasp --lock` |
//! | `hittir --open-settings` | `$EDITOR` on hittir's own settings file, else `xdg-open` |
//! | `hittir --notifications` | `chime --toggle` |
//! | `hittir --night-light` | `dusk --toggle` |
//!
//! The clipboard is delegated to `cliphist` and `wl-clipboard` and lives in
//! [`crate::cliphist`]; the launcher itself needs no action, it is this
//! program.
//!
//! Each program is looked for in `$<NAME>_BIN` first, then beside this
//! executable, then on `$PATH` -- the same order a session's own shell used, so
//! a user who already sets `HASP_BIN` keeps working.  Nothing is linked and
//! nothing is required: a missing program is reported and the launcher exits
//! with a failure, exactly as a missing tool in a shell chain would.
//!
//! The children are detached: they are started with their standard streams on
//! `/dev/null` and reaped by a thread, so a lock screen or a notification centre
//! outlives the launcher process that asked for it.

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Start a lock screen: `hasp --lock`.
pub fn lock() -> Result<(), String> {
    run(&binary("HASP_BIN", "hasp"), &["--lock"])
}

/// Ask the notification centre to open or close: `chime --toggle`.
pub fn notifications() -> Result<(), String> {
    run(&binary("CHIME_BIN", "chime"), &["--toggle"])
}

/// Ask the night light to flip: `dusk --toggle`.
pub fn night_light() -> Result<(), String> {
    run(&binary("DUSK_BIN", "dusk"), &["--toggle"])
}

/// Open hittir's own settings file, the one this program reads, in the user's
/// editor; with no `$EDITOR`, whatever the desktop opens Scheme files with.
///
/// The path is the one this invocation resolved, so `--config` a launcher was
/// started with is the file a later `--open-settings` edits.
pub fn open_settings(config: &Path) -> Result<(), String> {
    let editor = env::var("EDITOR").ok().filter(|editor| !editor.is_empty());

    spawn(&settings_command(editor.as_deref(), config))
}

/// The command line `open_settings` runs.  `$EDITOR` may carry arguments of its
/// own (`emacsclient -c`), so the file is quoted and appended rather than
/// passed as an argument to a program name that may not be one.
fn settings_command(editor: Option<&str>, config: &Path) -> String {
    let path = quote(&config.to_string_lossy());

    match editor {
        Some(editor) => format!("{editor} {path}"),
        None => format!("xdg-open {path}"),
    }
}

/// `$<ENV>`, then a program beside this executable, then `$PATH`.
pub fn binary(env_name: &str, program: &str) -> PathBuf {
    if let Some(path) = env::var_os(env_name).filter(|path| !path.is_empty()) {
        return PathBuf::from(path);
    }

    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        let sibling = directory.join(program);

        if sibling.is_file() {
            return sibling;
        }
    }

    PathBuf::from(program)
}

/// Start `program` with `arguments`, detached, and report whether it started.
fn run(program: &Path, arguments: &[&str]) -> Result<(), String> {
    let mut command = Command::new(program);

    command
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    detach(command).map_err(|error| {
        format!(
            "{} {} could not be started: {error}",
            program.display(),
            arguments.join(" ")
        )
    })
}

/// Start `command_line` through `sh`, detached, and report whether it started.
pub fn spawn(command_line: &str) -> Result<(), String> {
    let mut command = Command::new("sh");

    command
        .arg("-c")
        .arg(command_line)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    detach(command).map_err(|error| format!("'{command_line}' could not be started: {error}"))
}

/// Spawn `command` and reap it on a thread of its own.
///
/// The wait is not the launcher's: a lock screen runs for the rest of the
/// session, and a zombie for every click would be the launcher's fault.
fn detach(mut command: Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;

    std::thread::spawn(move || {
        let _ = child.wait();
    });

    Ok(())
}

/// POSIX single-quoting: the one form a shell reads back as the same word.
fn quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_./:@%+".contains(character))
    {
        return value.to_owned();
    }

    let mut quoted = String::with_capacity(value.len() + 2);

    quoted.push('\'');

    for character in value.chars() {
        if character == '\'' {
            quoted.push_str("'\\''");
        } else {
            quoted.push(character);
        }
    }

    quoted.push('\'');

    quoted
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{binary, quote, settings_command};

    #[test]
    fn the_editor_gets_the_settings_file_as_its_own_word() {
        assert_eq!(
            settings_command(
                Some("vi"),
                Path::new("/home/joe/.config/hittir/settings.scm")
            ),
            "vi /home/joe/.config/hittir/settings.scm"
        );
        assert_eq!(
            settings_command(Some("emacsclient -c"), Path::new("/tmp/a b/settings.scm")),
            "emacsclient -c '/tmp/a b/settings.scm'"
        );
    }

    #[test]
    fn without_an_editor_the_desktop_opens_the_file() {
        assert_eq!(
            settings_command(None, Path::new("/tmp/settings.scm")),
            "xdg-open /tmp/settings.scm"
        );
    }

    #[test]
    fn a_shell_metacharacter_never_escapes_its_quotes() {
        assert_eq!(quote("a; rm -rf /"), "'a; rm -rf /'");
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(quote(""), "''");
        assert_eq!(quote("clé"), "'clé'");
    }

    #[test]
    fn a_program_with_no_override_is_looked_for_by_name() {
        // The test binary's directory holds no `hasp`, so the name is the
        // answer; what matters is that an unset variable is not an error.
        let path = binary("HITTIR_TEST_UNSET_BINARY", "hasp");

        assert!(path.ends_with("hasp"), "{}", path.display());
    }
}
