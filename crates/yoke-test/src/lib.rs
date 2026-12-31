//! What the tests of several crates have in common. It is not in the program.

pub mod servers;

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;

/// The longest that a test waits for something.
pub const WAIT: Duration = Duration::from_secs(10);

/// A new folder with these files.
pub fn folder(files: &[(&str, impl AsRef<[u8]>)]) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    fill(folder.path(), files);
    folder
}

/// Writes these files, with the folders on the way to them.
pub fn fill(folder: &Path, files: &[(&str, impl AsRef<[u8]>)]) {
    for (name, text) in files {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// A request that arrived at a server in a test.
pub struct Request {
    /// The first line and the headers, as they were sent.
    pub heading: String,
    pub body: Vec<u8>,
}

impl Request {
    pub fn read(stream: &TcpStream) -> Self {
        let mut reader = BufReader::new(stream);
        let mut heading = String::new();
        while !heading.ends_with("\r\n\r\n") {
            if reader.read_line(&mut heading).unwrap() == 0 {
                break;
            }
        }
        let mut request = Self {
            heading,
            body: Vec::new(),
        };
        let length = request.header("content-length");
        let length = length.map_or(0, |length| length.parse().unwrap());
        request.body = vec![0; length];
        reader.read_exact(&mut request.body).unwrap();
        request
    }

    /// Such as `GET /api/tags HTTP/1.1`.
    pub fn line(&self) -> &str {
        self.heading.lines().next().unwrap_or_default()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let headers = self.heading.lines().skip(1);
        let mut headers = headers.filter_map(|line| line.split_once(':'));
        let found = headers.find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.trim())
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

/// A whole answer, with a status such as `200 OK`.
pub fn answer(status: &str, body: &str) -> Vec<u8> {
    let length = body.len();
    format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n{body}").into_bytes()
}

pub fn respond(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    stream.write_all(&answer(status, body))
}

/// Waits until nobody wants the answer any more.
pub fn closed(mut stream: TcpStream) {
    stream.set_read_timeout(Some(WAIT)).unwrap();
    assert!(matches!(stream.read(&mut [0]), Ok(0)));
}

/// A question that arrived at the proxy for the external model.
pub struct Query {
    pub uuid: String,
    pub query: String,
    stream: TcpStream,
}

impl Query {
    pub fn answer(self, answer: &str) {
        let body = json!({ "uuid": self.uuid, "answer": answer });
        self.respond("200 OK", &body.to_string());
    }

    pub fn respond(mut self, status: &str, body: &str) {
        respond(&mut self.stream, status, body).unwrap();
    }

    pub fn closed(self) {
        closed(self.stream);
    }
}

/// Something in place of yoke-query-proxy, and its address.
pub fn query_proxy() -> (String, Receiver<Query>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (send, queries) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let stream = stream.unwrap();
            let request = Request::read(&stream);
            assert_eq!(request.line(), "POST /query-external-llm HTTP/1.1");
            let body = request.json();
            let text = |name: &str| body[name].as_str().unwrap().to_owned();
            let query = Query {
                uuid: text("uuid"),
                query: text("query"),
                stream,
            };
            if send.send(query).is_err() {
                return;
            }
        }
    });
    (address, queries)
}
