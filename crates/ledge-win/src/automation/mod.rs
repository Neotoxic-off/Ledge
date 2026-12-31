//! Lets Narrator and the other clients of UI Automation read and use the controls of a surface.
//!
//! The application publishes the nodes of a surface after drawing it. Clients read that copy from
//! threads of Windows, under a lock that no call to Windows holds, so a client never waits for the
//! UI thread and never enters the application. What a client asks for is posted to the window and
//! comes back as [`Input::Assist`](crate::surface::Input), like a click.

mod changes;
mod inbox;
mod node;
mod patterns;
mod provider;
mod served;

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        UI::Accessibility::{
            IRawElementProviderSimple, NotificationKind_Other,
            NotificationProcessing_ImportantMostRecent, UiaClientsAreListening,
            UiaDisconnectProvider, UiaRaiseNotificationEvent, UiaReturnRawElementProvider,
            UiaRootObjectId,
        },
    },
    core::BSTR,
};

use crate::surface::Surface;

pub use inbox::Assist;
pub(crate) use inbox::{WM_ASSIST, decode};
pub use node::{FieldText, Frame, Node, NodeId, Role, Tree};
use provider::RootProvider;
use served::Served;

/// Groups the announcements of Ledge, so that a client can drop an older one.
const ANNOUNCEMENT: &str = "Ledge";

/// Whether somebody reads the nodes of a surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Absent,
    Present,
}

/// The provider of one window.
#[derive(Clone)]
struct Provider {
    served: Arc<Served>,
    root: IRawElementProviderSimple,
}

thread_local! {
    /// By window. Empty until a client listens.
    static PROVIDERS: RefCell<HashMap<isize, Provider>> = RefCell::default();
}

impl Surface {
    /// Without an audience there is nothing to publish.
    #[must_use]
    pub fn audience(&self) -> Audience {
        if find(self.handle()).is_some() || are_clients_listening() {
            Audience::Present
        } else {
            Audience::Absent
        }
    }

    /// Replaces the nodes that clients read, and tells them what changed.
    pub fn publish(&self, tree: Tree) {
        let provider = find_or_create(self.handle());
        let changes = provider.served.replace(tree);
        if are_clients_listening() {
            for change in &changes {
                change.raise(&provider.served, &provider.root);
            }
        }
    }

    /// Makes a screen reader say something that happened. It replaces what it was saying of Ledge.
    pub fn announce(&self, text: &str) {
        if are_clients_listening() {
            announce(&find_or_create(self.handle()).root, text);
        }
    }
}

/// Answers `WM_GETOBJECT`. `None` when the client asks for something else than the nodes.
pub(crate) fn answer(window: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    // Windows documents that only the low half of the parameter counts.
    let bytes = lparam.0.to_le_bytes();
    let object = i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if object != UiaRootObjectId {
        return None;
    }
    let is_new = find(window).is_none();
    let provider = find_or_create(window);
    if is_new {
        // The nodes come with the next drawing.
        provider.served.ask_for_nodes();
    }
    // SAFETY: the window is live, and the provider can be used from any thread.
    Some(unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &provider.root) })
}

/// Tells clients which node has the keyboard of a window that has just received it.
pub(crate) fn window_got_focus(window: HWND) {
    if let Some(provider) = find(window).filter(|_| are_clients_listening())
        && let Some(change) = provider.served.focus_change()
    {
        change.raise(&provider.served, &provider.root);
    }
}

/// Forgets a window that is about to close. Clients that kept a node get an error from it.
pub(crate) fn disconnect(window: HWND) {
    let provider = PROVIDERS.with_borrow_mut(|providers| providers.remove(&key(window)));
    let Some(provider) = provider else {
        return;
    };
    provider.served.close();
    // Both calls only release what Windows keeps: a failure changes nothing for the user.
    // SAFETY: the provider is live, and its methods never wait for this thread.
    let _released = unsafe { UiaDisconnectProvider(&provider.root) };
    let nothing: Option<&IRawElementProviderSimple> = None;
    // SAFETY: Windows documents these arguments for a window that closes; it is still live.
    unsafe { UiaReturnRawElementProvider(window, WPARAM(0), LPARAM(0), nothing) };
}

fn announce(root: &IRawElementProviderSimple, text: &str) {
    // A client that misses an announcement still reads the surface.
    // SAFETY: the provider is live; both texts outlive the call.
    let _told = unsafe {
        UiaRaiseNotificationEvent(
            root,
            NotificationKind_Other,
            NotificationProcessing_ImportantMostRecent,
            &BSTR::from(text),
            &BSTR::from(ANNOUNCEMENT),
        )
    };
}

fn are_clients_listening() -> bool {
    // SAFETY: takes nothing and only reads.
    unsafe { UiaClientsAreListening() }.as_bool()
}

fn key(window: HWND) -> isize {
    window.0 as isize
}

fn find(window: HWND) -> Option<Provider> {
    PROVIDERS.with_borrow(|providers| providers.get(&key(window)).cloned())
}

fn find_or_create(window: HWND) -> Provider {
    PROVIDERS.with_borrow_mut(|providers| {
        providers
            .entry(key(window))
            .or_insert_with(|| {
                let served = Arc::new(Served::new(key(window)));
                Provider {
                    root: RootProvider(Arc::clone(&served)).into(),
                    served,
                }
            })
            .clone()
    })
}
