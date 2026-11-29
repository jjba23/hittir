// flit -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The `flit` program.
//!
//! The shell starts this program with its control socket and a snapshot of the
//! settings, then drives it over the bus (`docs/ipc.org` in the shell's tree).
//! Nothing is linked: the overlay is built from the snapshot, the clipboard
//! rows and the focused application's menus are asked for by method name, and a
//! command or a `quit` arrives as an event.
//!
//! With no `--mode`, `--menu` or `--session-menu` the overlay stays hidden and
//! the process stays resident: the launcher is started on first use and must be
//! there when the shell sends the command that opens it.

use std::any::Any;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use gtk::prelude::*;
use gtk4 as gtk;

use flit::Launcher;
use flit::client::{self, Client, Event};
use flit::document::{self, LauncherDocument};
use flit::host::{
    ClipboardPort, ClipboardRow, ClipboardStatus, LauncherHost, MenuRow, MenuSnapshot,
};
use flit::json::Json;
use flit::settings::{self, Settings};
use flit::style::LauncherStyle;

/// The application id.  Flit runs beside the shell rather than as part of it, so
/// the id names this program and not the shell.
const APPLICATION_ID: &str = "org.whelk.Flit";

const USAGE: &str = "\
Usage: flit [OPTIONS]

  --bus SOCKET       the shell's control socket
                     (default: $WHELK_RUNTIME_DIR/bus.sock, or
                     $XDG_RUNTIME_DIR/whelk/bus.sock)
  --settings FILE    the launcher snapshot the shell wrote (launcher.json)
                     (default: $WHELK_RUNTIME_DIR/launcher.json, or
                     $XDG_RUNTIME_DIR/whelk/launcher.json)
  --config FILE      the launcher's own Scheme settings, read when the snapshot
                     is absent (default: $XDG_CONFIG_HOME/flit/settings.scm)
  --mode MODE        open the overlay in MODE at startup
  --menu COMMAND     open the menu rows COMMAND lists
  --session-menu     open the built-in session menu
  --print-style      print the settings this launcher resolved and exit,
                     without needing a display
  --version          print the version and exit
  --help             print this help and exit

With no --mode, --menu or --session-menu the overlay stays hidden until the
shell sends the `launcher`, `menu`, `session-menu` or `clipboard` command over
the bus, and the process exits when the shell sends `quit`.

A launcher can be started by a shell, which writes it a snapshot, or by the
session, which writes nothing: `--config` names a Scheme file that this program
evaluates itself.  When the snapshot is absent the configuration is read; when
neither exists the launcher draws its own defaults.  A save to the configuration
is picked up while the program stays resident.
";

thread_local! {
    /// What an event from the shell needs to touch: the application to quit, the
    /// snapshot path to re-read, and the host to hand the new stylesheet to.
    static RUNTIME: RefCell<Option<Rc<Runtime>>> = const { RefCell::new(None) };
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();

    match Options::parse(&arguments) {
        Ok(Startup::Help) => {
            print!("{USAGE}");

            ExitCode::SUCCESS
        }
        Ok(Startup::Version) => {
            println!("flit {}", flit::VERSION);

            ExitCode::SUCCESS
        }
        Ok(Startup::Run(options)) => run(options),
        Ok(Startup::PrintStyle(options)) => match print_style(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("flit: {message}");

                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("flit: {message}");
            eprint!("{USAGE}");

            ExitCode::FAILURE
        }
    }
}

fn run(options: Options) -> ExitCode {
    // The Guile runtime is created once, on the main thread, and lives as long
    // as the program: a settings file is read here and read again on every
    // save, and only the thread that initialized Guile may do either.  A Guile
    // that cannot start is reported; the launcher then draws a snapshot or its
    // own defaults.
    let guile = match Settings::open() {
        Ok(settings) => Some(Rc::new(settings)),
        Err(error) => {
            eprintln!("flit: {error}");

            None
        }
    };
    let application = gtk::Application::builder()
        .application_id(APPLICATION_ID)
        // The shell starts one launcher per session and drives it over the bus.
        // GApplication's usual "hand this invocation to the instance that is
        // already running" would drop the `--mode` a second start was made for,
        // so every process draws its own overlay and the shell's role check
        // decides which one it talks to.
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let startup = options.clone();
    let activation = guile.clone();

    application.connect_activate(move |application| {
        start(application, startup.clone(), activation.clone())
    });

    // Hiding the overlay is not the end of the program, and GTK would end it
    // with the last window: the application is held until the shell says
    // `quit`, and the launcher is then a process asleep in the main loop.
    let _hold = application.hold();
    // The process name only: our own options are parsed above, and handing them
    // to GApplication would make it refuse them.
    let program = std::env::args().next().unwrap_or_else(|| "flit".to_owned());
    let code = application.run_with_args(&[program]);

    ExitCode::from(code.get())
}

/// Build the overlay from the settings this launcher resolves and start
/// listening to the shell.
fn start(application: &gtk::Application, options: Options, guile: Option<Rc<Settings>>) {
    let source = match source(&options.settings, &options.config, guile.as_deref()) {
        Ok(source) => source,
        Err(message) => {
            // A snapshot or a settings file that cannot be read is reported and
            // drawn around: the shell writes a new one on its next reload and
            // announces it with `config-changed`, and a settings file is
            // re-read when it is saved.  Exiting here would leave the user with
            // no launcher for a file that is about to be replaced.
            eprintln!("flit: {message}; the launcher draws its defaults");

            Source::defaults()
        }
    };

    let context = gtk::glib::MainContext::default();
    let bus = Client::connect(&options.bus, client::ROLE_LAUNCHER, move |event| {
        // The read thread does not touch widgets: the event is queued on the
        // main loop, which is where everything here is built and painted.
        context.invoke(move || dispatch(event));
    });
    let host = ShellHost::new(bus, &source.document.host_css);
    let launcher = Launcher::new(application, &source.document.style, host.clone());

    if let Some(mode) = source.default_mode.as_deref() {
        launcher.set_default_mode(mode);
    }

    Launcher::install(Some(launcher.clone()));

    let runtime = Rc::new(Runtime {
        application: application.clone(),
        host,
        settings: options.settings.clone(),
        config: options.config.clone(),
        guile,
        watch: RefCell::new(None),
    });

    RUNTIME.with(|slot| {
        *slot.borrow_mut() = Some(Rc::clone(&runtime));
    });
    runtime.watch_config();

    // The startup argument wins: a program started for `--menu "foo"` is being
    // asked to open that menu, not to wait for the same request on the bus.
    if let Some(command) = options.menu.as_deref() {
        launcher.show_menu(command);
    } else if options.session_menu {
        launcher.show_session_menu();
    } else if let Some(mode) = options.mode.as_deref() {
        launcher.show(Some(mode));
    }
}

/// What this launcher draws, and where it read it.
struct Source {
    document: LauncherDocument,
    /// The mode the configuration chose, when it chose one.
    default_mode: Option<String>,
    /// The file the card came from, for `--print-style`.
    description: String,
}

impl Source {
    fn defaults() -> Self {
        Self {
            document: settings::default_document(),
            default_mode: None,
            description: "defaults".to_owned(),
        }
    }
}

/// Where this launcher's settings come from: the shell's snapshot when the file
/// exists, the launcher's own Scheme otherwise, and the built-in defaults when
/// neither does.
///
/// A snapshot always wins, because a shell that wrote one evaluated the same
/// file and applied the user's overrides to it.
fn source(
    settings_path: &Path,
    config_path: &Path,
    guile: Option<&Settings>,
) -> Result<Source, String> {
    if settings_path.is_file() {
        let document = document::read(settings_path).map_err(|error| format!("{error}"))?;

        return Ok(Source {
            document,
            default_mode: None,
            description: format!("snapshot {}", settings_path.display()),
        });
    }

    if !config_path.is_file() {
        return Ok(Source::defaults());
    }

    let Some(guile) = guile else {
        return Err(format!(
            "{} is a Scheme settings file and Guile did not start",
            config_path.display()
        ));
    };

    let document = guile.read(config_path)?;
    let default_mode = guile.default_mode();

    Ok(Source {
        document,
        default_mode,
        description: format!("config {}", config_path.display()),
    })
}

/// The `--print-style` half: the settings this launcher resolves, so the
/// configuration path is testable without a display.  A file that cannot be
/// read is an error here rather than a silent fallback, because this mode is
/// the one a user checks a settings file with.
fn print_style(options: &Options) -> Result<(), String> {
    // Guile is created here and the process exits after printing, so this is
    // the only runtime the process will have.
    let guile = Settings::open()?;
    let source = source(&options.settings, &options.config, Some(&guile))?;
    let style = &source.document.style;

    println!("source: {}", source.description);
    println!("width: {}", style.settings.width);
    println!("height: {}", style.settings.height);
    println!("icon-size: {}", style.settings.icon_size);
    println!("font-scale: {}", style.settings.font_scale);
    println!(
        "default-mode: {}",
        source
            .default_mode
            .as_deref()
            .unwrap_or(flit::launcherkeys::LauncherKeys::default().default_mode())
    );
    println!("foreground: {}", optional(&style.foreground));
    println!("background: {}", optional(&style.background));
    println!("accent: {}", optional(&style.accent));
    println!("border-color: {}", optional(&style.border_color));
    println!("radius: {}", style.radius);
    println!("opacity: {}", style.opacity);
    println!("blur: {}", style.blur);
    println!("shine: {}", style.shine);
    println!("reflection: {}", style.reflection);
    println!("flare: {}", style.flare);
    println!("font: {}", optional(&style.font));
    println!("font-size: {}", optional(&style.font_size));
    println!("icon-font: {}", optional(&style.icon_font));
    println!("css: {}", optional(&style.css));

    Ok(())
}

/// An optional value the way `--print-style` writes one: `-` for a key the
/// settings file left unset.
fn optional(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}

/// What the shell can make this program do, once it is drawing.
struct Runtime {
    application: gtk::Application,
    host: Rc<ShellHost>,
    settings: PathBuf,
    config: PathBuf,
    /// The Guile runtime, created once on the main thread.  `None` when Guile
    /// could not start; the launcher then draws a snapshot or its defaults.
    guile: Option<Rc<Settings>>,
    /// The settings file's own watch, so a session-started launcher picks up a
    /// save without a shell to tell it.  Dropping the monitor stops the watch.
    watch: RefCell<Option<(gtk::gio::FileMonitor, gtk::glib::SignalHandlerId)>>,
}

impl Runtime {
    /// Reload when the settings file changes.  The watch is on the file, not on
    /// its directory: an editor that renames a temporary file over it still
    /// lands as a change to the file itself.
    fn watch_config(self: &Rc<Self>) {
        if !self.config.is_file() {
            return;
        }

        let file = gtk::gio::File::for_path(&self.config);
        let monitor = match file.monitor_file(
            gtk::gio::FileMonitorFlags::NONE,
            None::<&gtk::gio::Cancellable>,
        ) {
            Ok(monitor) => monitor,
            Err(error) => {
                eprintln!(
                    "flit: cannot watch {}: {error}; a save needs a restart",
                    self.config.display()
                );

                return;
            }
        };
        let weak = Rc::downgrade(self);
        let handler = monitor.connect_changed(move |_, _, _, _| {
            if let Some(runtime) = weak.upgrade() {
                runtime.reload();
            }
        });

        *self.watch.borrow_mut() = Some((monitor, handler));
    }

    /// Re-read the settings and paint with what they now say.
    ///
    /// The card takes the new geometry and stylesheet at once; the rows pick up
    /// a new icon size or font scale on their next repaint, because a reload is
    /// not a reason to throw away the query someone is half-way through typing.
    /// A settings file that cannot be read is reported and the launcher keeps
    /// what it has: the save that fixes it is the next event.
    fn reload(&self) {
        match source(&self.settings, &self.config, self.guile.as_deref()) {
            Ok(source) => {
                self.host.set_css(source.document.host_css);

                if let Some(launcher) = Launcher::current() {
                    launcher.set_style(&source.document.style);

                    if let Some(mode) = source.default_mode.as_deref() {
                        launcher.set_default_mode(mode);
                    }
                }
            }
            Err(message) => eprintln!("flit: {message}; the launcher keeps what it has"),
        }
    }

    fn handle(&self, event: Event) {
        match event.name.as_str() {
            // A reconnect is this client's own news, and it means the shell may
            // have restarted with a snapshot generation nobody has seen.
            client::CONNECTED | "config-changed" => self.reload(),
            "command" => self.command(&event.data),
            // The shell owns the clipboard and currently sends no such event;
            // when it does, this is where the launcher's rows are told.
            "clipboard-changed" => self.host.clipboard_changed(),
            "quit" => self.application.quit(),
            _ => {}
        }
    }

    /// The shell's own verbs, as far as a launcher has anything to do with them.
    fn command(&self, data: &Json) {
        let name = data.get_str("name").unwrap_or_default();
        let argument = data.get_str("argument").filter(|value| !value.is_empty());
        let Some(launcher) = Launcher::current() else {
            return;
        };

        match name {
            "launcher" => launcher.show(argument),
            "menu" => match argument {
                Some(command) => launcher.show_menu(command),
                // No command named: show menu mode as it stands, which is its
                // named empty state until the shell serves the snapshot.
                None => launcher.show(Some("menu")),
            },
            "session-menu" => launcher.show_session_menu(),
            "clipboard" => launcher.show(Some("clipboard")),
            // Every other verb belongs to the shell or to another surface; this
            // program has nothing to draw for it and says nothing.
            _ => {}
        }
    }
}

/// Hand an event to the main loop's copy of the runtime.
fn dispatch(event: Event) {
    let runtime = RUNTIME.with(|slot| slot.borrow().clone());

    if let Some(runtime) = runtime {
        runtime.handle(event);
    }
}

/// The host: everything the launcher cannot own, answered by the shell.
struct ShellHost {
    state: Rc<HostState>,
}

struct HostState {
    bus: Client,
    /// The stylesheet the snapshot carried, replaced when a new one arrives.
    css: RefCell<String>,
    /// The launcher's clipboard subscriptions.  The shell sends no
    /// `clipboard-changed` yet, so the list is usually empty; keeping it costs
    /// nothing and is the whole of the contract for when it starts to.
    watchers: RefCell<Vec<Rc<dyn Fn()>>>,
}

impl ShellHost {
    fn new(bus: Client, host_css: &str) -> Rc<Self> {
        Rc::new(Self {
            state: Rc::new(HostState {
                bus,
                css: RefCell::new(host_css.to_owned()),
                watchers: RefCell::new(Vec::new()),
            }),
        })
    }

    fn set_css(&self, css: String) {
        *self.state.css.borrow_mut() = css;
    }

    fn clipboard_changed(&self) {
        let watchers: Vec<Rc<dyn Fn()>> = self.state.watchers.borrow().clone();

        for watcher in watchers {
            watcher();
        }
    }
}

impl LauncherHost for ShellHost {
    fn css(&self, _style: &LauncherStyle, _widget_id: &str) -> String {
        // The shell generated this stylesheet from the palette, the blur and the
        // layer rule it owns.  Computing it again here would let two programs
        // disagree about one card.
        self.state.css.borrow().clone()
    }

    fn clipboard(&self) -> Option<Rc<dyn ClipboardPort>> {
        Some(Rc::new(BusClipboard {
            state: Rc::clone(&self.state),
        }))
    }

    fn menu(&self) -> MenuSnapshot {
        // The shell answers this from its own main loop, so the reply is as
        // cheap as a round trip; an error is the launcher's named empty state.
        match self.state.bus.request("menu.snapshot", empty_params()) {
            Ok(result) => decode_menu(&result),
            Err(_) => MenuSnapshot::default(),
        }
    }

    fn activate_menu(&self, id: usize) {
        let params = Json::object_of(vec![("id", Json::from(id))]);

        self.state.bus.perform("menu.activate", params);
    }
}

/// The clipboard history the shell owns, seen through the bus.
struct BusClipboard {
    state: Rc<HostState>,
}

impl ClipboardPort for BusClipboard {
    fn rows(&self) -> Vec<ClipboardRow> {
        match self.state.bus.request("clipboard.rows", empty_params()) {
            Ok(result) => decode_rows(&result),
            Err(_) => Vec::new(),
        }
    }

    fn status(&self) -> ClipboardStatus {
        match self.state.bus.request("clipboard.status", empty_params()) {
            Ok(result) => {
                if result.get_bool("paused", false) {
                    ClipboardStatus::Paused
                } else {
                    ClipboardStatus::Ready
                }
            }
            // No bus, or a shell without the service: the launcher has a name
            // for that state, and it is not a panic.
            Err(_) => ClipboardStatus::Unavailable,
        }
    }

    fn copy(&self, text: &str) -> bool {
        self.state.bus.perform(
            "clipboard.copy",
            Json::object_of(vec![("text", Json::from(text))]),
        )
    }

    fn restore(&self, id: &str) -> bool {
        self.row_call("clipboard.restore", id)
    }

    fn toggle_pin(&self, id: &str) -> bool {
        self.row_call("clipboard.pin", id)
    }

    fn remove(&self, id: &str) -> bool {
        self.row_call("clipboard.remove", id)
    }

    fn undo_remove(&self) -> bool {
        self.state.bus.perform("clipboard.undo", empty_params())
    }

    fn watch(&self, callback: Rc<dyn Fn()>) -> Box<dyn Any> {
        self.state.watchers.borrow_mut().push(Rc::clone(&callback));

        // The launcher keeps this alive and drops it to unsubscribe, so the
        // subscription is a value with a destructor rather than a bare unit.
        Box::new(Subscription {
            state: Rc::clone(&self.state),
            callback,
        })
    }
}

impl BusClipboard {
    /// The four clipboard methods that name one row.
    fn row_call(&self, method: &str, id: &str) -> bool {
        let params = Json::object_of(vec![("id", Json::from(id))]);

        self.state.bus.perform(method, params)
    }
}

/// A live clipboard subscription: dropping it removes the callback.
struct Subscription {
    state: Rc<HostState>,
    callback: Rc<dyn Fn()>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.state
            .watchers
            .borrow_mut()
            .retain(|watcher| !Rc::ptr_eq(watcher, &self.callback));
    }
}

/// The empty `params` object: the protocol requires an object when the key is
/// present, and a method without arguments still takes one.
fn empty_params() -> Json {
    Json::Object(Vec::new())
}

/// `{app_name, rows:[{id,label,path,accel}]}`, as the shell answers
/// `menu.snapshot`.
fn decode_menu(value: &Json) -> MenuSnapshot {
    let app_name = value.get_str("app_name").unwrap_or_default().to_owned();
    let rows = value
        .get("rows")
        .and_then(Json::array)
        .map(|rows| rows.iter().filter_map(decode_menu_row).collect())
        .unwrap_or_default();

    MenuSnapshot { app_name, rows }
}

fn decode_menu_row(value: &Json) -> Option<MenuRow> {
    Some(MenuRow {
        id: index(value.get("id"))?,
        label: value.get_str("label").unwrap_or_default().to_owned(),
        path: value.get_str("path").unwrap_or_default().to_owned(),
        accel: value.get_str("accel").map(str::to_owned),
    })
}

/// `{rows:[{id,label,detail,pinned}]}`, as the shell answers `clipboard.rows`.
/// The rows carry text only: a preview is not on the bus yet, so a row paints
/// its label like every other one.
fn decode_rows(value: &Json) -> Vec<ClipboardRow> {
    value
        .get("rows")
        .and_then(Json::array)
        .map(|rows| rows.iter().filter_map(decode_row).collect())
        .unwrap_or_default()
}

fn decode_row(value: &Json) -> Option<ClipboardRow> {
    Some(ClipboardRow {
        id: value.get_str("id")?.to_owned(),
        label: value.get_str("label").unwrap_or_default().to_owned(),
        detail: value.get_str("detail").unwrap_or_default().to_owned(),
        preview: None,
        pinned: value.get_bool("pinned", false),
    })
}

/// A JSON number as an index: a whole, non-negative one, or nothing.
fn index(value: Option<&Json>) -> Option<usize> {
    let number = value.and_then(Json::as_f64)?;

    if number.is_finite() && number >= 0.0 && number.fract() == 0.0 {
        Some(number as usize)
    } else {
        None
    }
}

/// One invocation of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Options {
    bus: PathBuf,
    settings: PathBuf,
    config: PathBuf,
    mode: Option<String>,
    menu: Option<String>,
    session_menu: bool,
}

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Startup {
    Run(Options),
    /// Print the settings this launcher resolves and exit, without a display.
    PrintStyle(Options),
    Help,
    Version,
}

impl Options {
    fn parse(arguments: &[String]) -> Result<Startup, String> {
        let runtime = runtime_directory();
        let mut bus = None;
        let mut snapshot = None;
        let mut scheme = None;
        let mut mode = None;
        let mut menu = None;
        let mut session_menu = false;
        let mut print_style = false;
        let mut index = 0;

        while let Some(argument) = arguments.get(index) {
            index += 1;

            match argument.as_str() {
                "--bus" => bus = Some(value(arguments, &mut index, "--bus")?),
                "--settings" => snapshot = Some(value(arguments, &mut index, "--settings")?),
                "--config" => scheme = Some(value(arguments, &mut index, "--config")?),
                "--mode" => mode = Some(value(arguments, &mut index, "--mode")?),
                "--menu" => menu = Some(value(arguments, &mut index, "--menu")?),
                "--session-menu" => session_menu = true,
                "--print-style" => print_style = true,
                "--version" | "-V" => return Ok(Startup::Version),
                "--help" | "-h" => return Ok(Startup::Help),
                other => return Err(format!("unknown option {other:?}")),
            }
        }

        // A shell passes both paths; a session that starts the launcher for its
        // own settings file passes neither, and reads the snapshot the shell
        // would have written and the settings file beside the user's config.
        let options = Options {
            bus: bus
                .map(PathBuf::from)
                .unwrap_or_else(|| runtime.join("bus.sock")),
            settings: snapshot
                .map(PathBuf::from)
                .unwrap_or_else(|| runtime.join("launcher.json")),
            config: scheme
                .map(PathBuf::from)
                .unwrap_or_else(settings::default_config_path),
            mode,
            menu,
            session_menu,
        };

        Ok(if print_style {
            Startup::PrintStyle(options)
        } else {
            Startup::Run(options)
        })
    }
}

/// The directory the shell keeps its socket and its snapshots in.  The three
/// spellings are the ones the shell itself tries, in the same order, so a
/// launcher started by hand reads the same files the running shell wrote.
fn runtime_directory() -> PathBuf {
    if let Some(value) = std::env::var_os("WHELK_RUNTIME_DIR") {
        return PathBuf::from(value);
    }

    if let Some(value) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(value).join("whelk");
    }

    let temporary = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    // SAFETY: `geteuid` takes no arguments and cannot fail.
    let uid = unsafe { libc::geteuid() };

    temporary.join(format!("whelk-{uid}"))
}

fn value(arguments: &[String], index: &mut usize, option: &str) -> Result<String, String> {
    let Some(value) = arguments.get(*index) else {
        return Err(format!("{option} needs a value"));
    };

    *index += 1;

    Ok(value.clone())
}
