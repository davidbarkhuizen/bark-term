//! What the servers in these tests have in common.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::Value;

/// The longest that a test waits for something.
pub const WAIT: Duration = Duration::from_secs(10);

pub struct Request {
    /// Such as `GET /api/tags HTTP/1.1`.
    pub line: String,
    headers: Vec<String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn read(stream: &TcpStream) -> Self {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let headers = reader.by_ref().lines().map(Result::unwrap);
        let headers = headers.take_while(|line| !line.is_empty()).collect();
        let mut request = Self {
            line: line.trim_end().to_owned(),
            headers,
            body: Vec::new(),
        };
        let length = request.header("content-length");
        let length = length.map_or(0, |length| length.parse().unwrap());
        request.body = vec![0; length];
        reader.read_exact(&mut request.body).unwrap();
        request
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter().filter_map(|line| line.split_once(':'));
        let found = headers.find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.trim())
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

pub fn respond(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    let length = body.len();
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n");
    write!(stream, "{head}{body}")
}

/// Waits until nobody wants the answer any more.
pub fn closed(mut stream: TcpStream) {
    stream.set_read_timeout(Some(WAIT)).unwrap();
    assert!(matches!(stream.read(&mut [0]), Ok(0)));
}
