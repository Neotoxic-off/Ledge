//! The threads and sockets of the service, so that stopping leaves none behind.

use std::io;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};

use crate::tls::lock;

#[derive(Default)]
pub(super) struct Runtime {
    is_stopping: AtomicBool,
    sockets: Mutex<Vec<Weak<TcpStream>>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

impl Runtime {
    pub(super) fn is_stopping(&self) -> bool {
        self.is_stopping.load(Ordering::Acquire)
    }

    /// Makes [`Self::stop`] close this socket.
    pub(super) fn track(&self, tcp: TcpStream) -> io::Result<Arc<TcpStream>> {
        let mut sockets = lock(&self.sockets);
        if self.is_stopping() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        tcp.set_nodelay(true)?;
        let shared = Arc::new(tcp);
        sockets.retain(|socket| socket.strong_count() > 0);
        sockets.push(Arc::downgrade(&shared));
        Ok(shared)
    }

    pub(super) fn spawn(&self, name: &str, task: impl FnOnce() + Send + 'static) -> io::Result<()> {
        let mut threads = lock(&self.threads);
        if self.is_stopping() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        threads.retain(|thread| !thread.is_finished());
        threads.push(
            thread::Builder::new()
                .name(format!("phone-{name}"))
                .spawn(task)?,
        );
        Ok(())
    }

    /// Refuses new threads and sockets, and closes the open ones, which wakes their threads.
    pub(super) fn stop(&self) {
        let sockets = lock(&self.sockets);
        self.is_stopping.store(true, Ordering::Release);
        for socket in sockets.iter().filter_map(Weak::upgrade) {
            // Fails only when the socket is already closed.
            socket.shutdown(Shutdown::Both).ok();
        }
    }

    pub(super) fn join(&self) {
        let threads = std::mem::take(&mut *lock(&self.threads));
        for thread in threads {
            // A panic was already reported by its thread.
            thread.join().ok();
        }
    }
}
