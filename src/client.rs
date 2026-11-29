// flit -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The control bus, client side.
//!
//! The shell owns the configuration, the clipboard and the focused
//! application's menus; this program draws a card and asks.  `docs/ipc.org` in
//! the shell's tree is the contract: one JSON object per line over a Unix
//! domain socket, a request with an `id` and a reply that echoes it, and events
//! that may arrive while a reply is still outstanding.
//!
//! A socket is not a function call.  The shell may be restarting, and a surface
//! that panicked because its peer had gone would take the session's launcher
//! with it, so every failure here is a value: a request answers a [`BusError`],
//! the read loop retries with a short backoff, and a surface with no bus keeps
//! drawing its own named empty states.
//!
//! The read loop runs on its own thread.  A reply goes back to the caller
//! waiting on its `id` through a channel, an event goes to the sink the caller
//! installed, and the GTK main loop therefore never sits on a socket read: a
//! hidden launcher is a process asleep in `poll`, not one polling the shell.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use crate::json::Json;

/// The role a launcher announces in `hello`.  The shell addresses the events it
/// sends by it, and starts this program only when no launcher is connected.
pub const ROLE_LAUNCHER: &str = "launcher";

/// The event the sink receives when a connection has been made.
///
/// It is the client's own name, not the shell's: `hello` may answer with a
/// generation the surface has never seen, because the shell can restart while
/// the surface keeps drawing.  A surface that re-reads its snapshot on this
/// event cannot paint a snapshot nobody serves any more.
pub const CONNECTED: &str = "connected";

/// How long a request waits for a connection before it gives up.  The shell
/// creates the socket before it starts a surface, so this only covers the
/// moment a program was started by hand.
const CONNECT_WAIT: Duration = Duration::from_millis(500);

/// How long a request waits for its reply.  The shell answers from its own main
/// loop and gives up on itself first; this is the deadline for a shell that is
/// not answering at all.
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);

/// The first wait after a lost connection, doubled up to [`MAX_BACKOFF`].  A
/// shell that is restarting takes a moment, and a surface hammering a dead
/// socket would wake the machine for nothing.
const MIN_BACKOFF: Duration = Duration::from_millis(200);
const MAX_BACKOFF: Duration = Duration::from_secs(2);

/// How long the read loop blocks before it checks that anyone still wants it.
/// This is not a poll of the shell: a frame that arrived half-read stays in the
/// buffer and the loop continues where it stopped.
const READ_POLL: Duration = Duration::from_secs(1);

/// Where the shell's events go.  The sink runs on the read thread, so a caller
/// that owns widgets hands the event to the main loop instead of painting from
/// here.
pub type Sink = Arc<dyn Fn(Event) + Send + Sync + 'static>;

/// Why a request has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BusError {
    pub message: String,
}

impl BusError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for BusError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for BusError {}

/// One frame the shell pushed, without its transport.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub data: Json,
}

/// The connection to the shell, shared by everything that asks it something.
///
/// Cloning is cheap and lands on the same connection: the launcher's clipboard
/// port, its menu snapshot and the event dispatcher are one client, because the
/// shell addresses a role once and a second connection would be a second
/// launcher as far as it could tell.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Shared>,
}

struct Shared {
    path: PathBuf,
    role: String,
    sink: Sink,
    next_id: AtomicU64,
    state: Mutex<State>,
    /// Signalled when a connection appears or goes away, so a request made
    /// before the socket exists waits instead of failing.
    ready: Condvar,
}

#[derive(Default)]
struct State {
    writer: Option<UnixStream>,
    pending: HashMap<u64, Sender<Answer>>,
    /// The id of the `hello` this connection sent.  Its reply has no caller: it
    /// is the client's own handshake, and it is turned into a [`CONNECTED`]
    /// event rather than dropped.
    hello: Option<u64>,
}

enum Answer {
    Ok(Json),
    Error(String),
}

impl Client {
    /// Connect to `path` in the background and announce `role`.
    ///
    /// This returns before the socket is reachable: the read thread connects,
    /// greets, and keeps reconnecting for as long as the client lives.  Events
    /// are handed to `sink` from that thread.
    pub fn connect(
        path: impl Into<PathBuf>,
        role: &str,
        sink: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let inner = Arc::new(Shared {
            path: path.into(),
            role: role.to_owned(),
            sink: Arc::new(sink),
            next_id: AtomicU64::new(0),
            state: Mutex::new(State::default()),
            ready: Condvar::new(),
        });
        let weak = Arc::downgrade(&inner);

        let spawned = thread::Builder::new()
            .name("flit-bus".to_owned())
            .spawn(move || read_loop(weak));

        if let Err(error) = spawned {
            // Without the thread nothing would ever connect; say so once and
            // let every later request answer "not connected".
            eprintln!(
                "flit: could not start the bus reader for {}: {error}",
                inner.path.display()
            );
        }

        Self { inner }
    }

    /// The socket this client talks to.
    pub fn path(&self) -> &std::path::Path {
        &self.inner.path
    }

    /// Send one request and wait for its reply.
    ///
    /// An event that arrives first is dispatched and the wait continues: the
    /// shape of a frame decides what it is, never its order.
    pub fn request(&self, method: &str, params: Json) -> Result<Json, BusError> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let frame = Json::object_of(vec![
            ("id", Json::from(id)),
            ("method", Json::from(method)),
            ("params", params),
        ])
        .line();
        let (sender, receiver) = mpsc::channel();

        {
            let mut state = self.inner.lock();
            let deadline = Instant::now() + CONNECT_WAIT;

            while state.writer.is_none() {
                let remaining = deadline.saturating_duration_since(Instant::now());

                if remaining.is_zero() {
                    break;
                }

                state = self.inner.wait(state, remaining);
            }

            if state.writer.is_none() {
                return Err(BusError::new(format!(
                    "the control bus at {} is not connected",
                    self.inner.path.display()
                )));
            }

            let written = state.writer.as_mut().map(|writer| {
                writer
                    .write_all(frame.as_bytes())
                    .and_then(|()| writer.flush())
            });

            if let Some(Err(error)) = written {
                // The read thread sees the same failure and reconnects; the
                // caller gets a value, never a panic.
                return Err(BusError::new(format!(
                    "writing to the control bus failed: {error}"
                )));
            }

            state.pending.insert(id, sender);
        }

        match receiver.recv_timeout(REPLY_TIMEOUT) {
            Ok(Answer::Ok(result)) => Ok(result),
            Ok(Answer::Error(message)) => Err(BusError::new(message)),
            Err(_) => {
                self.inner.lock().pending.remove(&id);

                Err(BusError::new(format!(
                    "the shell did not answer {method:?} in time"
                )))
            }
        }
    }

    /// A request whose answer is not interesting: `preference.set`, a clipboard
    /// action, a menu activation.
    pub fn perform(&self, method: &str, params: Json) -> bool {
        match self.request(method, params) {
            Ok(_) => true,
            Err(error) => {
                eprintln!("flit: {error}");

                false
            }
        }
    }
}

impl Shared {
    /// The connection state.  A thread that panicked while holding the lock must
    /// not take the launcher down with it, so a poisoned lock is still used.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// [`Condvar::wait_timeout`], without a panic on a poisoned lock.
    fn wait<'a>(&self, state: MutexGuard<'a, State>, timeout: Duration) -> MutexGuard<'a, State> {
        match self.ready.wait_timeout(state, timeout) {
            Ok((state, _)) => state,
            Err(error) => error.into_inner().0,
        }
    }

    fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Forget the connection and fail everything waiting on it.
    ///
    /// A request that was written into a socket the shell has closed is lost
    /// with it; answering it with an error is what lets the caller draw the
    /// empty state instead of waiting out the reply deadline.
    fn disconnected(&self) {
        let mut state = self.lock();

        state.writer = None;
        state.hello = None;

        for (_, pending) in state.pending.drain() {
            let _ = pending.send(Answer::Error(
                "the control bus disconnected before it answered".to_owned(),
            ));
        }

        self.ready.notify_all();
    }
}

/// Connect, serve the connection until it ends, then back off and try again.
fn read_loop(weak: Weak<Shared>) {
    let mut backoff = MIN_BACKOFF;

    loop {
        // The client is gone: nothing can be answered and nothing is wanted.
        let Some(shared) = weak.upgrade() else {
            return;
        };

        let connected = serve(&shared);

        shared.disconnected();

        let wanted = Arc::strong_count(&shared) > 1;

        drop(shared);

        if !wanted {
            return;
        }

        if connected {
            backoff = MIN_BACKOFF;
        }

        thread::sleep(backoff);
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

/// One connection's worth of work: greet, then read frames until it ends.
/// Returns whether a connection was made at all, which decides the backoff.
fn serve(shared: &Arc<Shared>) -> bool {
    let Ok(stream) = UnixStream::connect(&shared.path) else {
        return false;
    };

    if stream.set_read_timeout(Some(READ_POLL)).is_err() {
        return false;
    }

    let Ok(mut writer) = stream.try_clone() else {
        return false;
    };

    let hello = shared.next_id();
    let greeting = Json::object_of(vec![
        ("id", Json::from(hello)),
        ("method", Json::from("hello")),
        (
            "params",
            Json::object_of(vec![("role", Json::from(shared.role.as_str()))]),
        ),
    ])
    .line();

    // The greeting goes out before the connection is published: a request that
    // slipped ahead of it would reach a shell that has not been told which role
    // is on this socket, and its events would go nowhere.
    if writer
        .write_all(greeting.as_bytes())
        .and_then(|()| writer.flush())
        .is_err()
    {
        return true;
    }

    {
        let mut state = shared.lock();

        state.writer = Some(writer);
        state.hello = Some(hello);
        shared.ready.notify_all();
    }

    let mut reader = BufReader::new(stream);
    // A frame can arrive in pieces, and a read timeout must not lose the
    // pieces that did: the line is only cleared once it is dispatched.
    let mut line = String::new();

    loop {
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let frame = line.trim_end_matches(['\n', '\r']);

                if !frame.is_empty() {
                    dispatch(shared, frame);
                }

                line.clear();
            }
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                // Keep any half-read frame, and stop once nobody is listening.
                if Arc::strong_count(shared) <= 1 {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    true
}

/// One frame, routed by its shape: an `event` is a push, an `id` is a reply.
fn dispatch(shared: &Shared, frame: &str) {
    // A frame this reader cannot parse is dropped: the next one starts on a
    // fresh line, and a surface does not stop drawing over one bad message.
    let Ok(value) = Json::parse(frame) else {
        return;
    };

    if let Some(name) = value.get_str("event") {
        let data = value.get("data").cloned().unwrap_or(Json::Null);

        (shared.sink)(Event {
            name: name.to_owned(),
            data,
        });

        return;
    }

    let Some(id) = value.get("id").and_then(|id| id.as_f64()).and_then(as_id) else {
        // A reply with no id has nobody waiting for it.
        return;
    };

    let answer = match value.get("ok").and_then(Json::as_bool) {
        Some(true) => Answer::Ok(value.get("result").cloned().unwrap_or(Json::Null)),
        Some(false) => Answer::Error(
            value
                .get_str("error")
                .unwrap_or("the shell refused the request")
                .to_owned(),
        ),
        None => Answer::Error("the shell sent a reply without 'ok'".to_owned()),
    };

    let waiter = {
        let mut state = shared.lock();

        if state.hello == Some(id) {
            state.hello = None;

            drop(state);

            let data = match answer {
                Answer::Ok(result) => result,
                Answer::Error(message) => Json::object_of(vec![("error", Json::from(message))]),
            };

            (shared.sink)(Event {
                name: CONNECTED.to_owned(),
                data,
            });

            return;
        }

        state.pending.remove(&id)
    };

    if let Some(waiter) = waiter {
        let _ = waiter.send(answer);
    }
}

/// A JSON number as a frame id: a non-negative whole number, or nothing.
fn as_id(number: f64) -> Option<u64> {
    if number.is_finite() && number >= 0.0 && number.fract() == 0.0 {
        Some(number as u64)
    } else {
        None
    }
}
