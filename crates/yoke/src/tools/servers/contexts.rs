//! The states that servers keep for a dialog: section 7 of
//! docs/spec-tool-servers.md. There a closed connection means nothing. So a call
//! is sent again if the connection breaks, and stopped by a request of its own.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ureq::{Agent, Error, Timeout};

use super::programs::NOT_ASKED;
use super::{Answer, CHANGED, MORE, Place, ServerTool, Servers, Trouble, UNREACHABLE};
use super::{local, post, read, trouble};

/// How long a call is sent again if the connection has broken.
const PATIENCE: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(50);

/// For everything but calls. A server says within 5 seconds that a call has
/// ended.
const SMALL: Duration = Duration::from_secs(10);

/// The longest that quitting waits for the ends of contexts.
const LAST: Duration = Duration::from_millis(500);

const GONE: &str = "the state of this tool is gone, with all files and sessions in it. This call \
                    was not carried out, and the next one begins with nothing";
const GONE_MEANWHILE: &str = "the state of this tool is gone, with all files and sessions in it. \
                              Nobody knows whether this call was carried out, and the next one \
                              begins with nothing";
const UNKNOWN: &str = "the connection to the tool was lost. Nobody knows whether this call was \
                       carried out";

/// The contexts of one dialog, one for each server.
#[derive(Clone, Debug)]
pub struct Contexts(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    all: Mutex<BTreeMap<String, Arc<Mutex<Context>>>>,
    /// The dialog has ended, or the user has stopped all of it. Nothing begins
    /// any more.
    ended: AtomicBool,
    patience: Duration,
}

/// Locked for as long as a call takes, so that there is one at a time.
#[derive(Debug, Default)]
struct Context {
    /// None until a call needs one.
    id: Option<String>,
    /// The server has said that it is there.
    made: bool,
    /// The model still has to hear that the one from before is gone.
    lost: bool,
    /// A call that was given up, and may still be running.
    open: Option<String>,
}

impl Default for Contexts {
    fn default() -> Self {
        Self::with(PATIENCE)
    }
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Contexts {
    pub(super) fn with(patience: Duration) -> Self {
        Self(Arc::new(Shared {
            all: Mutex::default(),
            ended: AtomicBool::new(false),
            patience,
        }))
    }

    pub(super) fn has_ended(&self) -> bool {
        self.0.ended.load(Ordering::Relaxed)
    }

    /// None if the dialog has ended.
    fn of(&self, server: &str) -> Option<Arc<Mutex<Context>>> {
        let mut all = lock(&self.0.all);
        let context = all.entry(server.to_owned());
        (!self.has_ended()).then(|| Arc::clone(context.or_default()))
    }

    /// The dialog has used this server before it was opened again.
    pub fn lose(&self, server: &str) {
        if let Some(context) = self.of(server) {
            lock(&context).lost = true;
        }
    }
}

/// How one try to send a call ended.
enum End {
    Answered(Result<Answer, Trouble>),
    /// The server does not have the context.
    Gone,
    /// The connection broke, for this reason.
    Broken(String),
    Late,
}

/// A call on its way.
struct Sending<'a> {
    tool: &'a ServerTool,
    body: Value,
    agent: &'a Agent,
    stopped: &'a AtomicBool,
    /// It may have arrived.
    sent: bool,
}

impl Servers {
    /// Sends a call, again if the connection breaks, until it is answered or
    /// stopped.
    pub(super) fn answer_in_context(
        &self,
        tool: &ServerTool,
        mut body: Value,
        agent: &Agent,
        stopped: &AtomicBool,
    ) -> Result<Answer, Trouble> {
        let ends = || trouble("stopped", "");
        let one = self.contexts.of(&tool.server).ok_or_else(ends)?;
        // Another call can still be ending after it was stopped.
        let mut context = loop {
            match one.try_lock() {
                Ok(context) => break context,
                Err(TryLockError::Poisoned(error)) => break error.into_inner(),
                Err(TryLockError::WouldBlock) => {}
            }
            if stopped.load(Ordering::Relaxed) {
                return Err(ends());
            }
            sleep(PAUSE);
        };
        let why = |what: &str| format!("{} {what}", tool.server);
        if mem::take(&mut context.lost) {
            let why = why("does not have the state from before any more");
            return Err(trouble(GONE, why));
        }
        let request = random();
        body["request_id"] = request.as_str().into();
        let mut call = Sending {
            tool,
            body,
            agent,
            stopped,
            sent: false,
        };
        let limit = Duration::from_secs(tool.tool.seconds + MORE);
        let begun = Instant::now();
        let patience = self.contexts.0.patience;
        let mut broken: Option<Instant> = None;
        let error = loop {
            if stopped.load(Ordering::Relaxed) || self.contexts.has_ended() {
                break ends();
            }
            let tried = Instant::now();
            let before = call.sent;
            let left = limit.saturating_sub(begun.elapsed());
            match self.once(&mut call, &mut context, left.max(local::CONNECT)) {
                End::Answered(answer) => return answer,
                End::Gone => {
                    *context = Context {
                        // Nobody hears it from this call.
                        lost: stopped.load(Ordering::Relaxed),
                        ..Context::default()
                    };
                    let error = if before { GONE_MEANWHILE } else { GONE };
                    return Err(trouble(error, why("does not have the state any more")));
                }
                End::Late => break trouble("no answer in time", "no answer in time"),
                End::Broken(error) => {
                    // A long wait in between was no broken connection.
                    let since = broken.filter(|_| tried.elapsed() < patience);
                    let since = *broken.insert(since.unwrap_or_else(Instant::now));
                    if since.elapsed() >= patience || begun.elapsed() >= limit {
                        if call.sent {
                            context.open = Some(request);
                            let why = format!("lost the connection to {}: {error}", tool.server);
                            return Err(trouble(UNKNOWN, why));
                        }
                        return Err(trouble(UNREACHABLE, error));
                    }
                    sleep(PAUSE);
                }
            }
        };
        if call.sent && !self.stop(&tool.server, &context, &request) {
            context.open = Some(request);
        }
        Err(error)
    }

    fn once(&self, call: &mut Sending, context: &mut Context, left: Duration) -> End {
        // Everything is looked at again, as the server can be another one now.
        let place = match self.unchanged(call.tool) {
            Ok(place) => place,
            Err(error) if !call.sent || [CHANGED, NOT_ASKED].contains(&&*error.0) => {
                return End::Answered(Err(error));
            }
            Err((_, why)) => return End::Broken(why.unwrap_or_default()),
        };
        let id = context.id.get_or_insert_with(random).clone();
        if let Some(open) = &context.open
            && stop(&place, &id, open)
        {
            context.open = None;
        }
        if !context.made {
            match make(&place, &id) {
                Ok((200, _)) => context.made = true,
                Ok((401, _)) => return End::Broken(OTHER_SECRET.into()),
                Ok((status, body)) => return End::Answered(read(call.tool, status, &body)),
                Err(error) => return End::Broken(error.to_string()),
            }
        }
        if call.stopped.load(Ordering::Relaxed) {
            return End::Broken(String::new());
        }
        call.body["context"] = id.into();
        call.sent = true;
        let path = format!("tools/{}", call.tool.tool.name);
        match post(call.agent, &place, &path, &call.body, left) {
            // Its secret has changed since its file was read.
            Ok((401, _)) => End::Broken(OTHER_SECRET.into()),
            Ok((404, body)) if body["error"]["code"] == "no_such_context" => End::Gone,
            Ok((status, body)) => End::Answered(read(call.tool, status, &body)),
            Err(error @ Error::BodyExceedsLimit(_)) => {
                End::Answered(Err(trouble("the tool failed", error.to_string())))
            }
            Err(Error::Timeout(Timeout::Connect)) => End::Broken("no answer".into()),
            Err(error) if local::is_late(&error) => End::Late,
            Err(error) => End::Broken(error.to_string()),
        }
    }

    /// Stops a call. Returns whether the server knows that. There is no need to
    /// if the dialog has ended, as that ends the context.
    fn stop(&self, server: &str, context: &Context, request: &str) -> bool {
        let Some(id) = &context.id else { return true };
        let begun = Instant::now();
        while !self.contexts.has_ended() {
            let place = self.place(server);
            if place.is_ok_and(|place| stop(&place, id, request)) {
                return true;
            }
            if begun.elapsed() >= self.contexts.0.patience {
                return false;
            }
            sleep(PAUSE);
        }
        true
    }

    /// Ends the contexts as `end` does, for a dialog that goes on. Also returns
    /// its new ones. The model hears that the ones from before are gone.
    pub fn begin_anew(&self) -> (Contexts, Vec<JoinHandle<()>>) {
        let (names, ends) = self.end_all();
        let contexts = Contexts::with(self.contexts.0.patience);
        for name in names {
            contexts.lose(&name);
        }
        (contexts, ends)
    }

    /// Ends the contexts of the dialog, in threads of their own. A call that is
    /// running has to be stopped too.
    pub fn end(&self) -> Vec<JoinHandle<()>> {
        self.end_all().1
    }

    fn end_all(&self) -> (Vec<String>, Vec<JoinHandle<()>>) {
        let mut all = lock(&self.contexts.0.all);
        self.contexts.0.ended.store(true, Ordering::Relaxed);
        let all = mem::take(&mut *all);
        let names = all.keys().cloned().collect();
        let ends = all.into_iter().map(|(server, context)| {
            let servers = self.clone();
            thread::spawn(move || {
                let context = lock(&context);
                if let Some(id) = &context.id
                    && let Ok(place) = servers.place(&server)
                {
                    // If it is lost, the server ends the context itself.
                    let request = local::agent(SMALL).delete(place.url(&format!("contexts/{id}")));
                    let _ = request.header("Authorization", place.bearer()).call();
                }
            })
        });
        (names, ends.collect())
    }
}

/// Waits a little for the ends of contexts, as the program ends.
pub fn finish(ending: &[JoinHandle<()>]) {
    let begun = Instant::now();
    while begun.elapsed() < LAST && !ending.iter().all(JoinHandle::is_finished) {
        sleep(Duration::from_millis(5));
    }
}

const OTHER_SECRET: &str = "it has another secret now";

fn make(place: &Place, id: &str) -> Result<(u16, Value), Error> {
    let request = local::agent(SMALL).put(place.url(&format!("contexts/{id}")));
    let request = request.header("Authorization", place.bearer());
    let mut response = request.send_empty()?;
    let status = response.status().as_u16();
    Ok((status, local::body(&mut response, super::DESCRIPTION)?))
}

/// Returns whether the server has understood that.
fn stop(place: &Place, id: &str, request: &str) -> bool {
    let body = json!({ "request_id": request });
    let path = format!("contexts/{id}/stop");
    let answer = post(&local::agent(SMALL), place, &path, &body, SMALL);
    // Without the context, there is nothing to stop.
    matches!(answer, Ok((200 | 404, _)))
}

/// A name that nobody else has. It is no secret.
fn random() -> String {
    let part = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

#[cfg(test)]
pub(crate) mod tests;
