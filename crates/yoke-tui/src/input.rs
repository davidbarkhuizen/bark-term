//! Reads the terminal on a thread of its own.

mod parser;

use std::io;
use std::thread;
use std::time::Instant;

pub use parser::Event;
use parser::Parser;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use rustix::stdio::stdin;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM, SIGWINCH};
use signal_hook::iterator::Signals;

/// Something from outside that the program must react to.
#[derive(Debug)]
pub enum Input {
    Event(Event),
    Resized,
    /// The program was asked to stop, or lost its terminal.
    Stop,
}

/// Sends input until `send` returns false or the terminal goes away.
pub fn start(send: impl Fn(Input) -> bool + Clone + Send + 'static) -> io::Result<()> {
    let mut signals = Signals::new([SIGHUP, SIGINT, SIGTERM, SIGWINCH])?;
    let send_signal = send.clone();
    thread::spawn(move || {
        for signal in signals.forever() {
            let input = if signal == SIGWINCH {
                Input::Resized
            } else {
                Input::Stop
            };
            if !send_signal(input) {
                return;
            }
        }
    });
    thread::spawn(move || {
        // Losing the terminal is not an error to show: nobody can see it.
        let _ = read(&send);
        send(Input::Stop);
    });
    Ok(())
}

fn read(send: &impl Fn(Input) -> bool) -> rustix::io::Result<()> {
    let mut parser = Parser::default();
    let mut bytes = [0; 1 << 14];
    let mut events = Vec::new();
    let mut last = Instant::now();
    loop {
        let left = parser
            .wait()
            .map(|wait| wait.saturating_sub(last.elapsed()));
        let left = left.map(|left| Timespec {
            tv_sec: left.as_secs() as i64,
            tv_nsec: left.subsec_nanos().into(),
        });
        let stdin = stdin();
        let mut ready = [PollFd::new(&stdin, PollFlags::IN)];
        match poll(&mut ready, left.as_ref()) {
            Ok(0) => parser.expire(&mut events),
            Ok(_) => match rustix::io::read(stdin, &mut bytes) {
                Ok(0) => return Ok(()),
                Ok(count) => {
                    let in_string = parser.in_string();
                    parser.feed(&bytes[..count], &mut events);
                    if !(in_string && parser.in_string()) {
                        last = Instant::now();
                    }
                }
                Err(Errno::INTR | Errno::AGAIN) => {}
                Err(error) => return Err(error),
            },
            Err(Errno::INTR) => {}
            Err(error) => return Err(error),
        }
        for event in events.drain(..) {
            if !send(Input::Event(event)) {
                return Ok(());
            }
        }
    }
}
