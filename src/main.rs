// hittir -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The `hittir` program.
//!
//! There is no shell behind this launcher any more.  The program reads its own
//! settings -- its Scheme file, or a snapshot a shell wrote before it was
//! deleted -- draws its own card, asks `cliphist` for clipboard history
//! ([`hittir::cliphist`]) and runs the programs its actions name itself
//! ([`hittir::actions`]).  Nothing of it talks to a control socket: there is no
//! bus, no reconnection, and no event loop kept alive for one.
//!
//! It is started per use -- `hittir --mode app`, `hittir --menu ...` -- or
//! resident.  A per-use process quits when its card is dismissed; a resident
//! one stays hidden, picks up a save to its settings file, and waits to be
//! asked.  Both exit cleanly on `SIGTERM`.
//!
//! The focused application's menu snapshot is the one thing without a producer:
//! the shell used to serve it and there is no shell, so [`Host::menu`] answers
//! an empty snapshot and menu-item mode shows its named empty state.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;
use std::thread;

use gtk::prelude::*;
use gtk4 as gtk;

use hittir::Launcher;
use hittir::actions;
use hittir::cliphist::Cliphist;
use hittir::document::{self, LauncherDocument};
use hittir::host::{ClipboardPort, LauncherHost, MenuSnapshot};
use hittir::launcher;
use hittir::launcherkeys::LauncherKeys;
use hittir::settings::{self, Settings};

/// The application id.  Hittir runs beside the session rather than as part of a
/// shell, so the id names this program and not a shell.
const APPLICATION_ID: &str = "org.hittir.Hittir";

const USAGE: &str = "\
Usage: hittir [OPTIONS]

  --config FILE      the launcher's own Scheme settings
                     (default: $XDG_CONFIG_HOME/hittir/settings.scm)
  --settings FILE    a snapshot a shell wrote (launcher.json); when it exists
                     it wins over the settings file
                     (default: $WHELK_RUNTIME_DIR/launcher.json, or
                     $XDG_RUNTIME_DIR/hittir/launcher.json)
  --mode MODE        open the overlay in MODE at startup
  --menu COMMAND     open the menu rows COMMAND lists
  --session-menu     open the built-in session menu
  --launcher, -l     open the overlay in its default mode
  --lock             start a lock screen (hasp --lock)
  --open-settings    open hittir's settings file in $EDITOR, else xdg-open
  --notifications, -n
                     ask chime to open or close the notification centre
  --night-light      ask dusk to flip its night light
  --print-style      print the settings this launcher resolved and exit,
                     without needing a display
  --check-config     read the --config settings file and report what it
                     cannot use; exits unsuccessfully when there is a finding
  --dump-default-config
                     print a complete settings file that describes the
                     defaults and exit, without a display or Guile
  --version          print the version and exit
  --help             print this help and exit

The settings come from the first source that exists: the --settings snapshot,
else the --config Scheme file, else the built-in defaults.

With no --mode, --menu, --session-menu or --launcher the overlay stays hidden
and the process stays resident: it reloads its settings when the file is saved
and exits on SIGTERM.  With one of them it is started for that use and quits
when the card is dismissed.

Clipboard history is cliphist's and the clipboard is wl-clipboard's: nothing
here needs cliphist, and without it clipboard mode says so.  The lock screen,
the notifications and the night light are separate programs, started by name
and never linked.
";

thread_local! {
    /// What the settings watch needs to touch: the host to hand the new
    /// stylesheet to, and the paths to read again.
    static RUNTIME: RefCell<Option<Rc<Runtime>>> = const { RefCell::new(None) };
}

/// Whether the GTK main loop is running.  A signal that arrives before it starts
/// -- in the middle of `--print-style`, say -- has no loop to ask to quit, and
/// ends the process directly instead of being swallowed.
static LOOP_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn main() -> ExitCode {
    // First, before anything creates a thread: the mask is inherited, so this
    // has to be the main thread's first act.
    watch_signals();

    let arguments: Vec<String> = std::env::args().skip(1).collect();

    match Options::parse(&arguments) {
        Ok(Startup::Help) => {
            print!("{USAGE}");

            ExitCode::SUCCESS
        }
        Ok(Startup::Version) => {
            println!("hittir {}", hittir::VERSION);

            ExitCode::SUCCESS
        }
        Ok(Startup::Action(verb, options)) => action(verb, &options),
        Ok(Startup::Run(options)) => run(options),
        Ok(Startup::PrintStyle(options)) => match print_style(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("hittir: {message}");

                ExitCode::FAILURE
            }
        },
        Ok(Startup::CheckConfig(options)) => check_config(&options),
        Ok(Startup::DumpConfig) => {
            print!("{}", settings::default_config_source());

            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("hittir: {message}");
            eprint!("{USAGE}");

            ExitCode::FAILURE
        }
    }
}

/// The verbs that used to be a message to the shell, now one program each.
///
/// None of them needs a display, Guile or a settings file: a lock screen asked
/// for by a keybinding must not wait for the launcher to start drawing.
fn action(verb: Verb, options: &Options) -> ExitCode {
    let result = match verb {
        Verb::Lock => actions::lock(),
        Verb::Settings => actions::open_settings(&options.config),
        Verb::Notifications => actions::notifications(),
        Verb::NightLight => actions::night_light(),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("hittir: {message}");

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
            eprintln!("hittir: {error}");

            None
        }
    };
    let application = gtk::Application::builder()
        .application_id(APPLICATION_ID)
        // A launcher started per use must draw its own card: GApplication's
        // usual "hand this invocation to the instance that is already running"
        // would drop the `--mode` a second start was made for, and would need a
        // socket this program no longer has.
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    let startup = options.clone();
    let activation = guile.clone();

    application.connect_activate(move |application| {
        start(application, startup.clone(), activation.clone())
    });

    // A resident launcher has no card on screen to keep it alive, so the
    // application is held until a signal ends it.  One started for a mode is
    // held by its card, and quits when that card is dismissed.
    let _hold = (!options.resident()).then(|| application.hold());
    // The process name only: our own options are parsed above, and handing them
    // to GApplication would make it refuse them.
    let program = std::env::args()
        .next()
        .unwrap_or_else(|| "hittir".to_owned());

    LOOP_RUNNING.store(true, std::sync::atomic::Ordering::SeqCst);

    let code = application.run_with_args(&[program]);

    LOOP_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);

    ExitCode::from(code.get())
}

/// Exit cleanly on `SIGTERM` and `SIGINT`.
///
/// A launcher started per use is killed by whatever started it, and one that
/// died inside a signal handler would leave its layer surface behind; this asks
/// the main loop to quit instead, which destroys the card and returns from
/// [`run`].  The signals are blocked in the main thread as the first thing the
/// process does, so every thread it later creates inherits the mask and only the
/// one below receives them.
///
/// The application is looked up inside the queued callback rather than captured:
/// a `gtk::Application` is not `Send`, and the default application is the one
/// this process created.  A run with no main loop at all -- `--print-style` in
/// the middle of a signal -- exits with success rather than swallowing the
/// signal.
fn watch_signals() {
    let context = gtk::glib::MainContext::default();
    // SAFETY: `sigemptyset` and `sigaddset` write the set they are given and
    // nothing else, and `sigwait` writes the `c_int` it is given.  Both are
    // called with valid pointers, and the mask is set before any thread that
    // could want a different one is created.
    let set = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();

        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGTERM);
        libc::sigaddset(&mut set, libc::SIGINT);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());

        set
    };

    thread::spawn(move || {
        let mut signal: libc::c_int = 0;

        // SAFETY: the set is the one blocked above; the call blocks until one
        // of its signals arrives and writes it to `signal`.
        if unsafe { libc::sigwait(&set, &mut signal) } != 0 {
            return;
        }

        if !LOOP_RUNNING.load(std::sync::atomic::Ordering::SeqCst) {
            std::process::exit(0);
        }

        context.invoke(|| {
            if let Some(application) = gtk::gio::Application::default() {
                application.quit();
            }
        });
    });
}

/// Build the overlay from the settings this launcher resolves.
fn start(application: &gtk::Application, options: Options, guile: Option<Rc<Settings>>) {
    let source = match source(&options.settings, &options.config, guile.as_deref()) {
        Ok(source) => source,
        Err(message) => {
            // A snapshot or a settings file that cannot be read is reported and
            // drawn around: a settings file is re-read when it is saved, and a
            // shell that is still installed writes a new snapshot on its next
            // reload.  Exiting here would leave the user with no launcher for a
            // file that is about to be replaced.
            eprintln!("hittir: {message}; the launcher draws its defaults");

            Source::defaults()
        }
    };

    report(&source.diagnostics);

    let host = Host::new(&source.document.host_css);
    let launcher = Launcher::new(application, &source.document.style, host.clone());

    if let Some(mode) = source.default_mode.as_deref() {
        launcher.set_default_mode(mode);
    }

    Launcher::install(Some(launcher.clone()));

    let runtime = Rc::new(Runtime {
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

    // Started for one use: the card is the whole of the reason this process
    // exists, so closing it ends the process.  A resident launcher keeps its
    // card and waits for the next request.
    if options.per_use() {
        let application = application.clone();

        launcher.set_on_hide(move || application.quit());
    }

    // The startup argument wins: a program started for `--menu "foo"` is being
    // asked to open that menu, not to wait for a request it will never get.
    if let Some(command) = options.menu.as_deref() {
        launcher.show_menu(command);
    } else if options.session_menu {
        launcher.show_session_menu();
    } else if let Some(mode) = options.mode.as_deref() {
        launcher.show(Some(mode));
    } else if options.launcher {
        launcher.show(None);
    }
}

/// What this launcher draws, and where it read it.
struct Source {
    document: LauncherDocument,
    /// The mode the configuration chose, when it chose one.
    default_mode: Option<String>,
    /// What the file said that the launcher could not use.  A clean file has
    /// none; a file with a typo says so on stderr and still draws.
    diagnostics: Vec<String>,
    /// The file the card came from, for `--print-style`.
    description: String,
}

impl Source {
    fn defaults() -> Self {
        Self {
            document: settings::default_document(),
            default_mode: None,
            diagnostics: Vec::new(),
            description: "defaults".to_owned(),
        }
    }
}

/// Print findings the way a launcher reports a problem: one line each, on
/// standard error, so a card that is still drawn does not hide them.
fn report(diagnostics: &[String]) {
    for diagnostic in diagnostics {
        eprintln!("hittir: {diagnostic}");
    }
}

/// Where this launcher's settings come from: a snapshot when the file exists,
/// the launcher's own Scheme otherwise, and the built-in defaults when neither
/// does.
///
/// A snapshot wins, because a shell that wrote one evaluated the same file and
/// applied the user's overrides to it.  `--settings` is still accepted for that
/// reason: a snapshot is a settings source, not a shell protocol.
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
            diagnostics: Vec::new(),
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

    let loaded = guile.read(config_path)?;
    let default_mode = guile.default_mode();

    Ok(Source {
        document: loaded.document,
        default_mode,
        diagnostics: loaded.diagnostics,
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

    // These are the values the card is drawn with, not the raw numbers the file
    // asked for: `--check-config` names the differences, and a consultation
    // that answered 900 for a 500-row card would be answering a question nobody
    // asked.  The compositor-only effects stay as written, because this
    // program does not draw them at all.  `margin` also stays as configured:
    // it is measured against the output the card opens on, and this mode has
    // no output to measure against.
    let keys = LauncherKeys::default();
    let built_in_mode = keys.default_mode();
    let configured_mode = source.default_mode.as_deref().unwrap_or(built_in_mode);
    let default_mode = if LauncherKeys::is_mode(configured_mode) {
        configured_mode
    } else {
        built_in_mode
    };

    report(&source.diagnostics);
    println!("source: {}", source.description);
    println!(
        "width: {}",
        launcher::clamp_width(style.behaviour.settings.width)
    );
    println!(
        "height: {}",
        launcher::clamp_height(style.behaviour.settings.height)
    );
    println!(
        "icon-size: {}",
        launcher::clamp_icon_size(style.behaviour.settings.icon_size)
    );
    println!(
        "font-scale: {}",
        launcher::clamp_font_scale(style.behaviour.settings.font_scale)
    );
    println!("default-mode: {default_mode}");
    println!("foreground: {}", optional(&style.appearance.foreground));
    println!("background: {}", optional(&style.appearance.background));
    println!("accent: {}", optional(&style.appearance.accent));
    println!("border-color: {}", optional(&style.appearance.border_color));
    println!("radius: {}", style.card_radius());
    println!("opacity: {}", style.appearance.opacity.clamp(0.0, 1.0));
    println!("blur: {}", style.appearance.blur);
    println!("shine: {}", style.appearance.shine);
    println!("reflection: {}", style.appearance.reflection);
    println!("flare: {}", style.appearance.flare);
    println!("font: {}", optional(&style.appearance.font));
    println!("font-size: {}", optional(&style.appearance.font_size));
    println!("icon-font: {}", optional(&style.appearance.icon_font));
    println!("css: {}", optional(&style.appearance.css));
    println!("anchor: {}", style.behaviour.anchor.name());
    println!("margin: {}", style.behaviour.margin.max(0));
    println!(
        "result-limit: {}",
        launcher::clamp_result_limit(style.behaviour.result_limit)
    );
    println!(
        "app-limit: {}",
        launcher::clamp_app_limit(style.behaviour.app_limit)
    );
    println!("web-search: {}", optional(&style.behaviour.web_search));
    println!("terminal: {}", optional(&style.behaviour.terminal));
    println!("prefixes: {}", prefixes_line(&style.behaviour.prefixes));

    Ok(())
}

/// The mode-prefix map the way `--print-style` writes one: `-` for the built-in
/// map, `mode=prefix` pairs otherwise, and an empty line when every prefix is
/// disabled.
fn prefixes_line(prefixes: &Option<Vec<(String, String)>>) -> String {
    match prefixes {
        None => "-".to_owned(),
        Some(entries) => entries
            .iter()
            .map(|(mode, prefix)| format!("{mode}={prefix}"))
            .collect::<Vec<_>>()
            .join(","),
    }
}

/// `--check-config`: read the settings file the way the launcher does, print
/// every finding, and answer a failed exit status when there is one.  A typo in
/// a key is otherwise invisible -- the launcher ignores what it does not know --
/// and this is the mode that makes it loud.
fn check_config(options: &Options) -> ExitCode {
    let path = &options.config;

    if !path.is_file() {
        eprintln!("hittir: no settings file at {}", path.display());

        return ExitCode::FAILURE;
    }

    let guile = match Settings::open() {
        Ok(guile) => guile,
        Err(message) => {
            eprintln!("hittir: {message}");

            return ExitCode::FAILURE;
        }
    };

    match guile.read(path) {
        Ok(loaded) => {
            for diagnostic in &loaded.diagnostics {
                println!("{diagnostic}");
            }

            if loaded.diagnostics.is_empty() {
                println!("ok: {} has no findings", path.display());

                ExitCode::SUCCESS
            } else {
                eprintln!(
                    "hittir: {} finding(s) in {}",
                    loaded.diagnostics.len(),
                    path.display()
                );

                ExitCode::FAILURE
            }
        }
        Err(message) => {
            eprintln!("hittir: {message}");

            ExitCode::FAILURE
        }
    }
}

/// An optional value the way `--print-style` writes one: `-` for a key the
/// settings file left unset.
fn optional(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("-")
}

/// What the settings watch needs, once the launcher is drawing.
struct Runtime {
    host: Rc<Host>,
    settings: PathBuf,
    config: PathBuf,
    /// The Guile runtime, created once on the main thread.  `None` when Guile
    /// could not start; the launcher then draws a snapshot or its defaults.
    guile: Option<Rc<Settings>>,
    /// The settings file's own watch, so a resident launcher picks up a save
    /// without being told.  Dropping the monitor stops the watch.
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
                    "hittir: cannot watch {}: {error}; a save needs a restart",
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
                report(&source.diagnostics);
                self.host.set_css(source.document.host_css);

                if let Some(launcher) = Launcher::current() {
                    launcher.set_style(&source.document.style);

                    if let Some(mode) = source.default_mode.as_deref() {
                        launcher.set_default_mode(mode);
                    }
                }
            }
            Err(message) => eprintln!("hittir: {message}; the launcher keeps what it has"),
        }
    }
}

/// The host: what the launcher cannot own, answered here.
///
/// The stylesheet and the clipboard history are this program's own now.  The
/// menus are not: the focused application's menu tree was a shell's, served
/// over the control bus, and with the bus gone there is no producer -- so the
/// snapshot is empty, the launcher paints its named empty state for menu mode,
/// and `activate_menu` has nothing to activate.
struct Host {
    state: Rc<HostState>,
}

struct HostState {
    /// The stylesheet the settings carried, replaced when a new one arrives.
    css: RefCell<String>,
}

impl Host {
    fn new(host_css: &str) -> Rc<Self> {
        Rc::new(Self {
            state: Rc::new(HostState {
                css: RefCell::new(host_css.to_owned()),
            }),
        })
    }

    fn set_css(&self, css: String) {
        *self.state.css.borrow_mut() = css;
    }
}

impl LauncherHost for Host {
    fn css(&self, _appearance: &hittir::style::Appearance, _widget_id: &str) -> String {
        // The stylesheet is generated from the settings this program read --
        // the palette, the blur and the layer rule are all in one process now --
        // and it travels here so the card is repainted from one string.
        self.state.css.borrow().clone()
    }

    fn clipboard(&self) -> Option<Rc<dyn ClipboardPort>> {
        // Always a service: whether `cliphist` and `wl-copy` are installed is
        // the port's own status, and an absent pair is a named empty state
        // rather than no service at all.
        Some(Cliphist::new())
    }

    fn menu(&self) -> MenuSnapshot {
        MenuSnapshot::default()
    }

    fn activate_menu(&self, _id: usize) {}
}

/// One invocation of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Options {
    settings: PathBuf,
    config: PathBuf,
    mode: Option<String>,
    menu: Option<String>,
    session_menu: bool,
    /// `--launcher`: open the overlay in its default mode.
    launcher: bool,
    /// `--check-config`: read the settings file and report its findings.
    check_config: bool,
}

impl Options {
    /// Whether this process exists for one card only: started for a mode, a
    /// menu or the launcher itself, it quits when that card is dismissed.
    fn per_use(&self) -> bool {
        self.mode.is_some() || self.menu.is_some() || self.session_menu || self.launcher
    }

    fn resident(&self) -> bool {
        !self.per_use()
    }

    fn parse(arguments: &[String]) -> Result<Startup, String> {
        let runtime = runtime_directory();
        let mut snapshot = None;
        let mut scheme = None;
        let mut mode = None;
        let mut menu = None;
        let mut session_menu = false;
        let mut launcher = false;
        let mut print_style = false;
        let mut check_config = false;
        let mut dump_default_config = false;
        let mut verb: Option<Verb> = None;
        let mut index = 0;

        while let Some(argument) = arguments.get(index) {
            index += 1;

            match argument.as_str() {
                "--settings" => snapshot = Some(value(arguments, &mut index, "--settings")?),
                "--config" => scheme = Some(value(arguments, &mut index, "--config")?),
                "--mode" => mode = Some(value(arguments, &mut index, "--mode")?),
                "--menu" => menu = Some(value(arguments, &mut index, "--menu")?),
                "--session-menu" => session_menu = true,
                "--launcher" | "-l" => launcher = true,
                "--lock" => choose(&mut verb, Verb::Lock, argument)?,
                "--open-settings" => choose(&mut verb, Verb::Settings, argument)?,
                "--notifications" | "-n" => choose(&mut verb, Verb::Notifications, argument)?,
                "--night-light" => choose(&mut verb, Verb::NightLight, argument)?,
                "--print-style" => print_style = true,
                "--check-config" => check_config = true,
                "--dump-default-config" => dump_default_config = true,
                "--version" | "-V" => return Ok(Startup::Version),
                "--help" | "-h" => return Ok(Startup::Help),
                other => return Err(format!("unknown option {other:?}")),
            }
        }

        // A session that starts the launcher for its own settings file passes
        // neither path, and reads the snapshot a shell would have written and
        // the settings file beside the user's config.
        let options = Options {
            settings: snapshot
                .map(PathBuf::from)
                .unwrap_or_else(|| runtime.join("launcher.json")),
            config: scheme
                .map(PathBuf::from)
                .unwrap_or_else(settings::default_config_path),
            mode,
            menu,
            session_menu,
            launcher,
            check_config,
        };

        Ok(match verb {
            Some(verb) => Startup::Action(verb, options),
            None if dump_default_config => Startup::DumpConfig,
            None if check_config => Startup::CheckConfig(options),
            None if print_style => Startup::PrintStyle(options),
            None => Startup::Run(options),
        })
    }
}

/// What the command line asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Startup {
    Run(Options),
    /// Print the settings this launcher resolves and exit, without a display.
    PrintStyle(Options),
    /// Report what the settings file says that this launcher cannot use.
    CheckConfig(Options),
    /// Print a complete settings file that describes the defaults.
    DumpConfig,
    /// Run one program and exit: a lock screen, the settings file, the
    /// notification centre or the night light.
    Action(Verb, Options),
    Help,
    Version,
}

/// The verbs that were the shell's and are now programs hittir starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verb {
    Lock,
    Settings,
    Notifications,
    NightLight,
}

/// Remember `verb`, refusing a second one: `hittir --lock --night-light` has no
/// one answer, and silently doing one of them would be worse than saying so.
fn choose(slot: &mut Option<Verb>, verb: Verb, option: &str) -> Result<(), String> {
    if let Some(other) = slot {
        return Err(format!(
            "{option} and {} are two actions; name one",
            other.name()
        ));
    }

    *slot = Some(verb);

    Ok(())
}

impl Verb {
    fn name(self) -> &'static str {
        match self {
            Self::Lock => "--lock",
            Self::Settings => "--open-settings",
            Self::Notifications => "--notifications",
            Self::NightLight => "--night-light",
        }
    }
}

/// The directory a shell would keep its snapshots in.  The three spellings are
/// the ones WheLK itself tries, in the same order, so a launcher started by
/// hand reads the same snapshot the running shell wrote.
fn runtime_directory() -> PathBuf {
    if let Some(value) = std::env::var_os("HITTIR_RUNTIME_DIR") {
        return PathBuf::from(value);
    }

    if let Some(value) = std::env::var_os("XDG_RUNTIME_DIR") {
        return PathBuf::from(value).join("hittir");
    }

    let temporary = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));

    // SAFETY: `geteuid` takes no arguments and cannot fail.
    let uid = unsafe { libc::geteuid() };

    temporary.join(format!("hittir-{uid}"))
}

fn value(arguments: &[String], index: &mut usize, option: &str) -> Result<String, String> {
    let Some(value) = arguments.get(*index) else {
        return Err(format!("{option} needs a value"));
    };

    *index += 1;

    Ok(value.clone())
}
