//! Runs provider operations with bounded lifetimes and delivers terminal results.

use std::{collections::HashMap, future::Future, sync::mpsc, time::Duration};

use slint::ComponentHandle;
use tokio::{runtime::Runtime, task::AbortHandle};

use crate::ui::{App, Backend};

use super::{model::*, provider::*};

type ReadResult = Result<PreparedRead, ProviderError>;

pub(super) struct DiscussionIndex {
    pub searchable: String,
    pub preview: String,
}

pub(super) struct PreparedRead {
    pub resource: Resource<SchoolResource>,
    pub discussions: HashMap<String, DiscussionIndex>,
}

impl PreparedRead {
    pub fn new(resource: Resource<SchoolResource>) -> Self {
        let discussions = match &resource.data {
            SchoolResource::Messages(rows) => rows
                .iter()
                .map(|thread| {
                    let preview = thread.messages.last().map_or_else(String::new, |item| {
                        item.body
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .take(180)
                            .collect()
                    });
                    (
                        thread.id.clone(),
                        DiscussionIndex {
                            searchable: format!("{} {}", thread.subject, thread.correspondent)
                                .to_lowercase(),
                            preview,
                        },
                    )
                })
                .collect(),
            _ => HashMap::new(),
        };
        Self {
            resource,
            discussions,
        }
    }
}

pub(super) enum Response {
    LoginSpaces(u64, Result<SignInSpaces, ProviderError>),
    Roster(u64, u64, String, Result<Option<ClientInfo>, ProviderError>),
    Startup(u64, Result<(Startup, Vec<ClientInfo>), ProviderError>),
    Read(u64, u64, ReadKey, ReadMode, Box<ReadResult>),
    Establishments(u64, Result<Resource<Vec<Establishment>>, ProviderError>),
    /// How a sign-in ended. It always comes, late or not: a sign-in is
    /// never cut.
    Connection(u64, Result<Resource<ClientInfo>, ProviderError>),
    /// How the removal of an account ended.
    Removed(String, Result<(), ProviderError>),
    Write(
        u64,
        u64,
        Scope,
        WriteReceipt,
        Result<WriteOutcome, ProviderError>,
    ),
    File(u64, u64, Result<OpenFile, ProviderError>),
    Saved(Result<(), ProviderError>),
}

/// Carries only routing data back to the UI, never the submitted message body.
pub(super) struct WriteReceipt {
    pub kind: WriteKind,
    pub record: String,
    pub done: Option<bool>,
}

pub(super) struct Ticket {
    id: u64,
    /// What stops the work when nobody waits for it any more. A sign-in
    /// has none: see [`Worker::sign_in`].
    abort: Option<AbortHandle>,
}

impl Ticket {
    /// The identifier the reply of the request must name.
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn abort(&self) {
        if let Some(abort) = &self.abort {
            abort.abort();
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.abort();
    }
}

/// What a spawned task answered, as the request it ran reports.
fn answered<T>(
    joined: Result<Result<T, ProviderError>, tokio::task::JoinError>,
) -> Result<T, ProviderError> {
    joined.unwrap_or(Err(ProviderError::TaskFailed))
}

/// Wakes the interface: a reply waits in the channel.
fn wake(ui: slint::Weak<App>) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui.upgrade() {
            ui.global::<Backend>().invoke_received();
        }
    });
}

pub(super) fn matches(ticket: &Option<Ticket>, id: u64) -> bool {
    ticket.as_ref().is_some_and(|ticket| ticket.id == id)
}

pub(super) struct Worker {
    runtime: Option<Runtime>,
    send: mpsc::Sender<Response>,
    receive: mpsc::Receiver<Response>,
    generation: u64,
    timeout: Duration,
}

impl Worker {
    pub fn new() -> anyhow::Result<Self> {
        let (send, receive) = mpsc::channel();
        Ok(Self {
            runtime: Some(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .thread_name("rustnote-data")
                    .build()?,
            ),
            send,
            receive,
            generation: 0,
            timeout: Duration::from_secs(20),
        })
    }

    pub fn local<T>(&self, work: impl Future<Output = T>) -> T {
        self.runtime
            .as_ref()
            .expect("worker running")
            .block_on(work)
    }

    fn spawn<T: Send + 'static>(
        &mut self,
        ui: &App,
        work: impl Future<Output = Result<T, ProviderError>> + Send + 'static,
        reply: impl FnOnce(u64, Result<T, ProviderError>) -> Response + Send + 'static,
    ) -> (u64, AbortHandle) {
        let timeout = self.timeout;
        self.spawn_with_deadline(ui, timeout, work, reply)
    }

    fn spawn_with_deadline<T: Send + 'static>(
        &mut self,
        ui: &App,
        timeout: Duration,
        work: impl Future<Output = Result<T, ProviderError>> + Send + 'static,
        reply: impl FnOnce(u64, Result<T, ProviderError>) -> Response + Send + 'static,
    ) -> (u64, AbortHandle) {
        self.generation += 1;
        let id = self.generation;
        let runtime = self.runtime.as_ref().expect("worker running");
        let mut task = runtime.spawn(work);
        let abort = task.abort_handle();
        let send = self.send.clone();
        let weak = ui.as_weak();
        runtime.spawn(async move {
            let result = match tokio::time::timeout(timeout, &mut task).await {
                Ok(joined) => answered(joined),
                Err(_) => {
                    task.abort();
                    Err(ProviderError::Timeout)
                }
            };
            if send.send(reply(id, result)).is_ok() {
                wake(weak);
            }
        });
        (id, abort)
    }

    pub fn start<T: Send + 'static>(
        &mut self,
        ui: &App,
        work: impl Future<Output = Result<T, ProviderError>> + Send + 'static,
        reply: impl FnOnce(u64, Result<T, ProviderError>) -> Response + Send + 'static,
    ) -> Ticket {
        let (id, abort) = self.spawn(ui, work, reply);
        Ticket {
            id,
            abort: Some(abort),
        }
    }

    /// Starts a sign-in and returns the ticket its reply must match. The
    /// work is never cut: a sign-in saves its account from a thread that an
    /// aborted task does not stop, so a sign-in cut while it saves leaves the
    /// account saved and the interface saying otherwise. Its reply always
    /// comes, and the controller gives up on it in its own time.
    pub fn sign_in(
        &mut self,
        ui: &App,
        work: impl Future<Output = Result<Resource<ClientInfo>, ProviderError>> + Send + 'static,
    ) -> Ticket {
        self.generation += 1;
        let id = self.generation;
        let runtime = self.runtime.as_ref().expect("worker running");
        let task = runtime.spawn(work);
        let send = self.send.clone();
        let weak = ui.as_weak();
        runtime.spawn(async move {
            if send
                .send(Response::Connection(id, answered(task.await)))
                .is_ok()
            {
                wake(weak);
            }
        });
        Ticket { id, abort: None }
    }

    // Aborting a write cannot undo a possibly committed server operation.
    pub fn detached<T: Send + 'static>(
        &mut self,
        ui: &App,
        work: impl Future<Output = Result<T, ProviderError>> + Send + 'static,
        reply: impl FnOnce(u64, Result<T, ProviderError>) -> Response + Send + 'static,
    ) -> u64 {
        self.spawn(ui, work, reply).0
    }

    pub fn receive(&self) -> Option<Response> {
        self.receive.try_recv().ok()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}
