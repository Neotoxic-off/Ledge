//! Reads the visible part of a notification.

use std::time::{Duration, SystemTime};

use windows::{
    UI::Notifications::{KnownNotificationBindings, NotificationBinding, UserNotification},
    core::Result,
};

use crate::apps::AppId;

/// Identifies a notification until it is removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToastId(pub u32);

/// A notification. Its texts come from another program: clean them before showing them.
///
/// It has no `Debug`, so that its content cannot be logged.
#[derive(Clone, PartialEq, Eq)]
pub struct Toast {
    pub id: ToastId,
    /// The name of the app, empty when it has none.
    pub app_name: String,
    pub app: Option<AppId>,
    pub title: String,
    /// The other lines, separated by line breaks.
    pub body: String,
    pub time: SystemTime,
}

pub(super) fn describe(notification: &UserNotification) -> Result<Toast> {
    // Some programs have no registered app: their notification is still shown.
    let app = notification.AppInfo().ok();
    let mut lines = lines(notification)?.into_iter();
    Ok(Toast {
        id: ToastId(notification.Id()?),
        app_name: app
            .as_ref()
            .and_then(|app| app.DisplayInfo().ok()?.DisplayName().ok())
            .map(|name| name.to_string_lossy())
            .unwrap_or_default(),
        app: app
            .and_then(|app| app.AppUserModelId().ok())
            .map(|id| AppId(id.to_string_lossy())),
        title: lines.next().unwrap_or_default(),
        body: lines.collect::<Vec<_>>().join("\n"),
        time: to_system_time(notification.CreationTime()?.unix_millis()),
    })
}

fn lines(notification: &UserNotification) -> Result<Vec<String>> {
    let texts = binding(notification)?.GetTextElements()?;
    texts
        .into_iter()
        .map(|text| Ok(text.Text()?.to_string_lossy()))
        .collect()
}

/// The usual layout, or the first one for a program that uses an old layout.
fn binding(notification: &UserNotification) -> Result<NotificationBinding> {
    let visual = notification.Notification()?.Visual()?;
    visual
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)
        .or_else(|_| visual.Bindings()?.GetAt(0))
}

fn to_system_time(unix_millis: i64) -> SystemTime {
    // No notification is older than 1970.
    SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(unix_millis).unwrap_or(0))
}
