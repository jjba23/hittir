// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! Clipboard history, delegated to `cliphist` and `wl-clipboard`.
//!
//! The launcher no longer asks a shell for clipboard rows: history is
//! [`cliphist`](https://github.com/sentriz/cliphist)'s, capture and the
//! clipboard itself are `wl-clipboard`'s, and this module is the whole of the
//! adapter between the two and [`ClipboardPort`].  The commands are the
//! upstream ones, run directly, with nothing of ours in between:
//!
//! | Method | Command |
//! | --- | --- |
//! | [`ClipboardPort::rows`] | `cliphist list` |
//! | [`ClipboardPort::status`] | `cliphist` and `wl-copy` on `PATH` |
//! | [`ClipboardPort::copy`] | `cliphist decode ID \| wl-copy` |
//! | [`ClipboardPort::remove`] | `cliphist delete`, fed the entry's own line |
//! | [`copy_text`] | `wl-copy`, with the text on standard input |
//!
//! `remove` re-reads `cliphist list` at the moment of deleting and feeds the
//! *exact* `id<TAB>preview` line back to `cliphist delete`, rather than
//! `cliphist delete-query`: that form matches on the preview text, so deleting
//! one of two identical copies would be a coin toss, while `delete` names the
//! entry by its id.  The line has to be re-read because the row the user chose
//! was painted from a truncated label, and `delete` only accepts the shape
//! `list` writes.
//!
//! `cliphist` has no pins and no undo, so [`ClipboardPort::restore`],
//! [`ClipboardPort::toggle_pin`] and [`ClipboardPort::undo_remove`] answer
//! `false` and the launcher's clipboard mode shows what it always showed for a
//! host without those verbs.  There is no event source either: [`rows`] is
//! called again every time the overlay opens, and [`ClipboardPort::watch`]
//! hands back a value that does nothing.
//!
//! Every command is bounded by [`TIMEOUT`].  `cliphist` reads a database and
//! `wl-copy` talks to the compositor, and a wedged one of either must not
//! freeze the launcher: an answer that does not arrive in two seconds is
//! terminated and reported as an empty history.
//!
//! [`rows`]: ClipboardPort::rows

use std::any::Any;
use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::host::{ClipboardPort, ClipboardRow, ClipboardStatus};

/// The history program.
pub const CLIPHIST: &str = "cliphist";

/// The clipboard program a row is copied through.
pub const WL_COPY: &str = "wl-copy";

/// How long any one command may take before it is terminated.
pub const TIMEOUT: Duration = Duration::from_secs(2);

/// How long a wait between two looks at a running child.
const POLL: Duration = Duration::from_millis(5);

/// The shortest wait for a command's output once it has exited: a program that
/// wrote its answer has a moment to hand it over.
const OUTPUT_GRACE: Duration = Duration::from_millis(100);

/// How many characters a row's label keeps before it is cut with an ellipsis.
const LABEL_LIMIT: usize = 72;

/// How many characters a row's detail keeps.
const DETAIL_LIMIT: usize = 160;

/// The longest id that is still an id.
const ID_LIMIT: usize = 20;

/// Clipboard history through `cliphist` and `wl-clipboard`.
pub struct Cliphist {
    /// The `PATH` the two tools are looked up in: `None` is this process's own,
    /// which is what the launcher uses; a test names a directory instead.
    path: Option<OsString>,
}

impl Cliphist {
    /// The port the launcher uses: the tools are found on this process's `PATH`.
    pub fn new() -> Rc<Self> {
        Rc::new(Self { path: None })
    }

    /// A port whose tools are looked up in `path` only.  The commands it runs
    /// are the real ones; only their location is decided here.
    pub fn with_path(path: impl Into<OsString>) -> Self {
        Self {
            path: Some(path.into()),
        }
    }

    fn search_path(&self) -> OsString {
        self.path
            .clone()
            .or_else(|| env::var_os("PATH"))
            .unwrap_or_default()
    }

    fn program(&self, name: &str) -> Option<PathBuf> {
        find_in(&self.search_path(), name)
    }

    /// `cliphist list`, as text; empty when the program is absent or slow.
    fn list(&self) -> String {
        let Some(program) = self.program(CLIPHIST) else {
            return String::new();
        };

        match exec(program.as_os_str(), &[OsStr::new("list")], None, true) {
            Some(answer) if answer.success => String::from_utf8_lossy(&answer.stdout).into_owned(),
            _ => String::new(),
        }
    }
}

impl ClipboardPort for Cliphist {
    fn rows(&self) -> Vec<ClipboardRow> {
        parse_list(&self.list())
    }

    fn status(&self) -> ClipboardStatus {
        status_in(&self.search_path())
    }

    fn copy(&self, id: &str) -> bool {
        if !is_id(id) {
            return false;
        }

        let (Some(cliphist), Some(wl_copy)) = (self.program(CLIPHIST), self.program(WL_COPY))
        else {
            return false;
        };
        // One pipeline, and nothing of it is built out of unchecked text: the
        // script is a constant, and the two programs and the (validated) id
        // arrive as `$1`, `$2` and `$3`.
        let script = "\"$1\" decode \"$2\" | \"$3\"";
        let arguments = [cliphist.as_os_str(), OsStr::new(id), wl_copy.as_os_str()];

        exec(
            OsStr::new("sh"),
            &shell_arguments(script, &arguments),
            None,
            false,
        )
        .is_some_and(|answer| answer.success)
    }

    fn restore(&self, _id: &str) -> bool {
        // `cliphist` keeps no pins and no history of its own edits; a row's
        // content goes back on the clipboard through `copy`.
        false
    }

    fn toggle_pin(&self, _id: &str) -> bool {
        false
    }

    fn remove(&self, id: &str) -> bool {
        if !is_id(id) {
            return false;
        }

        let Some(program) = self.program(CLIPHIST) else {
            return false;
        };
        let Some(line) = exact_line(&self.list(), id) else {
            return false;
        };
        let input = format!("{line}\n");

        exec(
            program.as_os_str(),
            &[OsStr::new("delete")],
            Some(input.as_bytes()),
            false,
        )
        .is_some_and(|answer| answer.success)
    }

    fn undo_remove(&self) -> bool {
        false
    }

    fn watch(&self, _callback: Rc<dyn Fn()>) -> Box<dyn Any> {
        // There is no event source now: the rows are read again when the
        // overlay opens, and the nothing this returns is what keeps the
        // launcher's subscription slot the same shape as every other host's.
        Box::new(())
    }
}

/// Put `text` on the clipboard through `wl-copy`, for something that is not a
/// history entry -- a calculator answer.  The text goes on standard input, so
/// no part of it is ever a command line.
pub fn copy_text(text: &str) -> bool {
    copy_text_in(&env::var_os("PATH").unwrap_or_default(), text)
}

fn copy_text_in(path: &OsStr, text: &str) -> bool {
    let Some(program) = find_in(path, WL_COPY) else {
        return false;
    };

    exec(program.as_os_str(), &[], Some(text.as_bytes()), false)
        .is_some_and(|answer| answer.success)
}

/// Ready when both programs are on `path`, unavailable otherwise.  The launcher
/// has a name and an explanation for that state already, so this reports it and
/// nothing else.
pub fn status_in(path: &OsStr) -> ClipboardStatus {
    match (find_in(path, CLIPHIST), find_in(path, WL_COPY)) {
        (Some(_), Some(_)) => ClipboardStatus::Ready,
        _ => ClipboardStatus::Unavailable,
    }
}

/// The first directory of `path` holding an executable called `program`.
fn find_in(path: &OsStr, program: &str) -> Option<PathBuf> {
    env::split_paths(path)
        .map(|directory| directory.join(program))
        .find(|candidate| {
            candidate.metadata().is_ok_and(|metadata| {
                metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
            })
        })
}

/// A cliphist id: the decimal number `cliphist list` prints, and nothing else.
/// Hex digits are accepted because an id is opaque to this port, but no other
/// byte may reach a command line.
fn is_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= ID_LIMIT && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The id `cliphist list` writes: decimal digits only.
fn is_list_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= ID_LIMIT && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// `id<TAB>preview`, the shape `cliphist list` writes and `cliphist delete`
/// reads.
fn entry(id: &str, preview: &str) -> String {
    format!("{id}\t{preview}")
}

/// One `ClipboardRow` per entry of a `cliphist list` answer, newest first, in
/// the order the program printed them.
pub fn parse_list(output: &str) -> Vec<ClipboardRow> {
    entries(output)
        .into_iter()
        .map(|(id, preview)| row(&id, &preview))
        .collect()
}

/// The entries of a `cliphist list` answer, with their previews whole.
///
/// Every entry is one line of `id<TAB>preview`.  A line that does not begin
/// with an id belongs to the entry above it: an entry holding a newline is
/// still one entry, and dropping its tail would silently lose text.
fn entries(output: &str) -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = Vec::new();

    for line in output.lines() {
        match line.split_once('\t') {
            Some((id, preview)) if is_list_id(id) => {
                entries.push((id.to_owned(), preview.to_owned()));
            }
            _ => {
                if let Some((_, preview)) = entries.last_mut() {
                    preview.push('\n');
                    preview.push_str(line);
                }
                // A line before any entry has no id to belong to and no row to
                // paint, so it is dropped.
            }
        }
    }

    entries
}

/// The line `cliphist delete` needs for `id`: the entry's own `id<TAB>preview`,
/// preview included, exactly as `list` spelled it.
fn exact_line(output: &str, id: &str) -> Option<String> {
    entries(output)
        .into_iter()
        .find(|(entry_id, _)| entry_id == id)
        .map(|(entry_id, preview)| entry(&entry_id, &preview))
}

/// One entry as a row: the first line is the label, the rest is the detail, and
/// both are one line however many lines the entry has.
fn row(id: &str, preview: &str) -> ClipboardRow {
    let (first, rest) = match preview.split_once('\n') {
        Some((first, rest)) => (first, rest),
        None => (preview, ""),
    };
    let first = flatten(first);
    let label = if first.is_empty() {
        truncate(&flatten(preview), LABEL_LIMIT)
    } else {
        truncate(&first, LABEL_LIMIT)
    };
    let detail = truncate(&flatten(rest), DETAIL_LIMIT);

    ClipboardRow {
        id: id.to_owned(),
        label: if label.is_empty() {
            "(empty)".to_owned()
        } else {
            label
        },
        detail,
        preview: None,
        pinned: false,
    }
}

/// Every run of whitespace -- a newline, a tab, a carriage return -- as one
/// space, so a multi-line entry paints on one line.
fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` cut to `limit` characters, with an ellipsis when anything was cut.
fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }

    let mut cut: String = text.chars().take(limit.saturating_sub(1)).collect();

    cut.push('…');

    cut
}

/// The `sh -c` argument vector: the script, the name the shell reports, then
/// the words the script reads as `$1`, `$2`, ...
fn shell_arguments<'a>(script: &'a str, arguments: &[&'a OsStr]) -> Vec<&'a OsStr> {
    let mut words = vec![OsStr::new("-c"), OsStr::new(script), OsStr::new("hittir")];

    words.extend_from_slice(arguments);

    words
}

/// What a finished command said.
struct Answer {
    success: bool,
    stdout: Vec<u8>,
}

/// Run one command with a deadline.
///
/// `capture` asks for standard output to be read back; a copy pipeline needs
/// none, and reading a pipe a daemonised `wl-copy` left open would be a wait
/// for nothing.  `None` means the command could not be started, or did not
/// finish inside [`TIMEOUT`] and was terminated: both are the same answer to a
/// caller that has a named empty state to paint.
fn exec(
    program: &OsStr,
    arguments: &[&OsStr],
    input: Option<&[u8]>,
    capture: bool,
) -> Option<Answer> {
    let mut command = Command::new(program);

    command
        .args(arguments)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if capture {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::null());

    let mut child = command.spawn().ok()?;

    if let Some(bytes) = input
        && let Some(mut writer) = child.stdin.take()
    {
        // A command that stops reading is not a reason to hang here; the wait
        // below has the deadline that matters.
        let _ = writer.write_all(bytes);
    }

    let deadline = Instant::now() + TIMEOUT;
    // The reader is its own thread so that a command writing more than a pipe
    // buffer holds never blocks the wait that is timing it out.
    let output = child.stdout.take().map(|mut stdout| {
        let (sender, receiver) = mpsc::channel();

        thread::spawn(move || {
            let mut buffer = Vec::new();

            let _ = stdout.read_to_end(&mut buffer);
            let _ = sender.send(buffer);
        });

        receiver
    });
    let status = wait(&mut child, deadline)?;
    let stdout = output
        .map(|receiver| {
            let remaining = deadline.saturating_duration_since(Instant::now());

            receiver
                .recv_timeout(remaining.max(OUTPUT_GRACE))
                .unwrap_or_default()
        })
        .unwrap_or_default();

    Some(Answer {
        success: status.success(),
        stdout,
    })
}

/// Wait for `child`, terminating it once `deadline` has passed.
fn wait(child: &mut std::process::Child, deadline: Instant) -> Option<ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();

                    return None;
                }

                thread::sleep(POLL);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();

                return None;
            }
        }
    }
}

/// A program in a temporary directory that a test can run: `body` is a `sh`
/// script, and a file that cannot be written is a test that failed to set
/// itself up.
#[cfg(test)]
fn script(directory: &std::path::Path, name: &str, body: &str) -> PathBuf {
    let path = directory.join(name);

    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("the script is written");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("the script is executable");

    path
}

#[cfg(test)]
mod tests {
    use super::{
        Cliphist, LABEL_LIMIT, TIMEOUT, copy_text_in, entry, exact_line, find_in, is_id,
        parse_list, script, status_in,
    };
    use crate::host::{ClipboardPort, ClipboardRow, ClipboardStatus};

    fn path(directory: &tempfile::TempDir) -> std::ffi::OsString {
        directory.path().as_os_str().to_owned()
    }

    fn labels(rows: &[ClipboardRow]) -> Vec<&str> {
        rows.iter().map(|row| row.label.as_str()).collect()
    }

    #[test]
    fn a_list_line_is_one_row_with_the_id_it_printed() {
        let rows = parse_list("12\thello\n3\tworld\n");

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "12");
        assert_eq!(rows[0].label, "hello");
        assert_eq!(rows[0].detail, "");
        assert_eq!(rows[0].preview, None);
        assert!(!rows[0].pinned, "cliphist has no pins");
        assert_eq!(rows[1].id, "3");
        // Newest first: the order cliphist printed, untouched.
        assert_eq!(labels(&rows), ["hello", "world"]);
    }

    #[test]
    fn a_multi_line_entry_is_one_row_with_a_single_line_detail() {
        let rows = parse_list("7\tfirst line\nsecond line\nthird line\n9\tother\n");

        assert_eq!(
            rows.len(),
            2,
            "the tail of an entry is not a row of its own"
        );
        assert_eq!(rows[0].id, "7");
        assert_eq!(rows[0].label, "first line");
        assert_eq!(rows[0].detail, "second line third line");
        assert_eq!(rows[1].id, "9");
        assert_eq!(rows[1].label, "other");
        assert_eq!(rows[1].detail, "");
    }

    #[test]
    fn a_tab_inside_a_preview_does_not_make_a_second_field() {
        let rows = parse_list("5\tcolumn\tvalue\n4\tplain\n");

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "5");
        assert_eq!(rows[0].label, "column value");
        assert_eq!(rows[1].id, "4");
        assert_eq!(rows[1].label, "plain");
    }

    #[test]
    fn a_line_without_an_id_belongs_to_the_entry_above_it() {
        let rows = parse_list("5\tfirst\nnot an id here\n\nafter a blank line\n");

        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].label, "first");
        assert_eq!(rows[0].detail, "not an id here after a blank line");
    }

    #[test]
    fn a_line_before_any_entry_is_dropped_rather_than_invented() {
        assert!(parse_list("garbage before the first entry\n").is_empty());
        assert!(parse_list("").is_empty());
    }

    #[test]
    fn a_label_is_one_line_and_bounded() {
        let long = "x".repeat(400);
        let rows = parse_list(&format!("1\t{long}\n"));

        assert_eq!(rows[0].label.chars().count(), LABEL_LIMIT);
        assert!(rows[0].label.ends_with('…'));
        assert!(!rows[0].label.contains('\n'));
    }

    #[test]
    fn an_empty_entry_still_paints_something() {
        let rows = parse_list("1\t\n");

        assert_eq!(rows[0].label, "(empty)");
        assert_eq!(rows[0].detail, "");
    }

    #[test]
    fn the_delete_line_is_the_entry_exactly_as_list_spelled_it() {
        let output = "7\tfirst line\nsecond line\n9\tother\n";

        assert_eq!(
            exact_line(output, "7").as_deref(),
            Some(entry("7", "first line\nsecond line").as_str())
        );
        assert_eq!(exact_line(output, "9").as_deref(), Some("9\tother"));
        assert_eq!(exact_line(output, "11"), None);
    }

    #[test]
    fn only_an_id_may_reach_a_command_line() {
        assert!(is_id("12"));
        assert!(is_id("0"));
        assert!(is_id("deadbeef"));
        assert!(!is_id(""));
        assert!(!is_id("1; rm -rf /"));
        assert!(!is_id("1 2"));
        assert!(!is_id("$(id)"));
        assert!(!is_id("1\tpath"));
        assert!(!is_id(&"9".repeat(21)));
    }

    #[test]
    fn status_is_ready_only_when_both_tools_are_on_the_path() {
        let empty = tempfile::tempdir().expect("a temporary directory");
        let both = tempfile::tempdir().expect("a temporary directory");
        let only_cliphist = tempfile::tempdir().expect("a temporary directory");

        script(both.path(), "cliphist", "exit 0");
        script(both.path(), "wl-copy", "exit 0");
        script(only_cliphist.path(), "cliphist", "exit 0");

        assert_eq!(status_in(&path(&both)), ClipboardStatus::Ready);
        assert_eq!(
            status_in(&path(&only_cliphist)),
            ClipboardStatus::Unavailable,
            "wl-copy is part of the answer, not an optional extra"
        );
        assert_eq!(status_in(&path(&empty)), ClipboardStatus::Unavailable);
        assert_eq!(
            status_in(std::ffi::OsStr::new("/nonexistent")),
            ClipboardStatus::Unavailable
        );
    }

    #[test]
    fn an_absent_tool_is_an_empty_history_and_no_panic() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let clipboard = Cliphist::with_path(path(&directory));

        assert_eq!(clipboard.status(), ClipboardStatus::Unavailable);
        assert!(clipboard.rows().is_empty());
        assert!(!clipboard.copy("1"));
        assert!(!clipboard.remove("1"));
        assert!(!copy_text_in(&path(&directory), "text"));
    }

    #[test]
    fn a_fake_cliphist_answers_rows_copy_and_delete() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let deleted = directory.path().join("deleted");

        script(
            directory.path(),
            "cliphist",
            &format!(
                "case \"$1\" in\n\
                 list) printf '2\\thello\\n1\\tworld\\n' ;;\n\
                 decode) printf 'hello' ;;\n\
                 delete) cat > {} ;;\n\
                 esac",
                deleted.display()
            ),
        );
        script(directory.path(), "wl-copy", "cat > /dev/null");

        let clipboard = Cliphist::with_path(path(&directory));

        assert_eq!(clipboard.status(), ClipboardStatus::Ready);

        let rows = clipboard.rows();

        assert_eq!(labels(&rows), ["hello", "world"]);
        assert!(clipboard.copy("2"), "the entry is decoded and copied");
        assert!(clipboard.remove("2"), "the entry line is fed to delete");
        assert_eq!(
            std::fs::read_to_string(&deleted).expect("delete's input is recorded"),
            "2\thello\n",
            "delete is fed the very line list printed"
        );
        // The verbs cliphist does not have are refused, not faked.
        assert!(!clipboard.restore("2"));
        assert!(!clipboard.toggle_pin("2"));
        assert!(!clipboard.undo_remove());
    }

    #[test]
    fn a_wedged_tool_does_not_hang_the_reader() {
        let directory = tempfile::tempdir().expect("a temporary directory");

        script(directory.path(), "cliphist", "sleep 30");
        script(directory.path(), "wl-copy", "cat > /dev/null");

        let clipboard = Cliphist::with_path(path(&directory));
        let started = std::time::Instant::now();

        assert!(clipboard.rows().is_empty());
        assert!(
            started.elapsed() < TIMEOUT + std::time::Duration::from_secs(2),
            "the read is bounded: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_program_is_found_by_mode_not_by_name() {
        let directory = tempfile::tempdir().expect("a temporary directory");

        std::fs::write(directory.path().join("plain"), "not executable")
            .expect("the file is written");

        assert_eq!(find_in(&path(&directory), "plain"), None);
        script(directory.path(), "executable", "exit 0");
        assert_eq!(
            find_in(&path(&directory), "executable"),
            Some(directory.path().join("executable"))
        );
    }
}
