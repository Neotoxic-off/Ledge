//! The notifications that other programs send to Windows.
//!
//! Their content is private: never write it to a log.

mod toast;
mod watch;

use windows::UI::Notifications::{
    Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
    NotificationKinds, UserNotification,
};

pub use toast::{Toast, ToastId};
pub use watch::{NotificationWatcher, ToastChange, watch};

use crate::{Error, Result, interop::ensure_com};

/// Whether the user lets Ledge read the notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationAccess {
    Allowed,
    Denied,
    /// The user was never asked.
    Unspecified,
}

impl From<UserNotificationListenerAccessStatus> for NotificationAccess {
    fn from(status: UserNotificationListenerAccessStatus) -> Self {
        match status {
            UserNotificationListenerAccessStatus::Allowed => Self::Allowed,
            UserNotificationListenerAccessStatus::Denied => Self::Denied,
            _ => Self::Unspecified,
        }
    }
}

/// Reads the permission without asking for it.
///
/// # Errors
/// Fails when Windows has no notification service.
pub fn access() -> Result<NotificationAccess> {
    Ok(listener()?.GetAccessStatus()?.into())
}

/// Asks the user for the permission, once. It waits for the answer: call it from a worker thread.
///
/// # Errors
/// Fails when Windows cannot show the question.
pub fn request_access() -> Result<NotificationAccess> {
    Ok(listener()?.RequestAccessAsync()?.join()?.into())
}

/// The notifications now in the notification centre. Call it from a worker thread.
///
/// # Errors
/// Fails when the user did not give the permission.
pub fn list() -> Result<Vec<Toast>> {
    // A notification can disappear while it is read: it is then left out.
    Ok(current()?
        .iter()
        .filter_map(|notification| toast::describe(notification).ok())
        .collect())
}

/// Removes a notification from the notification centre. It has no effect when it is already gone.
///
/// # Errors
/// Fails when the user did not give the permission.
pub fn remove(toast: ToastId) -> Result<()> {
    Ok(allowed_listener()?.RemoveNotification(toast.0)?)
}

fn current() -> Result<Vec<UserNotification>> {
    let notifications = allowed_listener()?
        .GetNotificationsAsync(NotificationKinds::Toast)?
        .join()?;
    Ok(notifications.into_iter().collect())
}

fn listener() -> Result<UserNotificationListener> {
    ensure_com()?;
    Ok(UserNotificationListener::Current()?)
}

fn allowed_listener() -> Result<UserNotificationListener> {
    let listener = listener()?;
    match listener.GetAccessStatus()? {
        UserNotificationListenerAccessStatus::Allowed => Ok(listener),
        _ => Err(Error::NotificationAccess),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prints the state and the counts only, never the content.
    #[test]
    fn notifications_are_readable_only_with_access() -> Result<()> {
        let access = access()?;
        let count = list().map(|toasts| toasts.len());
        println!("access {access:?}, notifications {count:?}");
        assert_eq!(count.is_ok(), access == NotificationAccess::Allowed);
        Ok(())
    }
}
