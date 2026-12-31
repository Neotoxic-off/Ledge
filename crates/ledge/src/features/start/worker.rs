//! Everything Start asks Windows, away from the interface.

use std::sync::mpsc::Receiver;

use ledge_win::apps::{self, App, Icon, IconSize, LaunchTarget};

use super::catalogue::key_of;
use crate::worker::{Reporter, Wake, wait};

/// Large enough for the 48 dip icon of an app on a screen at 200%.
const ICON_SIZE: IconSize = IconSize(96);

pub enum ShellRequest {
    /// Reads the list of the apps.
    Apps,
    Launch(App),
}

/// Reports the list of the apps each time it is asked.
pub fn serve_shell(requests: &Receiver<ShellRequest>, reporter: &Reporter<Vec<App>>) {
    while let Wake::Request(request) = wait(requests, None) {
        let answer = match request {
            ShellRequest::Apps => apps::list().map(Some),
            ShellRequest::Launch(app) => apps::launch(LaunchTarget::App {
                id: &app.id,
                arguments: &[],
            })
            .map(|()| None),
        };
        match answer {
            Ok(Some(found)) => {
                if !reporter.report(found) {
                    return;
                }
            }
            Ok(None) => {}
            Err(error) => eprintln!("ledge: {error}"),
        }
    }
}

/// The icon of the app with this key, `None` when Windows has none.
pub struct FoundIcon {
    pub key: String,
    pub icon: Option<Icon>,
}

pub fn serve_icons(wanted: &Receiver<App>, reporter: &Reporter<FoundIcon>) {
    while let Wake::Request(app) = wait(wanted, None) {
        let found = FoundIcon {
            key: key_of(&app),
            icon: apps::app_icon(&app.id, ICON_SIZE).ok(),
        };
        if !reporter.report(found) {
            return;
        }
    }
}
