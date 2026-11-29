// flit -- a launcher overlay for GTK4 Wayland shells
//
// SPDX-License-Identifier: MIT
// Copyright © Josep Bigorra <jjbigorra@gmail.com>

//! The control bus against a real socket: a fake shell in a temporary runtime
//! directory greets the launcher, answers a request, pushes an event, refuses
//! one, and goes away the way a restarting shell does.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use flit::client::{Client, Event};
use flit::json::Json;

/// A listener on `directory/bus.sock`, as the shell leaves it.
fn listener(directory: &tempfile::TempDir) -> (PathBuf, UnixListener) {
    let path = directory.path().join("bus.sock");
    let listener = UnixListener::bind(&path).expect("the socket is bound");

    (path, listener)
}

fn read_frame(reader: &mut BufReader<UnixStream>) -> Json {
    let mut line = String::new();

    reader.read_line(&mut line).expect("a frame arrives");

    assert!(!line.is_empty(), "the connection was closed");

    Json::parse(line.trim_end()).expect("the frame is JSON")
}

fn write_frame(stream: &mut UnixStream, frame: Json) {
    stream
        .write_all(frame.line().as_bytes())
        .expect("the frame is written");
    stream.flush().expect("the frame is flushed");
}

/// Answer `request` with `result`.
fn reply(stream: &mut UnixStream, request: &Json, result: Json) {
    let id = request.get("id").cloned().expect("a request carries an id");

    write_frame(
        stream,
        Json::object_of(vec![
            ("id", id),
            ("ok", Json::Bool(true)),
            ("result", result),
        ]),
    );
}

/// Answer `request` with the shell's reason for refusing it.
fn refuse(stream: &mut UnixStream, request: &Json, reason: &str) {
    let id = request.get("id").cloned().expect("a request carries an id");

    write_frame(
        stream,
        Json::object_of(vec![
            ("id", id),
            ("ok", Json::Bool(false)),
            ("error", Json::from(reason)),
        ]),
    );
}

/// Greet the launcher the way the shell does, and return its `hello`.
fn greet(stream: &mut UnixStream, reader: &mut BufReader<UnixStream>) -> Json {
    let hello = read_frame(reader);

    assert_eq!(hello.get_str("method"), Some("hello"));
    assert_eq!(
        hello
            .get("params")
            .and_then(|params| params.get_str("role")),
        Some("launcher")
    );
    reply(
        stream,
        &hello,
        Json::object_of(vec![("version", Json::from("0.59.0"))]),
    );

    hello
}

/// A client whose events land on a channel the test can wait on.
fn watched(path: &PathBuf) -> (Client, Receiver<Event>) {
    let (sender, receiver) = channel();
    // A `Sender` is not `Sync`, and the sink is called from the read thread, so
    // the channel is behind a lock.
    let sender = Mutex::new(sender);
    let client = Client::connect(path, "launcher", move |event| {
        if let Ok(sender) = sender.lock() {
            let _ = sender.send(event);
        }
    });

    (client, receiver)
}

fn empty() -> Json {
    Json::Object(Vec::new())
}

#[test]
fn an_event_between_a_request_and_its_reply_does_not_lose_the_reply() {
    let directory = tempfile::tempdir().expect("a temporary runtime directory");
    let (path, listener) = listener(&directory);

    let shell = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the launcher connects");
        let mut reader = BufReader::new(stream.try_clone().expect("a read half"));

        greet(&mut stream, &mut reader);

        let request = read_frame(&mut reader);

        assert_eq!(request.get_str("method"), Some("ping"));

        // The shell pushes while a reply is outstanding: a read loop dispatches
        // on the shape of a frame, never on its order.
        write_frame(
            &mut stream,
            Json::object_of(vec![
                ("event", Json::from("config-changed")),
                (
                    "data",
                    Json::object_of(vec![("generation", Json::from(4u64))]),
                ),
            ]),
        );
        reply(
            &mut stream,
            &request,
            Json::object_of(vec![("pong", Json::Bool(true))]),
        );
    });

    let (client, events) = watched(&path);
    let answer = client.request("ping", empty()).expect("the reply arrives");

    assert!(answer.get_bool("pong", false));

    let event = events
        .recv_timeout(Duration::from_secs(5))
        .expect("the event arrives");

    // The first event is the client's own `connected`, which is what a reconnect
    // sends; the shell's event follows it.
    let event = if event.name == flit::client::CONNECTED {
        events
            .recv_timeout(Duration::from_secs(5))
            .expect("the shell's event arrives")
    } else {
        event
    };

    assert_eq!(event.name, "config-changed");
    assert_eq!(event.data.get_number("generation", 0.0), 4.0);

    shell.join().expect("the fake shell finishes");
}

#[test]
fn a_refused_request_reports_the_shells_reason() {
    let directory = tempfile::tempdir().expect("a temporary runtime directory");
    let (path, listener) = listener(&directory);

    let shell = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("the launcher connects");
        let mut reader = BufReader::new(stream.try_clone().expect("a read half"));

        greet(&mut stream, &mut reader);

        let request = read_frame(&mut reader);

        assert_eq!(request.get_str("method"), Some("clipboard.rows"));
        refuse(
            &mut stream,
            &request,
            "the clipboard service is unavailable",
        );
    });

    let (client, _events) = watched(&path);
    let error = client
        .request("clipboard.rows", empty())
        .expect_err("the shell refused it");

    assert_eq!(error.message, "the clipboard service is unavailable");

    shell.join().expect("the fake shell finishes");
}

#[test]
fn a_request_with_no_shell_behind_the_socket_is_an_error_not_a_panic() {
    let directory = tempfile::tempdir().expect("a temporary runtime directory");
    let client = Client::connect(directory.path().join("absent.sock"), "launcher", |_| {});

    let error = client
        .request("clipboard.status", empty())
        .expect_err("there is no shell to answer");

    assert!(error.message.contains("not connected"), "{}", error.message);
}

#[test]
fn a_request_after_the_shell_restarts_reaches_the_new_connection() {
    let directory = tempfile::tempdir().expect("a temporary runtime directory");
    let (path, listener) = listener(&directory);

    let shell = thread::spawn(move || {
        // Two shells in a row: the first answers once and goes away, which is
        // what a launcher sees while the session restarts it.
        for generation in 1..=2u64 {
            let (mut stream, _) = listener.accept().expect("the launcher reconnects");
            let mut reader = BufReader::new(stream.try_clone().expect("a read half"));

            greet(&mut stream, &mut reader);

            let request = read_frame(&mut reader);

            reply(
                &mut stream,
                &request,
                Json::object_of(vec![("generation", Json::from(generation))]),
            );
        }
    });

    let (client, _events) = watched(&path);
    let first = client
        .request("ping", empty())
        .expect("the first shell answers");

    assert_eq!(first.get_number("generation", 0.0), 1.0);

    // Asking again is what a launcher does when its shell comes back; the retry
    // loop here is the test's, because how often a surface asks is its own
    // business.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut generations = Vec::new();

    while Instant::now() < deadline {
        if let Ok(answer) = client.request("ping", empty()) {
            let generation = answer.get_number("generation", 0.0);

            generations.push(generation);

            if generation == 2.0 {
                break;
            }
        }

        thread::sleep(Duration::from_millis(50));
    }

    assert!(
        generations.contains(&2.0),
        "the client reconnected: {generations:?}"
    );

    shell.join().expect("the fake shell finishes");
}
