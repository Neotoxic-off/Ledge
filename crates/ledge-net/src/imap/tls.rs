//! Implicit TLS with the normal certificate and host name checks. There is no way around them.

use std::{
    io,
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};

use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned, pki_types::ServerName};

use super::session::{ANSWER_TIMEOUT, Transport};
use ledge_tls::ring_provider;

use crate::{Error, Result};

const IMAPS_PORT: u16 = 993;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

pub(super) type TlsStream = StreamOwned<ClientConnection, TcpStream>;

impl Transport for TlsStream {
    fn set_read_timeout(&mut self, timeout: Duration) -> io::Result<()> {
        self.sock.set_read_timeout(Some(timeout))
    }
}

pub(super) fn connect(host: &str) -> Result<TlsStream> {
    let addresses: Vec<SocketAddr> = (host, IMAPS_PORT).to_socket_addrs()?.collect();
    let roots = RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    connect_with_roots(&addresses, host, roots)
}

/// Returns only after the certificate and the host name were verified, so no caller can write before that.
pub(super) fn connect_with_roots(
    addresses: &[SocketAddr],
    host: &str,
    roots: RootCertStore,
) -> Result<TlsStream> {
    let server_name = ServerName::try_from(host.to_owned())
        .map_err(|_| Error::InvalidInput("the mail server name is not valid"))?;
    let config = ClientConfig::builder_with_provider(ring_provider())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let mut connection = ClientConnection::new(Arc::new(config), server_name)?;
    let mut socket = connect_first(addresses)?;
    socket.set_read_timeout(Some(ANSWER_TIMEOUT))?;
    socket.set_write_timeout(Some(ANSWER_TIMEOUT))?;
    while connection.is_handshaking() {
        connection
            .complete_io(&mut socket)
            .map_err(handshake_error)?;
    }
    Ok(StreamOwned::new(connection, socket))
}

fn connect_first(addresses: &[SocketAddr]) -> io::Result<TcpStream> {
    let mut last_error = io::Error::from(io::ErrorKind::AddrNotAvailable);
    for address in addresses {
        match TcpStream::connect_timeout(address, CONNECT_TIMEOUT) {
            Ok(socket) => return Ok(socket),
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}

/// `rustls` hides its own error inside the I/O error.
fn handshake_error(error: io::Error) -> Error {
    match error.downcast::<rustls::Error>() {
        Ok(tls_error) => Error::Tls(tls_error),
        Err(error) => Error::Io(error),
    }
}
