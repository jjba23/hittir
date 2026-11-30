// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The launcher's own Guile runtime.
//!
//! A launcher is configured by a Scheme program, not by another process: this
//! module starts libguile, evaluates the settings file and reads the alist
//! `(hittir config)` produces.  The boundary has three rules:
//!
//! 1. A [`Guile`] handle is created once, on the main thread, and never moved.
//! 2. Every `SCM` that survives more than one C call is rooted with
//!    `scm_gc_protect_object`; values become owned Rust data immediately.
//! 3. A Scheme exception is caught at the boundary and becomes a Rust
//!    `Result`; it never unwinds through GTK.
//!
//! The FFI declarations live in `guile/sys.rs`, behind safe functions.  This
//! module uses no unsafe blocks except the two `extern "C"` callbacks Guile
//! calls back into, so the C ABI stays in one reviewable place.

mod sys;

use std::cell::Cell;
use std::ffi::CString;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use crate::style::SchemeValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuileError {
    Initialization(String),
    Evaluation(String),
}

impl std::fmt::Display for GuileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GuileError::Initialization(message) | GuileError::Evaluation(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for GuileError {}

static INITIALIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A protected Scheme object.  `scm_gc_protect_object` keeps it alive until this
/// value is dropped, even when no Rust reference to it remains.
struct Root {
    value: sys::Scm,
}

impl Root {
    fn new(value: sys::Scm) -> Self {
        sys::protect(value);

        Self { value }
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        sys::unprotect(self.value);
    }
}

struct BodyContext<'a> {
    body: &'a mut dyn FnMut() -> sys::Scm,
}

struct HandlerContext {
    failed: bool,
    false_value: sys::Scm,
    describe: sys::Scm,
    message: Cell<Option<String>>,
}

unsafe extern "C" fn catch_body(data: *mut libc::c_void) -> sys::Scm {
    // SAFETY: `data` is the `BodyContext` this call passed to
    // `scm_internal_catch`, which lives for the duration of the call.
    let context = unsafe { &mut *(data as *mut BodyContext<'_>) };

    (context.body)()
}

unsafe extern "C" fn catch_handler(
    data: *mut libc::c_void,
    _tag: sys::Scm,
    args: sys::Scm,
) -> sys::Scm {
    // SAFETY: as above: `data` is the `HandlerContext` of this catch call.
    let context = unsafe { &mut *(data as *mut HandlerContext) };

    context.failed = true;

    // A caught exception is only useful if the reason survives.  `describe`
    // writes the handler's argument list, so a malformed settings file is
    // reported with the offending form rather than "it raised".
    let displayed = sys::call_1(context.describe, args);

    context.message.set(sys::text(displayed));

    context.false_value
}

/// The Guile runtime is global and thread-affine.  A handle is deliberately
/// neither `Send` nor `Sync`; call it from the thread that initialized it.
pub struct Guile {
    true_value: sys::Scm,
    false_value: sys::Scm,
    describe: Root,
    symbol_predicate: Root,
    /// `(lambda (value) (null? value))`: Scheme's empty list is a non-null
    /// singleton, so the C-level pointer check cannot see it.  Asking Guile is
    /// both correct and portable across Guile's representation.
    null_predicate: Root,
    _thread_bound: PhantomData<*mut ()>,
}

impl Guile {
    /// Start Guile on this thread and put `load_paths` first on `%load-path`.
    ///
    /// Calling this twice in one process is a Guile-level error, so the second
    /// call answers an error instead of initializing the runtime again.
    pub fn init(load_paths: &[PathBuf]) -> Result<Self, GuileError> {
        if INITIALIZED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err(GuileError::Initialization(
                "Guile was already initialized in this process".to_owned(),
            ));
        }

        sys::init();

        let true_value = eval_raw("#t")?;
        let false_value = eval_raw("#f")?;
        let describe = Root::new(eval_raw(
            "(lambda (args) (with-output-to-string (lambda () (write args))))",
        )?);
        let symbol_predicate = Root::new(eval_raw("(lambda (value) (symbol? value))")?);
        let null_predicate = Root::new(eval_raw("(lambda (value) (null? value))")?);

        let runtime = Self {
            true_value,
            false_value,
            describe,
            symbol_predicate,
            null_predicate,
            _thread_bound: PhantomData,
        };

        if !load_paths.is_empty() {
            let literals: Vec<String> = load_paths
                .iter()
                .filter_map(|path| path.to_str())
                .map(scheme_string_literal)
                .collect();

            if !literals.is_empty() {
                runtime.eval(&format!(
                    "(set! %load-path (append (list {}) %load-path))",
                    literals.join(" ")
                ))?;
            }
        }

        Ok(runtime)
    }

    /// Evaluate Scheme source, turning an exception into an error.
    pub fn eval(&self, source: &str) -> Result<(), GuileError> {
        let source = CString::new(source)
            .map_err(|_| GuileError::Evaluation("Scheme source contains a NUL byte".to_owned()))?;

        self.catch(|| Ok(sys::eval(&source))).map(|_| ())
    }

    /// Evaluate one settings file.
    ///
    /// The source is read here and evaluated, rather than handed to Scheme's
    /// `load`: `load` keeps a compiled copy per path in `~/.cache/guile` and
    /// decides whether it is fresh from a one-second timestamp, so two saves in
    /// the same second can read yesterday's settings.  A configuration file is
    /// small, and compiling it again on every save is the cheaper mistake.
    ///
    /// The style a previous file described is forgotten first, so a file that
    /// says nothing yields the defaults instead of the card of the file before
    /// it: `(hittir config)` outlives one evaluation, and reloading is normal.
    ///
    /// The module is imported and told the file's path before the file itself
    /// runs: `(hittir-include "fragment.scm")` resolves against the file that
    /// asks for it, and the file that includes itself is refused rather than
    /// read forever.
    pub fn load(&self, config: &Path) -> Result<(), GuileError> {
        let source = std::fs::read_to_string(config).map_err(|error| {
            GuileError::Evaluation(format!("could not read {}: {error}", config.display()))
        })?;

        self.reset();

        self.eval(&format!(
            "(use-modules (hittir config))\n(hittir-config-file! {})",
            scheme_string_literal(&config.display().to_string())
        ))?;

        self.eval(&source)
    }

    /// The style the loaded configuration describes, as the alist
    /// `(hittir config)` builds.  The caller turns it into a `LauncherStyle`.
    pub fn style(&self) -> Result<Vec<(String, SchemeValue)>, GuileError> {
        let value = self.catch(|| {
            let procedure = sys::public_ref(c"hittir config", c"hittir-style->alist");

            Ok(sys::call_0(procedure))
        })?;
        let _root = Root::new(value);
        let value = self.value(value)?;

        match value {
            SchemeValue::Alist(entries) => Ok(entries),
            // The empty alist is the empty list in Scheme; a file that names
            // no key is not an error, it is a card made of the Rust defaults.
            SchemeValue::List(items) if items.is_empty() => Ok(Vec::new()),
            other => Err(GuileError::Evaluation(format!(
                "(hittir-style->alist) answered {} instead of an alist",
                describe(&other)
            ))),
        }
    }

    /// The mode the launcher opens in when nobody asked for one, as the loaded
    /// configuration named it.  `None` when the file did not choose, and the
    /// key map's own default stands.
    pub fn default_mode(&self) -> Result<Option<String>, GuileError> {
        let value = self.catch(|| {
            let procedure = sys::public_ref(c"hittir config", c"hittir-default-mode");

            Ok(sys::call_0(procedure))
        })?;
        let _root = Root::new(value);

        match self.value(value)? {
            SchemeValue::Text(mode) | SchemeValue::Symbol(mode) => Ok(Some(mode)),
            _ => Ok(None),
        }
    }

    /// The findings the loaded configuration collected: keys this version does
    /// not read, values it could not use, includes it could not find.  A
    /// settings file that has no findings answers an empty list.
    pub fn diagnostics(&self) -> Vec<String> {
        let value = self.catch(|| {
            let procedure = sys::public_ref(c"hittir config", c"hittir-diagnostics");

            Ok(sys::call_0(procedure))
        });
        let Ok(value) = value else {
            return Vec::new();
        };
        let _root = Root::new(value);

        match self.value(value) {
            Ok(SchemeValue::List(items)) => items
                .into_iter()
                .filter_map(|item| match item {
                    SchemeValue::Text(line) => Some(line),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Forget the style a previous settings file described.  A missing
    /// `(hittir config)` module -- the first read of the process -- is not an
    /// error: there is nothing to forget, and the file about to be evaluated
    /// imports the module itself.
    fn reset(&self) {
        let Ok(procedure) = self.catch(|| Ok(sys::public_ref(c"hittir config", c"hittir-reset!")))
        else {
            return;
        };

        if procedure.is_null() {
            return;
        }

        let _ = self.catch(|| Ok(sys::call_0(procedure)));
    }

    fn catch(
        &self,
        mut body: impl FnMut() -> Result<sys::Scm, GuileError>,
    ) -> Result<sys::Scm, GuileError> {
        let mut body_error = None;
        let mut body_function = || match body() {
            Ok(value) => value,
            Err(error) => {
                body_error = Some(error);
                self.false_value
            }
        };
        let mut body_context = BodyContext {
            body: &mut body_function,
        };
        let mut handler_context = HandlerContext {
            failed: false,
            false_value: self.false_value,
            describe: self.describe.value,
            message: Cell::new(None),
        };

        let value = sys::internal_catch(
            self.true_value,
            catch_body,
            (&mut body_context as *mut BodyContext<'_>).cast(),
            catch_handler,
            (&mut handler_context as *mut HandlerContext).cast(),
        );

        if let Some(error) = body_error {
            Err(error)
        } else if handler_context.failed {
            let detail = handler_context.message.take();
            let message = detail
                .filter(|detail| !detail.trim().is_empty())
                .map(|detail| format!("Scheme raised an exception: {detail}"))
                .unwrap_or_else(|| "Scheme raised an exception".to_owned());

            Err(GuileError::Evaluation(message))
        } else {
            Ok(value)
        }
    }

    fn text(&self, value: sys::Scm) -> Result<String, GuileError> {
        sys::text(value).ok_or_else(|| {
            GuileError::Evaluation("Scheme string could not be encoded as UTF-8".to_owned())
        })
    }

    fn symbol_text(&self, value: sys::Scm) -> Result<String, GuileError> {
        let string = self.catch(|| Ok(sys::symbol_to_string(value)))?;

        self.text(string)
    }

    /// One SCM value as owned Rust data.  The walk is bounded, because a
    /// settings file is user input and a circular structure would otherwise
    /// hang the launcher.
    fn value(&self, value: sys::Scm) -> Result<SchemeValue, GuileError> {
        if sys::is_bool(value) {
            return Ok(SchemeValue::Bool(value != self.false_value));
        }

        if sys::is_exact_integer(value) {
            return Ok(SchemeValue::Integer(sys::to_int64(value)));
        }

        if sys::is_number(value) {
            return Ok(SchemeValue::Number(sys::to_double(value)));
        }

        if sys::is_string(value) {
            return Ok(SchemeValue::Text(self.text(value)?));
        }

        let is_symbol = self.catch(|| Ok(sys::call_1(self.symbol_predicate.value, value)))?;

        if is_symbol != self.false_value {
            return Ok(SchemeValue::Symbol(self.symbol_text(value)?));
        }

        let is_nil = self.catch(|| Ok(sys::call_1(self.null_predicate.value, value)))?;

        if is_nil != self.false_value {
            return Ok(SchemeValue::List(Vec::new()));
        }

        if sys::is_pair(value) {
            let first = sys::car(value);
            let first_is_pair = sys::is_pair(first);
            let first_is_key = if first_is_pair {
                self.alist_key(sys::car(first))?.is_some()
            } else {
                false
            };

            // A list whose first element is a keyed pair is an alist.  A list of
            // alists does not start that way, so the two shapes stay
            // distinguishable without a marker.  Keys may be symbols or
            // strings, as both spell a mode name in Scheme.
            if first_is_key {
                return self.alist(value).map(SchemeValue::Alist);
            }

            let mut items = Vec::new();
            let mut cursor = value;
            let mut seen = 0usize;

            while sys::is_pair(cursor) {
                items.push(self.value(sys::car(cursor))?);
                cursor = sys::cdr(cursor);
                seen += 1;

                if seen > 4096 {
                    return Err(GuileError::Evaluation(
                        "Scheme list is longer than the bridge allows".to_owned(),
                    ));
                }
            }

            return Ok(SchemeValue::List(items));
        }

        Ok(SchemeValue::Other)
    }

    fn alist(&self, alist: sys::Scm) -> Result<Vec<(String, SchemeValue)>, GuileError> {
        let mut values = Vec::new();
        let mut cursor = alist;
        let mut seen = 0usize;

        while sys::is_pair(cursor) {
            let entry = sys::car(cursor);

            if sys::is_pair(entry) {
                // A key that is neither a symbol nor a string cannot name a
                // mode.  Skip the entry -- and keep walking: the cursor moves
                // once per turn, whatever the key was.
                if let Some(key) = self.alist_key(sys::car(entry))? {
                    values.push((key, self.value(sys::cdr(entry))?));
                }
            }

            cursor = sys::cdr(cursor);
            seen += 1;

            if seen > 4096 {
                return Err(GuileError::Evaluation(
                    "Scheme alist is longer than the bridge allows".to_owned(),
                ));
            }
        }

        Ok(values)
    }

    /// One alist key as text, when it can name a mode.  Symbols and strings
    /// both spell a mode name in Scheme; anything else is not a key.
    fn alist_key(&self, key: sys::Scm) -> Result<Option<String>, GuileError> {
        if sys::is_string(key) {
            return self.text(key).map(Some);
        }

        let symbol = self.catch(|| Ok(sys::call_1(self.symbol_predicate.value, key)))?;

        if symbol == self.false_value {
            return Ok(None);
        }

        self.symbol_text(key).map(Some)
    }
}

/// A short description of a value for an error message.
fn describe(value: &SchemeValue) -> &'static str {
    match value {
        SchemeValue::Bool(_) => "a boolean",
        SchemeValue::Integer(_) | SchemeValue::Number(_) => "a number",
        SchemeValue::Text(_) => "a string",
        SchemeValue::Symbol(_) => "a symbol",
        SchemeValue::List(_) => "a list",
        SchemeValue::Alist(_) => "an alist",
        SchemeValue::Other => "an unsupported value",
    }
}

fn eval_raw(code: &str) -> Result<sys::Scm, GuileError> {
    let code = CString::new(code)
        .map_err(|_| GuileError::Evaluation("Scheme source contains a NUL byte".to_owned()))?;
    let value = sys::eval(&code);

    if value.is_null() {
        Err(GuileError::Evaluation(
            "Scheme evaluator returned no value".to_owned(),
        ))
    } else {
        Ok(value)
    }
}

/// `value` as a double-quoted Scheme string literal: the one escape hatch used
/// for paths, which may contain quotes or backslashes.
pub fn scheme_string_literal(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);

    escaped.push('"');

    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }

    escaped.push('"');

    escaped
}

#[cfg(test)]
mod tests {
    use super::scheme_string_literal;

    #[test]
    fn literals_are_escaped() {
        assert_eq!(scheme_string_literal("a\"b"), "\"a\\\"b\"");
        assert_eq!(scheme_string_literal("a\\b"), "\"a\\\\b\"");
    }
}
