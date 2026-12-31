//! Blocking work done away from the interface.

use std::{
    cell::RefCell,
    io, mem,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use ledge_win::shell::Waker;

/// A disk that sleeps needs a few seconds.
const LAST_SAVE: Duration = Duration::from_secs(5);
const LAST_SAVE_PAUSE: Duration = Duration::from_millis(5);

/// A thread that receives requests and reports updates. It starts at the first request, so that
/// what is switched off has none, and ends when the worker is dropped.
pub struct Worker<Request, Update> {
    requests: Sender<Request>,
    updates: Receiver<Update>,
    /// `None` once the thread was started.
    waiting: RefCell<Option<Waiting>>,
    /// The thread, when it writes files that must be complete.
    writer: RefCell<Option<JoinHandle<()>>>,
    is_writer: bool,
}

/// A thread that nobody needed yet.
struct Waiting {
    name: String,
    run: Box<dyn FnOnce() + Send>,
}

impl<Request: Send + 'static, Update: Send + 'static> Worker<Request, Update> {
    /// `run` receives the requests until their channel closes. It runs from the first one on.
    pub fn start(
        name: &str,
        waker: Waker,
        run: impl FnOnce(&Receiver<Request>, &Reporter<Update>) + Send + 'static,
    ) -> Self {
        Self::start_linked(name, waker, |inbox, reporter, own_requests| {
            drop(own_requests);
            run(inbox, reporter);
        })
    }

    /// Like [`Worker::start`], for a thread that Windows or another thread calls back: `run` also
    /// receives a way to send itself requests. The channel closes once that is dropped too.
    pub fn start_linked(
        name: &str,
        waker: Waker,
        run: impl FnOnce(&Receiver<Request>, &Reporter<Update>, Sender<Request>) + Send + 'static,
    ) -> Self {
        let (requests, inbox) = mpsc::channel();
        let (sender, updates) = mpsc::channel();
        let reporter = Reporter { sender, waker };
        let own_requests = requests.clone();
        Self {
            requests,
            updates,
            waiting: RefCell::new(Some(Waiting {
                name: format!("ledge {name}"),
                run: Box::new(move || run(&inbox, &reporter, own_requests)),
            })),
            writer: RefCell::default(),
            is_writer: false,
        }
    }

    /// For a thread that saves what the user did: Ledge waits for it a moment before it closes.
    pub fn writing(self) -> Self {
        let mut writer = self;
        writer.is_writer = true;
        writer
    }

    /// Starts the thread now, for one that has something to report before any request.
    ///
    /// # Errors
    /// Fails when Windows has no thread to give. The worker is then like one that has stopped.
    pub fn begin(&self) -> io::Result<()> {
        let Some(waiting) = self.waiting.take() else {
            return Ok(());
        };
        let thread = thread::Builder::new()
            .name(waiting.name)
            .spawn(waiting.run)?;
        if self.is_writer {
            self.writer.replace(Some(thread));
        }
        Ok(())
    }

    /// Returns false when the thread has ended, or cannot start.
    pub fn send(&self, request: Request) -> bool {
        if let Err(error) = self.begin() {
            eprintln!("ledge: cannot start a worker: {error}");
        }
        self.requests.send(request).is_ok()
    }

    /// Like [`Worker::send`], when there is nothing better to do than to tell that it failed.
    pub fn request(&self, request: Request) {
        if !self.send(request) {
            eprintln!("ledge: a worker has stopped");
        }
    }

    /// The updates received since the last call.
    pub fn updates(&self) -> impl Iterator<Item = Update> + '_ {
        self.updates.try_iter()
    }
}

impl<Request, Update> Drop for Worker<Request, Update> {
    fn drop(&mut self) {
        let Some(thread) = self.writer.take() else {
            return;
        };
        // The thread ends once nobody can send it requests, after it has served the last ones.
        let (closed, _) = mpsc::channel();
        drop(mem::replace(&mut self.requests, closed));
        let limit = Instant::now() + LAST_SAVE;
        while !thread.is_finished() && Instant::now() < limit {
            thread::sleep(LAST_SAVE_PAUSE);
        }
    }
}

/// Why a waiting worker continues.
pub enum Wake<Request> {
    Request(Request),
    Timeout,
    /// The worker was dropped: the thread must end.
    Closed,
}

/// Waits for a request, or at most for `period` when there is one.
pub fn wait<Request>(requests: &Receiver<Request>, period: Option<Duration>) -> Wake<Request> {
    let received = match period {
        Some(period) => requests.recv_timeout(period),
        None => requests.recv().map_err(|_| RecvTimeoutError::Disconnected),
    };
    match received {
        Ok(request) => Wake::Request(request),
        Err(RecvTimeoutError::Timeout) => Wake::Timeout,
        Err(RecvTimeoutError::Disconnected) => Wake::Closed,
    }
}

/// Sends updates to the interface and wakes it.
pub struct Reporter<Update> {
    sender: Sender<Update>,
    waker: Waker,
}

impl<Update> Reporter<Update> {
    /// Returns false when nobody listens any more: the thread should end.
    pub fn report(&self, update: Update) -> bool {
        let is_heard = self.sender.send(update).is_ok();
        self.waker.wake();
        is_heard
    }
}

impl<Update> Clone for Reporter<Update> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            waker: self.waker,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thread_starts_at_the_first_request() {
        let (requests, inbox) = mpsc::channel::<u8>();
        let (sender, updates) = mpsc::channel();
        let worker = Worker {
            requests,
            updates,
            waiting: RefCell::new(Some(Waiting {
                name: "test".to_owned(),
                run: Box::new(move || {
                    while let Ok(request) = inbox.recv() {
                        if sender.send(request).is_err() {
                            return;
                        }
                    }
                }),
            })),
            writer: RefCell::default(),
            is_writer: false,
        };
        assert_eq!(worker.updates().count(), 0);
        assert!(worker.waiting.borrow().is_some());
        assert!(worker.send(7));
        assert!(worker.waiting.borrow().is_none());
        assert_eq!(worker.updates.recv(), Ok(7));
    }

    #[test]
    fn a_writer_ends_before_the_worker_is_gone() {
        let (requests, inbox) = mpsc::channel::<u8>();
        let (_, updates) = mpsc::channel::<()>();
        let (written, file) = mpsc::channel();
        let worker = Worker {
            requests,
            updates,
            waiting: RefCell::new(Some(Waiting {
                name: "test".to_owned(),
                run: Box::new(move || {
                    for request in &inbox {
                        thread::sleep(Duration::from_millis(20));
                        if written.send(request).is_err() {
                            return;
                        }
                    }
                }),
            })),
            writer: RefCell::default(),
            is_writer: true,
        };
        assert!(worker.send(1));
        assert!(worker.send(2));
        drop(worker);
        assert_eq!(file.try_iter().collect::<Vec<_>>(), [1, 2]);
    }
}
