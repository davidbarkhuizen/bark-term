//! Runs `brk-edit --ask` against a server inside the test.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process};

/// Answers each question with "yes", or never if it contains "wait", and
/// passes on what was sent.
fn ollama() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (send, sent) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let send = send.clone();
            thread::spawn(move || answer(stream.unwrap(), |body| drop(send.send(body))));
        }
    });
    (address, sent)
}

fn answer(mut stream: TcpStream, asked: impl Fn(String)) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let (mut line, mut length) = (String::new(), 0);
    while reader.read_line(&mut line).unwrap() > 2 {
        let lower = line.to_lowercase();
        if let Some(value) = lower.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        line.clear();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    let wait = body.contains("wait");
    asked(body);
    if wait {
        let _ = reader.read(&mut [0]);
        return;
    }
    let reply = "{\"message\":{\"content\":\"yes\\u001b[2J\"}}\n\
        {\"done\":true,\"done_reason\":\"stop\",\"prompt_eval_count\":5,\"eval_count\":1}\n";
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{reply}"
    );
}

fn start(folder: &std::path::Path, address: &str, proxy: &str) -> Child {
    let settings = folder.join("brk-edit");
    fs::create_dir_all(&settings).unwrap();
    let text = format!("[ollama]\naddress = \"{address}\"\nmodel = \"small\"\n");
    fs::write(settings.join("llm.toml"), text).unwrap();
    Command::new(env!("CARGO_BIN_EXE_brk-edit"))
        .args(["--ask", "ollama"])
        .env("XDG_CONFIG_HOME", folder)
        .env("ALL_PROXY", proxy)
        .env("HTTP_PROXY", proxy)
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

#[test]
fn each_line_is_asked_in_one_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let (address, sent) = ollama();
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let at = format!("http://{}", proxy.local_addr().unwrap());
    let mut child = start(folder.path(), &address, &at);
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"first\n\nsecond\n").unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{errors}");
    // What a model writes cannot control the terminal.
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "yes␛[2J\n".repeat(2)
    );
    assert!(errors.contains("5 tokens read, 1 written"), "{errors}");
    assert!(!sent.recv().unwrap().contains("second"));
    let second = sent.recv().unwrap();
    assert!(
        second.contains("first") && second.contains("assistant"),
        "{second}"
    );
    // A local dialog does not go through the proxy.
    assert!(proxy.accept().is_err());
}

#[test]
fn an_interrupt_stops_the_reply_and_not_the_dialog() {
    let folder = tempfile::tempdir().unwrap();
    let (address, sent) = ollama();
    let mut child = start(folder.path(), &address, "");
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"please wait\n").unwrap();
    let body = sent.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(body.contains("please wait"));
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    input.write_all(b"next\n").unwrap();
    // The question that was stopped is not sent again.
    let body = sent.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(
        body.contains("next") && !body.contains("please wait"),
        "{body}"
    );
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("[stopped]")
    );
}
