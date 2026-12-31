//! TLS between two self-signed peers.

pub(crate) mod channel;
pub(crate) mod lines;
pub(crate) mod timed;
mod verifier;

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustls::client::Resumption;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::server::NoServerSessionStorage;
use rustls::{ClientConfig, ClientConnection, Connection, Error, ServerConfig, ServerConnection};

use crate::identity::Identity;
use crate::identity::device_id::DeviceId;
use verifier::PeerVerifier;

/// No code panics while it holds a lock, so a poisoned one is still consistent.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For packets, the side that opened the TCP connection is the TLS server. For a payload, the side that has the
/// data is.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Side {
    Client,
    Server,
}

/// The phone that must be at the other end.
pub(crate) struct ExpectedPeer {
    pub(crate) id: DeviceId,
    /// The only certificate accepted, once the phone is paired.
    pub(crate) pinned: Option<Vec<u8>>,
}

struct Credentials {
    chain: Vec<CertificateDer<'static>>,
    key: PrivateKeyDer<'static>,
}

fn connection(
    side: Side,
    own: &Identity,
    peer: ExpectedPeer,
    address: IpAddr,
) -> Result<Connection, Error> {
    let provider = ledge_tls::ring_provider();
    let verifier = Arc::new(PeerVerifier::new(
        peer,
        provider.signature_verification_algorithms,
    ));
    let credentials = Credentials {
        chain: vec![CertificateDer::from(own.certificate.clone())],
        key: PrivatePkcs8KeyDer::from(own.private_key.clone()).into(),
    };
    match side {
        Side::Client => {
            let config = client_config(provider, verifier, credentials)?;
            Ok(ClientConnection::new(Arc::new(config), ServerName::from(address))?.into())
        }
        Side::Server => {
            let config = server_config(provider, verifier, credentials)?;
            Ok(ServerConnection::new(Arc::new(config))?.into())
        }
    }
}

/// Sessions are never kept, because resuming one skips the certificate checks.
fn client_config(
    provider: Arc<CryptoProvider>,
    verifier: Arc<PeerVerifier>,
    credentials: Credentials,
) -> Result<ClientConfig, Error> {
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(credentials.chain, credentials.key)?;
    config.resumption = Resumption::disabled();
    Ok(config)
}

/// Sessions are never kept, because resuming one skips the certificate checks.
fn server_config(
    provider: Arc<CryptoProvider>,
    verifier: Arc<PeerVerifier>,
    credentials: Credentials,
) -> Result<ServerConfig, Error> {
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_client_cert_verifier(verifier)
        .with_single_cert(credentials.chain, credentials.key)?;
    config.session_storage = Arc::new(NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    Ok(config)
}
