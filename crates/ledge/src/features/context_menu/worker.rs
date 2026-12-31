//! The thread of one menu. Shell extensions run on it: a slow one delays nothing else.

use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};

use ledge_win::explorer::{
    Choice, FolderMenuRequest, MenuItem, MenuSession, SubmenuId, Target, pump_messages,
    pump_until_windows_close,
};

use crate::worker::Reporter;

/// Extensions need the messages of the thread, so it cannot sleep on its channel.
/// It only runs while a menu is open.
const STEP: Duration = Duration::from_millis(10);

pub enum Request {
    OpenSubmenu(SubmenuId),
    Run(Choice),
}

pub enum Update {
    Target(Target),
    Loaded(Vec<MenuItem>),
    Submenu(SubmenuId, Vec<MenuItem>),
    /// Windows has no menu for this folder.
    Failed,
}

pub fn run(request: FolderMenuRequest, inbox: &Receiver<Request>, reporter: &Reporter<Update>) {
    let opened = MenuSession::open(request, |target| {
        reporter.report(Update::Target(target));
    });
    let mut session = match opened {
        Ok(session) => session,
        Err(error) => {
            eprintln!("ledge: cannot read the right-click menu: {error}");
            reporter.report(Update::Failed);
            return;
        }
    };
    reporter.report(Update::Loaded(session.entries()));
    loop {
        match inbox.try_recv() {
            Ok(Request::OpenSubmenu(submenu)) => {
                let items = session.open_submenu(submenu);
                reporter.report(Update::Submenu(submenu, items));
            }
            Ok(Request::Run(choice)) => {
                if let Err(error) = session.run(choice) {
                    eprintln!("ledge: the chosen command did not run: {error}");
                }
                // The command may have opened a window, which lives on this thread.
                pump_until_windows_close();
            }
            Err(TryRecvError::Empty) => pump_messages(STEP),
            Err(TryRecvError::Disconnected) => return,
        }
    }
}
