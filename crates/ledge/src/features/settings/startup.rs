//! Whether Windows starts Ledge. Windows keeps the answer, so it is asked and not remembered.

use std::{cell::Cell, env, sync::mpsc::Receiver};

use ledge_core::switch::Switch;
use ledge_win::{
    shell::Waker,
    startup::{self, Startup},
};

use crate::worker::{Reporter, Wake, Worker, wait};

enum StartupRequest {
    Read,
    Set(Switch),
}

pub struct StartupEntry {
    state: Cell<Option<Startup>>,
    worker: Worker<StartupRequest, Startup>,
    revision: Cell<u32>,
}

impl StartupEntry {
    pub fn start(waker: Waker) -> Self {
        Self {
            state: Cell::default(),
            worker: Worker::start("startup", waker, run),
            revision: Cell::new(0),
        }
    }

    /// Takes what the worker reported.
    pub fn poll(&self) {
        if let Some(state) = self.worker.updates().last() {
            self.state.set(Some(state));
            self.revision.set(self.revision.get().wrapping_add(1));
        }
    }

    pub const fn revision(&self) -> u32 {
        self.revision.get()
    }

    pub fn switch(&self) -> Switch {
        match self.state.get() {
            Some(Startup::On) => Switch::On,
            Some(Startup::Off | Startup::DisabledInTaskManager) | None => Switch::Off,
        }
    }

    /// True when only Task Manager can switch it on again.
    pub fn is_blocked(&self) -> bool {
        matches!(self.state.get(), Some(Startup::DisabledInTaskManager))
    }

    pub fn read(&self) {
        self.ask(StartupRequest::Read);
    }

    pub fn set(&self, switch: Switch) {
        self.ask(StartupRequest::Set(switch));
    }

    fn ask(&self, request: StartupRequest) {
        if !self.worker.send(request) {
            eprintln!("ledge: the thread of the startup entry has stopped");
        }
    }
}

fn run(requests: &Receiver<StartupRequest>, reporter: &Reporter<Startup>) {
    while let Wake::Request(request) = wait(requests, None) {
        if let Err(error) = serve(&request) {
            eprintln!("ledge: cannot change the start with Windows: {error}");
        }
        match startup::state() {
            Ok(state) => {
                if !reporter.report(state) {
                    return;
                }
            }
            Err(error) => eprintln!("ledge: cannot read the start with Windows: {error}"),
        }
    }
}

fn serve(request: &StartupRequest) -> anyhow::Result<()> {
    match request {
        StartupRequest::Read => {}
        StartupRequest::Set(Switch::On) => startup::enable(&env::current_exe()?, &[])?,
        StartupRequest::Set(Switch::Off) => startup::disable()?,
    }
    Ok(())
}
