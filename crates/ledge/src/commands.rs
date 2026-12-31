//! Scripts drive a running Ledge with `ledge do focus-left`, through a pipe that only the current
//! user can open.

use std::{
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};

use anyhow::{Context, bail};
use ledge_core::shortcuts::Action;
use ledge_win::{
    pipe::{self, PipeServer, PipeStream},
    shell::Waker,
};

pub const ARGUMENT: &str = "do";
const PIPE: &str = "Commands";
/// Longer than the name of any action.
const MOST_BYTES: u64 = 64;
/// A script writes its command at once.
const READ_TIMEOUT: Duration = Duration::from_secs(1);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);
/// The whole answer: the command arrived.
const TAKEN: u8 = b'\n';
/// Waited after a refused connection, so that a broken pipe does not keep the processor busy.
const PAUSE: Duration = Duration::from_secs(1);

/// Asks the running Ledge for the action that `arguments` name.
pub fn send(arguments: &[String]) -> anyhow::Result<()> {
    let action = match arguments {
        [name] => Action::from_name(name).with_context(|| format!("unknown action `{name}`")),
        _ => Err(anyhow::anyhow!("expected one action")),
    };
    let action = action.with_context(usage)?;
    ask(&pipe::own_path(PIPE)?, action)
}

fn ask(path: &Path, action: Action) -> anyhow::Result<()> {
    let Some(mut ledge) = PipeStream::open(path, ANSWER_TIMEOUT)? else {
        bail!("Ledge is not running, or is busy");
    };
    ledge.write_all(format!("{}\n", action.name()).as_bytes())?;
    let mut answer = [0];
    ledge
        .read_exact(&mut answer)
        .context("Ledge did not take the command")
}

fn usage() -> String {
    let names: Vec<String> = Action::ALL.iter().map(|action| action.name()).collect();
    format!("usage: ledge do <action>\nactions: {}\n", names.join(", "))
}

/// What the scripts ask for.
pub struct Commands(Receiver<Action>);

impl Commands {
    /// Listens until Ledge ends. Without the pipe, only the scripts stop working.
    pub fn listen(waker: Waker) -> Self {
        let (sender, asked) = mpsc::channel();
        if let Err(error) = start(sender, waker) {
            eprintln!("ledge: scripts cannot give commands: {error}");
        }
        Self(asked)
    }

    pub fn take(&self) -> impl Iterator<Item = Action> + '_ {
        self.0.try_iter()
    }
}

fn start(sender: Sender<Action>, waker: Waker) -> ledge_win::Result<()> {
    let server = PipeServer::open(&pipe::own_path(PIPE)?)?;
    thread::Builder::new()
        .name("ledge commands".to_owned())
        .spawn(move || serve(server, &sender, waker))?;
    Ok(())
}

fn serve(mut server: PipeServer, sender: &Sender<Action>, waker: Waker) {
    loop {
        let mut client = match server.accept() {
            Ok(client) => client.with_read_timeout(READ_TIMEOUT),
            Err(error) => {
                eprintln!("ledge: a script could not connect: {error}");
                thread::sleep(PAUSE);
                continue;
            }
        };
        match serve_one(&mut client) {
            Ok(action) if sender.send(action).is_ok() => waker.wake(),
            Ok(_) => return,
            Err(error) => eprintln!("ledge: a command was not understood: {error}"),
        }
    }
}

/// Reads a command and tells the script that it arrived.
fn serve_one(client: &mut PipeStream) -> io::Result<Action> {
    let action = read(&mut *client)?;
    client.write_all(&[TAKEN])?;
    Ok(action)
}

fn read(client: impl Read) -> io::Result<Action> {
    let mut name = String::new();
    BufReader::new(client.take(MOST_BYTES)).read_line(&mut name)?;
    Action::from_name(name.trim()).ok_or_else(|| ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_the_name_of_an_action() {
        assert_eq!(read(&b"focus-left\r\n"[..]).ok(), Some(Action::FocusLeft));
        for wrong in [&b""[..], b"format-c", &[0xFF; 8], &[b'a'; 5000]] {
            assert!(read(wrong).is_err());
        }
    }

    #[test]
    fn a_command_goes_through_the_pipe() -> anyhow::Result<()> {
        let path = pipe::own_path(&format!("Commands test {}", std::process::id()))?;
        assert!(ask(&path, Action::Pin).is_err());
        let mut server = PipeServer::open(&path)?;
        let ledge = thread::spawn(move || serve_one(&mut server.accept().ok()?).ok());
        ask(&path, Action::Pin)?;
        assert_eq!(ledge.join().ok().flatten(), Some(Action::Pin));
        Ok(())
    }

    #[test]
    fn a_wrong_name_shows_every_action() {
        let refused = send(&["dance".to_owned()]).map_err(|error| format!("{error:#}"));
        let text = refused.err().unwrap_or_default();
        assert!(text.contains("unknown action `dance`"), "{text}");
        for action in Action::ALL {
            assert!(text.contains(&action.name()), "{action:?}");
        }
    }

    #[test]
    fn every_name_fits_in_a_command() {
        for action in Action::ALL {
            let name = action.name();
            assert_eq!(read(name.as_bytes()).ok(), Some(*action));
        }
    }
}
