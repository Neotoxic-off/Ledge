//! TLS as a phone does it, or as an attacker would: it presents any certificate with any key and trusts everyone.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;

use rustls::client::ResolvesClientCert;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, DistinguishedName, Error, ServerConfig,
    ServerConnection, SignatureScheme, StreamOwned, SupportedProtocolVersion,
};

use super::TestResult;
use ledge_tls::ring_provider;

pub trait Duplex: Read + Write + Send {}

impl<Stream: Read + Write + Send> Duplex for Stream {}

#[derive(Clone, Debug)]
pub struct Credentials {
    pub certificate: Vec<u8>,
    pub private_key: Vec<u8>,
}

/// Presents a certificate without checking that the key belongs to it.
#[derive(Debug)]
struct Presented(Arc<CertifiedKey>);

impl ResolvesServerCert for Presented {
    fn resolve(&self, _hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(Arc::clone(&self.0))
    }
}

impl ResolvesClientCert for Presented {
    fn resolve(&self, _hints: &[&[u8]], _schemes: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        Some(Arc::clone(&self.0))
    }

    fn has_certs(&self) -> bool {
        true
    }
}

#[derive(Debug)]
struct TrustEveryone;

impl ServerCertVerifier for TrustEveryone {
    fn verify_server_cert(
        &self,
        _certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

impl ClientCertVerifier for TrustEveryone {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _certificate: &CertificateDer<'_>,
        _signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

fn presented(credentials: &Credentials) -> TestResult<Arc<Presented>> {
    let key = PrivatePkcs8KeyDer::from(credentials.private_key.clone()).into();
    let signing_key = ring_provider().key_provider.load_private_key(key)?;
    let chain = vec![CertificateDer::from(credentials.certificate.clone())];
    Ok(Arc::new(Presented(Arc::new(CertifiedKey::new(
        chain,
        signing_key,
    )))))
}

pub fn accept_as_server(
    tcp: TcpStream,
    credentials: &Credentials,
    version: &'static SupportedProtocolVersion,
) -> TestResult<Box<dyn Duplex>> {
    let config = ServerConfig::builder_with_provider(ring_provider())
        .with_protocol_versions(&[version])?
        .with_client_cert_verifier(Arc::new(TrustEveryone))
        .with_cert_resolver(presented(credentials)?);
    Ok(Box::new(StreamOwned::new(
        ServerConnection::new(Arc::new(config))?,
        tcp,
    )))
}

pub fn connect_as_client(
    tcp: TcpStream,
    credentials: &Credentials,
    version: &'static SupportedProtocolVersion,
) -> TestResult<Box<dyn Duplex>> {
    let config = ClientConfig::builder_with_provider(ring_provider())
        .with_protocol_versions(&[version])?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(TrustEveryone))
        .with_client_cert_resolver(presented(credentials)?);
    let name = ServerName::from(std::net::IpAddr::from(Ipv4Addr::LOCALHOST));
    Ok(Box::new(StreamOwned::new(
        ClientConnection::new(Arc::new(config), name)?,
        tcp,
    )))
}
