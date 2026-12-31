//! Follows the call, and sleeps while Discord has nothing to say.

use std::{
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, TryRecvError},
    },
    time::Duration,
};

use ledge_net::{
    Error,
    discord::{ClientId, DeviceId, Microphone, Sound},
};
use ledge_win::{
    apps::{LaunchTarget, launch},
    pipe::Interrupter,
};

use super::{
    CallLink, CallState,
    session::{Obstacle, Session},
};
use crate::worker::{Reporter, Wake, wait};

const RETRY_PERIOD: Duration = Duration::from_mins(1);
const DEVELOPER_PAGE: &str = "https://discord.com/developers/applications";

pub enum Request {
    /// `None` when there is nothing to follow.
    Configure(Option<ClientId>),
    /// Asks the user, in Discord, to allow the application.
    Authorize,
    SetMicrophone(Microphone),
    SetSound(Sound),
    SelectInput(DeviceId),
    SelectOutput(DeviceId),
    HangUp,
    OpenDeveloperPage,
}

/// Interrupts the worker when it waits for Discord. Ring it after sending a request.
#[derive(Default)]
pub struct Doorbell(Mutex<Option<Interrupter>>);

impl Doorbell {
    pub fn ring(&self) {
        let interrupter = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(interrupter) = &*interrupter {
            interrupter.interrupt();
        }
    }

    fn connect(&self, interrupter: Option<Interrupter>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = interrupter;
    }
}

pub fn run(requests: &Receiver<Request>, reporter: &Reporter<CallState>, doorbell: &Doorbell) {
    let mut follower = Follower {
        client: None,
        session: None,
        link: CallLink::NotConfigured,
        reporter,
        doorbell,
    };
    while follower.step(requests) {}
}

struct Follower<'a> {
    client: Option<ClientId>,
    session: Option<Session>,
    link: CallLink,
    reporter: &'a Reporter<CallState>,
    doorbell: &'a Doorbell,
}

impl Follower<'_> {
    /// Returns false when the thread must end.
    fn step(&mut self, requests: &Receiver<Request>) -> bool {
        if self.session.is_none() {
            let period = (self.link == CallLink::NotRunning).then_some(RETRY_PERIOD);
            return match wait(requests, period) {
                Wake::Request(request) => self.handle(request),
                Wake::Timeout => self.connect(),
                Wake::Closed => false,
            };
        }
        // The doorbell rings after a request is sent, so none is missed before the wait.
        match requests.try_recv() {
            Ok(request) => self.handle(request),
            Err(TryRecvError::Disconnected) => false,
            Err(TryRecvError::Empty) => self.listen(),
        }
    }

    fn handle(&mut self, request: Request) -> bool {
        match request {
            Request::Configure(client) => {
                self.client = client;
                self.connect()
            }
            Request::Authorize => self.authorize(),
            Request::OpenDeveloperPage => {
                if let Err(error) = launch(LaunchTarget::Link(DEVELOPER_PAGE)) {
                    eprintln!("ledge: cannot open the page of Discord: {error}");
                }
                true
            }
            control => self.control(&control),
        }
    }

    fn connect(&mut self) -> bool {
        self.close();
        let Some(client) = &self.client else {
            self.link = CallLink::NotConfigured;
            return self.report();
        };
        match Session::open(client) {
            Ok(session) => {
                self.doorbell.connect(Some(session.interrupter.clone()));
                self.advance(session, Session::resume)
            }
            Err(obstacle) => self.stop_at(&obstacle),
        }
    }

    fn authorize(&mut self) -> bool {
        let Some(session) = self.session.take() else {
            return self.connect();
        };
        self.link = CallLink::Asking;
        self.report() && self.advance(session, Session::authorize)
    }

    /// Keeps the session while the user can still give the permission.
    fn advance(
        &mut self,
        mut session: Session,
        step: impl FnOnce(&mut Session) -> Result<(), Obstacle>,
    ) -> bool {
        match step(&mut session) {
            Ok(()) => {
                self.link = CallLink::Ready;
                self.session = Some(session);
                self.report()
            }
            Err(Obstacle::NeedsPermission) => {
                self.link = CallLink::NeedsPermission;
                self.session = Some(session);
                self.report()
            }
            Err(obstacle) => self.stop_at(&obstacle),
        }
    }

    fn stop_at(&mut self, obstacle: &Obstacle) -> bool {
        self.close();
        let link = match obstacle {
            Obstacle::NotRunning => CallLink::NotRunning,
            Obstacle::NeedsPermission => CallLink::NeedsPermission,
            Obstacle::Refused(refusal) => CallLink::Refused(*refusal),
        };
        // Discord stays closed most of the time: the interface is woken only by news.
        std::mem::replace(&mut self.link, link) == link || self.report()
    }

    fn close(&mut self) {
        self.doorbell.connect(None);
        self.session = None;
    }

    fn listen(&mut self) -> bool {
        let Some(session) = &mut self.session else {
            return true;
        };
        match session.listen() {
            Ok(false) => true,
            Ok(true) => self.report(),
            Err(_) => self.stop_at(&Obstacle::NotRunning),
        }
    }

    fn control(&mut self, request: &Request) -> bool {
        let Some(session) = self.session.as_mut().filter(|session| session.is_ready) else {
            return true;
        };
        match session.control(request) {
            Ok(()) => self.report(),
            // The connection still works: the panel shows what Discord kept.
            Err(Error::Refused(reason)) => {
                eprintln!("ledge: {reason}");
                self.report()
            }
            Err(_) => self.stop_at(&Obstacle::NotRunning),
        }
    }

    fn report(&self) -> bool {
        let session = self.session.as_ref();
        self.reporter.report(CallState {
            link: self.link,
            settings: session.map_or_else(Default::default, |session| session.settings.clone()),
            channel: session.and_then(|session| session.channel.clone()),
        })
    }
}
