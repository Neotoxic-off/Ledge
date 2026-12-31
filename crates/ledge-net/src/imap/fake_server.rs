//! An in-process IMAP server with real TLS and certificates made for each test.

use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::Arc,
    thread::{self, JoinHandle},
};

use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair, date_time_ymd};
use rustls::{
    RootCertStore, ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};

use super::{Mailbox, SignIn, tls};
use crate::{Login, Secret, UserName, test_http::TestResult};
use ledge_tls::ring_provider;

pub(super) const HOST: &str = "mail.test";
pub(super) const PASSWORD: &str = "app \"pass\\word";
const EXPIRED_YEAR: i32 = 2001;

type ServerStream = StreamOwned<ServerConnection, TcpStream>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Certificate {
    Valid,
    SelfSigned,
    Expired,
    WrongHost,
}

/// What the server does when a command starts with `command`.
#[derive(Clone)]
pub(super) enum Reaction {
    /// Sends these lines, then OK.
    Answer(&'static str, String),
    /// Answers NO.
    Refuse(&'static str),
    /// Explains the refusal, waits for an empty line, then answers NO.
    Challenge(&'static str),
    /// Closes the connection, the first time only.
    HangUp(&'static str),
}

/// The decrypted lines that the server received.
pub(super) type Received = Vec<String>;

pub(super) struct FakeServer {
    address: SocketAddr,
    roots: RootCertStore,
    thread: JoinHandle<Received>,
}

impl FakeServer {
    /// Serves as many connections as `reactions` needs, one after the other.
    pub(super) fn start(certificate: Certificate, reactions: Vec<Reaction>) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let (config, roots) = certified(certificate)?;
        let thread = thread::spawn(move || serve(&listener, &Arc::new(config), reactions));
        Ok(Self {
            address,
            roots,
            thread,
        })
    }

    pub(super) fn connect(&self) -> crate::Result<Mailbox> {
        self.connect_with(SignIn::Password(Login {
            user: UserName::new("me@mail.test"),
            password: Secret::new(PASSWORD),
        }))
    }

    pub(super) fn connect_with(&self, sign_in: SignIn) -> crate::Result<Mailbox> {
        let (address, roots) = (self.address, self.roots.clone());
        Mailbox::with_connector(Box::new(move || {
            sign_in.open(|| tls::connect_with_roots(&[address], HOST, roots.clone()))
        }))
    }

    /// Call it after the mailbox was dropped.
    pub(super) fn received(self) -> TestResult<Received> {
        let received = self.thread.join();
        Ok(received.map_err(|_| "the fake server panicked")?)
    }
}

fn certified(certificate: Certificate) -> TestResult<(ServerConfig, RootCertStore)> {
    let mut authority = CertificateParams::new(Vec::new())?;
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let authority = CertifiedIssuer::self_signed(authority, KeyPair::generate()?)?;
    let host = match certificate {
        Certificate::WrongHost => "other.test",
        _ => HOST,
    };
    let mut leaf = CertificateParams::new(vec![host.to_owned()])?;
    if certificate == Certificate::Expired {
        leaf.not_after = date_time_ymd(EXPIRED_YEAR, 1, 1);
    }
    let key = KeyPair::generate()?;
    let signed = match certificate {
        Certificate::SelfSigned => leaf.self_signed(&key)?,
        _ => leaf.signed_by(&key, &authority)?,
    };
    let mut roots = RootCertStore::empty();
    roots.add(authority.der().clone())?;
    Ok((server_config(signed.der().clone(), &key)?, roots))
}

fn server_config(
    certificate: CertificateDer<'static>,
    key: &KeyPair,
) -> Result<ServerConfig, rustls::Error> {
    let key = PrivatePkcs8KeyDer::from(key.serialize_der());
    ServerConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key.into())
}

fn serve(
    listener: &TcpListener,
    config: &Arc<ServerConfig>,
    mut reactions: Vec<Reaction>,
) -> Received {
    let mut received = Received::new();
    loop {
        let hang_ups = count_hang_ups(&reactions);
        if let Err(error) = serve_one(listener, config, &mut reactions, &mut received) {
            // Expected when the client refuses the certificate or just leaves.
            eprintln!("the client left: {error}");
        }
        if count_hang_ups(&reactions) == hang_ups {
            return received;
        }
    }
}

fn count_hang_ups(reactions: &[Reaction]) -> usize {
    let is_hang_up = |reaction: &&Reaction| matches!(reaction, Reaction::HangUp(_));
    reactions.iter().filter(is_hang_up).count()
}

fn serve_one(
    listener: &TcpListener,
    config: &Arc<ServerConfig>,
    reactions: &mut Vec<Reaction>,
    received: &mut Received,
) -> io::Result<()> {
    let (socket, _) = listener.accept()?;
    let connection = ServerConnection::new(Arc::clone(config)).map_err(io::Error::other)?;
    let mut stream = StreamOwned::new(connection, socket);
    stream.write_all(b"* OK ready\r\n")?;
    while let Some(line) = read_line(&mut stream)? {
        received.push(line.clone());
        let (tag, command) = line.split_once(' ').unwrap_or((&line, ""));
        let position = reactions
            .iter()
            .position(|reaction| reaction.is_for(command));
        match position.map(|position| (position, reactions[position].clone())) {
            Some((position, Reaction::HangUp(_))) => {
                reactions.remove(position);
                return stream.sock.shutdown(Shutdown::Both);
            }
            Some((_, Reaction::Refuse(_))) => write!(stream, "{tag} NO refused\r\n")?,
            Some((_, Reaction::Challenge(_))) => {
                stream.write_all(b"+ eyJzdGF0dXMiOiI0MDAifQ==\r\n")?;
                received.extend(read_line(&mut stream)?);
                write!(stream, "{tag} NO refused\r\n")?;
            }
            Some((_, Reaction::Answer(_, lines))) => answer(&mut stream, tag, command, &lines)?,
            None => answer(&mut stream, tag, command, "")?,
        }
    }
    Ok(())
}

fn answer(stream: &mut ServerStream, tag: &str, command: &str, lines: &str) -> io::Result<()> {
    if command == "IDLE" {
        stream.write_all(b"+ idling\r\n")?;
        stream.write_all(lines.as_bytes())?;
        // The client ends its wait with DONE.
        read_line(stream)?;
    } else {
        stream.write_all(lines.as_bytes())?;
    }
    write!(stream, "{tag} OK done\r\n")
}

/// `None` when the client closed the connection.
fn read_line(stream: &mut ServerStream) -> io::Result<Option<String>> {
    let mut line = Vec::new();
    let mut byte = [0];
    while !line.ends_with(b"\r\n") {
        if stream.read(&mut byte)? == 0 {
            return Ok(None);
        }
        line.extend(byte);
    }
    Ok(Some(String::from_utf8_lossy(&line).trim_end().to_owned()))
}

impl Reaction {
    fn is_for(&self, command: &str) -> bool {
        let (Self::Answer(start, _)
        | Self::Refuse(start)
        | Self::Challenge(start)
        | Self::HangUp(start)) = self;
        command.starts_with(start)
    }
}
