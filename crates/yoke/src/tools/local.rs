//! Asking programs on this machine over HTTP. They get questions, files and a
//! secret, so nothing here may lead to another place.

use std::error::Error as _;
use std::io::ErrorKind;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use ureq::http::Response;
use ureq::{Agent, Body, Error};

pub const CONNECT: Duration = Duration::from_secs(5);

/// For one request, which has to end within the limit.
pub fn agent(limit: Duration) -> Agent {
    let config = Agent::config_builder()
        .timeout_connect(Some(CONNECT))
        .timeout_global(Some(limit))
        .http_status_as_error(false)
        // Otherwise what is sent could go elsewhere.
        .max_redirects(0)
        .proxy(None)
        .max_idle_connections(0);
    config.build().into()
}

/// The JSON in an answer of at most so many bytes, or nothing if it is none.
pub fn body(response: &mut Response<Body>, most: u64) -> Result<Value, Error> {
    let body = response.body_mut().with_config().limit(most);
    let body = body.lossy_utf8(true).read_to_string()?;
    Ok(serde_json::from_str(&body).unwrap_or_default())
}

/// Whether there was no answer in time.
pub fn is_late(error: &Error) -> bool {
    match error {
        Error::Timeout(_) => true,
        Error::Io(e) => {
            e.kind() == ErrorKind::TimedOut
                || matches!(
                    e.source().and_then(|e| e.downcast_ref::<Error>()),
                    Some(Error::Timeout(_))
                )
        }
        _ => false,
    }
}

/// Stops waiting when it is dropped, and closes the connection.
pub struct Asking {
    agent: Agent,
    stopped: Arc<AtomicBool>,
}

impl Asking {
    /// Also what says that it was stopped.
    pub(super) fn new(agent: &Agent) -> (Self, Arc<AtomicBool>) {
        let stopped = Arc::new(AtomicBool::new(false));
        let asking = Self {
            agent: agent.clone(),
            stopped: Arc::clone(&stopped),
        };
        (asking, stopped)
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        self.agent.clone().shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;

    #[test]
    fn an_answer_that_stops_in_the_middle_is_late() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let half = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{{").unwrap();
            stream
        });
        let request = agent(Duration::from_millis(500)).get(address);
        let mut response = request.call().unwrap();
        let _stream = half.join().unwrap();
        let error = body(&mut response, 100).unwrap_err();
        assert!(is_late(&error), "{error:?}");
        assert!(is_late(&Error::Io(ErrorKind::TimedOut.into())));
        assert!(!is_late(&Error::ConnectionFailed));
    }
}
