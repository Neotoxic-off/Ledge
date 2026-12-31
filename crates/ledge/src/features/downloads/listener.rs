//! Receives the messages of the browsers through a pipe that only the current user can open.

use std::{io, sync::mpsc::Sender, thread, time::Duration};

use ledge_net::{
    Error,
    browser::{BrowserMessage, relay},
};
use ledge_win::pipe::{self, PipeServer, PipeStream};

use super::worker::Request;
use crate::browser_host::PIPE;

/// Waited after a refused connection, so that a broken pipe does not keep the processor busy.
const PAUSE: Duration = Duration::from_secs(5);

/// Listens until the worker ends.
pub fn start(worker: Sender<Request>) -> ledge_win::Result<()> {
    let server = PipeServer::open(&pipe::own_path(PIPE)?)?;
    thread::Builder::new()
        .name("ledge browsers".to_owned())
        .spawn(move || accept_all(server, &worker))?;
    Ok(())
}

fn accept_all(mut server: PipeServer, worker: &Sender<Request>) {
    let mut client = 0;
    loop {
        client += 1;
        let started = server.accept().and_then(|pipe| {
            let sender = worker.clone();
            let run = move || serve(pipe, client, &sender);
            Ok(thread::Builder::new()
                .name("ledge browser".to_owned())
                .spawn(run)?)
        });
        if let Err(error) = started {
            eprintln!("ledge: cannot listen to a browser: {error}");
            thread::sleep(PAUSE);
        }
    }
}

/// Reads one browser until it closes, then removes what it had not finished.
fn serve(pipe: PipeStream, client: u64, worker: &Sender<Request>) {
    if let Err(error) = listen(pipe, client, worker) {
        eprintln!("ledge: a browser was disconnected: {error:#}");
    }
    // The worker may be gone too, and then there is nothing to remove.
    let _removed = worker.send(Request::Left(client));
}

fn listen(mut pipe: PipeStream, client: u64, worker: &Sender<Request>) -> anyhow::Result<()> {
    worker.send(Request::Connected(client, pipe.try_clone()?))?;
    relay(&mut pipe, |message| {
        let request = match message {
            BrowserMessage::Downloads { items } => Request::Received(client, items),
            BrowserMessage::Answer(answer) => Request::Answered(client, answer),
        };
        let sent = worker.send(request);
        sent.map_err(|_| Error::Io(io::ErrorKind::BrokenPipe.into()))
    })?;
    Ok(())
}
