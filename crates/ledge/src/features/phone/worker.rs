//! Runs the service that talks with the phones.

use std::{
    env, io,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, Sender},
    },
    thread,
};

use ledge_core::switch::Switch;
use ledge_phone::{
    Command, Config, DeviceId, Event, FreeSpace, Network, PairedDevice, Service, Store, Timing,
};
use ledge_win::{
    apps::{LaunchTarget, launch},
    file_dialog, files,
};

use super::store::PhoneStore;
use crate::worker::{Reporter, Wake, wait};

pub enum Request {
    Follow(Switch),
    Send(DeviceId, Command),
    /// Lets the user choose a file, then sends it.
    PickFile(DeviceId),
    /// Tells the phones that this computer is here.
    Announce,
    OpenFolder,
}

pub enum Update {
    /// The service runs, and knows these phones.
    Started(Vec<PairedDevice>),
    Stopped,
    /// Why the service cannot run.
    Failed(String),
    Event(Box<Event>),
}

pub fn run(
    requests: &Receiver<Request>,
    reporter: &Reporter<Update>,
    own: &Sender<Request>,
    store: &Arc<PhoneStore>,
) {
    let mut service = None;
    while let Wake::Request(request) = wait(requests, None) {
        match (request, &service) {
            (Request::Follow(switch), _) => {
                // The old one gives its ports back before the new one asks for them.
                drop(service.take());
                service = follow(switch, reporter, store);
            }
            (Request::Send(device, command), Some(running)) => running.send(device, command),
            (Request::Announce, Some(running)) => running.announce(),
            (Request::PickFile(device), Some(_)) => pick_file(device, own.clone()),
            (Request::OpenFolder, _) => open_folder(),
            (Request::Send(..) | Request::Announce | Request::PickFile(_), None) => {}
        }
    }
}

fn follow(switch: Switch, reporter: &Reporter<Update>, store: &Arc<PhoneStore>) -> Option<Service> {
    if !switch.is_on() {
        reporter.report(Update::Stopped);
        return None;
    }
    match start(reporter, store) {
        Ok(service) => Some(service),
        Err(error) => {
            reporter.report(Update::Failed(error.to_string()));
            None
        }
    }
}

fn start(reporter: &Reporter<Update>, store: &Arc<PhoneStore>) -> anyhow::Result<Service> {
    let folder = files::downloads_folder()?;
    let paired = store.load_paired()?;
    let (service, events) = Service::start(Config {
        device_name: env::var("COMPUTERNAME").unwrap_or_else(|_| "Ledge".to_owned()),
        free_space: Arc::new(Volume(folder.clone())),
        download_folder: folder,
        store: Arc::<PhoneStore>::clone(store),
        network: Network::default(),
        timing: Timing::default(),
    })?;
    reporter.report(Update::Started(paired));
    let reporter = reporter.clone();
    // Ends with the service, which owns the other end.
    thread::Builder::new()
        .name("ledge phone events".to_owned())
        .spawn(move || {
            events
                .iter()
                .all(|event| reporter.report(Update::Event(Box::new(event))))
        })?;
    Ok(service)
}

/// The volume of the folder that receives the files.
struct Volume(PathBuf);

impl FreeSpace for Volume {
    fn available_bytes(&self) -> io::Result<u64> {
        files::free_space(&self.0).map_err(io::Error::other)
    }
}

/// The dialog stays open as long as the user wants, so it has a thread of its own.
fn pick_file(device: DeviceId, own: Sender<Request>) {
    let pick = move || match file_dialog::pick_file("Send a file to the phone") {
        Ok(Some(path)) => {
            // Fails only when Ledge closes.
            let _sent = own.send(Request::Send(device, Command::SendFile(path)));
        }
        Ok(None) => {}
        Err(error) => eprintln!("ledge: cannot choose a file: {error}"),
    };
    let started = thread::Builder::new()
        .name("ledge file dialog".to_owned())
        .spawn(pick);
    if let Err(error) = started {
        eprintln!("ledge: cannot choose a file: {error}");
    }
}

fn open_folder() {
    let opened = files::downloads_folder().and_then(|path| {
        launch(LaunchTarget::File {
            path: &path,
            arguments: &[],
        })
    });
    if let Err(error) = opened {
        eprintln!("ledge: cannot open the downloads folder: {error}");
    }
}
