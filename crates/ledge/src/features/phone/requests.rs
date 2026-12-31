//! What the buttons of the panel ask from a phone.

use ledge_phone::{MessageLimit, Notification, PhoneRequest, Removal, ThreadId};

use super::device::Device;

const MESSAGE_LIMIT: MessageLimit = MessageLimit(50);

pub fn dismiss(notification: &Notification) -> Option<PhoneRequest> {
    let is_allowed = notification.removal == Removal::Allowed;
    is_allowed.then(|| PhoneRequest::DismissNotification(notification.id.clone()))
}

pub const fn list_messages(thread: ThreadId) -> PhoneRequest {
    PhoneRequest::ListMessages {
        thread,
        before: None,
        limit: MESSAGE_LIMIT,
    }
}

pub fn run_action(device: &Device, notification: usize, action: usize) -> Option<PhoneRequest> {
    let shown = device.notifications.get(notification)?;
    Some(PhoneRequest::RunNotificationAction {
        id: shown.id.clone(),
        action: shown.actions.get(action)?.clone(),
    })
}
