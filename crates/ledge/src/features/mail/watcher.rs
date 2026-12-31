//! Waits for new mail on a connection of its own, one thread per mailbox.

use std::{
    io,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

use ledge_net::{
    Error,
    imap::{Account, IdleOutcome, Mailbox},
    microsoft::Failure,
};

use super::{account::MailAddress, worker::Request};

/// How late a removed mailbox closes its connection.
const SLICE: Duration = Duration::from_mins(5);
const FIRST_PAUSE: Duration = Duration::from_mins(1);
const LONGEST_PAUSE: Duration = Duration::from_mins(15);

/// The thread ends soon after this is dropped.
pub struct Watcher {
    _life: Sender<()>,
}

impl Watcher {
    pub fn start(
        account: Account,
        address: MailAddress,
        worker: Sender<Request>,
    ) -> io::Result<Self> {
        let (life, stop) = channel();
        thread::Builder::new()
            .name("ledge mail watcher".to_owned())
            .spawn(move || watch(&account, &address, &stop, &worker))?;
        Ok(Self { _life: life })
    }
}

fn watch(account: &Account, address: &MailAddress, stop: &Receiver<()>, worker: &Sender<Request>) {
    let mut mailbox = None;
    let mut pause = Duration::ZERO;
    while !must_stop(stop, pause) {
        pause = match idle(&mut mailbox, account) {
            Ok(IdleOutcome::Quiet) => {
                pause = Duration::ZERO;
                continue;
            }
            Ok(IdleOutcome::NewMail) => Duration::ZERO,
            // The worker already tells the user, and asking again could lock the account.
            Err(Error::LoginRefused(_)) => return,
            Err(Error::Microsoft(Failure::AccessEnded)) => {
                // The connection of the worker may still work and hide it.
                if worker.send(Request::Reopen(address.clone())).is_err() {
                    eprintln!("ledge: the mail has stopped");
                }
                return;
            }
            Err(Error::Unsupported(_)) => SLICE,
            Err(_) => {
                mailbox = None;
                next_pause(pause)
            }
        };
        if worker.send(Request::Reload(address.clone())).is_err() {
            return;
        }
    }
}

fn idle(mailbox: &mut Option<Mailbox>, account: &Account) -> ledge_net::Result<IdleOutcome> {
    match mailbox {
        Some(open) => open.idle(SLICE),
        None => mailbox.insert(Mailbox::open(account.clone())?).idle(SLICE),
    }
}

fn must_stop(stop: &Receiver<()>, pause: Duration) -> bool {
    !matches!(stop.recv_timeout(pause), Err(RecvTimeoutError::Timeout))
}

fn next_pause(pause: Duration) -> Duration {
    (pause * 2).clamp(FIRST_PAUSE, LONGEST_PAUSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_grow_up_to_a_limit() {
        assert_eq!(next_pause(Duration::ZERO), FIRST_PAUSE);
        assert_eq!(next_pause(FIRST_PAUSE), 2 * FIRST_PAUSE);
        assert_eq!(next_pause(LONGEST_PAUSE), LONGEST_PAUSE);
    }

    #[test]
    fn dropping_the_watcher_stops_the_thread() {
        let (life, stop) = channel();
        assert!(!must_stop(&stop, Duration::ZERO));
        drop(Watcher { _life: life });
        assert!(must_stop(&stop, SLICE));
    }
}
