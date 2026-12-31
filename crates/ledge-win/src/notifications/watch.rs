//! Tells when a notification arrives or goes away.

use std::{
    collections::HashSet,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

use windows::{
    Foundation::TypedEventHandler,
    UI::Notifications::{Management::UserNotificationListener, UserNotification},
};

use super::{Toast, ToastId, allowed_listener, current, toast};
use crate::Result;

/// How often to look when Windows does not announce changes. Ledge must show a notification within
/// half a second.
const POLL_INTERVAL: Duration = Duration::from_millis(300);
/// How often to look when it does, in case an announcement is lost.
const SAFETY_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Eq)]
pub enum ToastChange {
    Added(Toast),
    Removed(ToastId),
}

enum Signal {
    Changed,
    Stop,
}

/// Reports changes until it is dropped.
#[must_use = "changes are no longer reported once this is dropped"]
pub struct NotificationWatcher {
    signals: Sender<Signal>,
    thread: Option<JoinHandle<()>>,
}

/// Calls `callback` from a thread of its own for each change. The notifications already present are
/// not reported: read them with `list`, after this call so that none is missed.
///
/// # Errors
/// Fails when the user did not give the permission.
pub fn watch(callback: impl FnMut(ToastChange) + Send + 'static) -> Result<NotificationWatcher> {
    let listener = allowed_listener()?;
    let known = current()?.iter().filter_map(id_of).collect();
    let (signals, received) = mpsc::channel();
    let announcements = Announcements::subscribe(listener, signals.clone());
    let thread = thread::spawn(move || {
        let interval = match announcements {
            Some(_) => SAFETY_INTERVAL,
            None => POLL_INTERVAL,
        };
        follow(known, &received, interval, callback);
        drop(announcements);
    });
    Ok(NotificationWatcher {
        signals,
        thread: Some(thread),
    })
}

impl Drop for NotificationWatcher {
    fn drop(&mut self) {
        // Sending fails only when the thread already ended.
        let _already_ended = self.signals.send(Signal::Stop);
        if let Some(Err(_)) = self.thread.take().map(JoinHandle::join) {
            eprintln!("ledge: the notification thread had stopped on an error");
        }
    }
}

/// The subscription to the changes. Windows refuses it to a program without a package.
struct Announcements {
    listener: UserNotificationListener,
    token: i64,
}

impl Announcements {
    fn subscribe(listener: UserNotificationListener, signals: Sender<Signal>) -> Option<Self> {
        let handler = TypedEventHandler::new(move |_, _| {
            // Sending fails only when the watcher already stopped.
            let _already_ended = signals.send(Signal::Changed);
            Ok(())
        });
        let token = listener.NotificationChanged(&handler).ok()?;
        Some(Self { listener, token })
    }
}

impl Drop for Announcements {
    fn drop(&mut self) {
        if let Err(error) = self.listener.RemoveNotificationChanged(self.token) {
            eprintln!("ledge: cannot stop listening to notifications: {error}");
        }
    }
}

fn follow(
    mut known: HashSet<ToastId>,
    signals: &Receiver<Signal>,
    interval: Duration,
    mut callback: impl FnMut(ToastChange),
) {
    let mut has_failed = false;
    while matches!(
        signals.recv_timeout(interval),
        Ok(Signal::Changed) | Err(RecvTimeoutError::Timeout)
    ) {
        match current() {
            Ok(notifications) => {
                has_failed = false;
                known = report(&known, &notifications, &mut callback);
            }
            // Only the first error of a series is written: the next look may succeed.
            Err(error) if !has_failed => {
                has_failed = true;
                eprintln!("ledge: cannot read the notifications: {error}");
            }
            Err(_) => {}
        }
    }
}

/// Reports the differences with `known`, and returns the ids now present.
fn report(
    known: &HashSet<ToastId>,
    notifications: &[UserNotification],
    callback: &mut impl FnMut(ToastChange),
) -> HashSet<ToastId> {
    let present: HashSet<ToastId> = notifications.iter().filter_map(id_of).collect();
    for gone in known.difference(&present) {
        callback(ToastChange::Removed(*gone));
    }
    notifications
        .iter()
        .filter(|notification| id_of(notification).is_some_and(|id| !known.contains(&id)))
        .filter_map(|notification| toast::describe(notification).ok())
        .for_each(|toast| callback(ToastChange::Added(toast)));
    present
}

fn id_of(notification: &UserNotification) -> Option<ToastId> {
    notification.Id().ok().map(ToastId)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Error,
        notifications::{NotificationAccess, access},
    };

    /// Prints whether Windows accepts the subscription, never any content.
    #[test]
    fn watcher_starts_only_with_access_and_stops_quickly() -> Result<()> {
        let watcher = watch(|_| {});
        if access()? != NotificationAccess::Allowed {
            assert!(matches!(watcher, Err(Error::NotificationAccess)));
            return Ok(());
        }
        let _watcher = watcher?;
        let subscription = Announcements::subscribe(allowed_listener()?, mpsc::channel().0);
        println!("change event accepted: {}", subscription.is_some());
        thread::sleep(POLL_INTERVAL * 2);
        Ok(())
    }
}
