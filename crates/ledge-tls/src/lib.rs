//! The cryptography of rustls, all done by the `ring` crate.
//!
//! rustls deprecated its ready-made `ring` provider for its lack of post-quantum key exchange, and offers no other one
//! for `ring`. This is the same provider, put together from its public parts.

use std::sync::Arc;

use ring::rand::{SecureRandom as _, SystemRandom};
use ring::signature::{self, UnparsedPublicKey, VerificationAlgorithm};
use rustls::crypto::ring::{DEFAULT_CIPHER_SUITES, DEFAULT_KX_GROUPS, sign};
use rustls::crypto::{
    CryptoProvider, GetRandomFailed, KeyProvider, SecureRandom, WebPkiSupportedAlgorithms,
};
use rustls::pki_types::{
    AlgorithmIdentifier, InvalidSignature, PrivateKeyDer, SignatureVerificationAlgorithm, alg_id,
};
use rustls::sign::SigningKey;
use rustls::{Error, SignatureScheme};

/// The cryptography to give to every rustls client and server of Ledge.
#[must_use]
pub fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(CryptoProvider {
        cipher_suites: DEFAULT_CIPHER_SUITES.to_vec(),
        kx_groups: DEFAULT_KX_GROUPS.to_vec(),
        signature_verification_algorithms: SIGNATURES,
        secure_random: &Ring,
        key_provider: &Ring,
    })
}

#[derive(Debug)]
struct Ring;

impl SecureRandom for Ring {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), GetRandomFailed> {
        SystemRandom::new().fill(bytes).map_err(|_| GetRandomFailed)
    }
}

impl KeyProvider for Ring {
    fn load_private_key(&self, key: PrivateKeyDer<'static>) -> Result<Arc<dyn SigningKey>, Error> {
        sign::any_supported_type(&key)
    }
}

/// A kind of signature, for the kind of key that makes it.
#[derive(Debug)]
struct Signature {
    key: AlgorithmIdentifier,
    hashing: AlgorithmIdentifier,
    verification: &'static dyn VerificationAlgorithm,
}

impl SignatureVerificationAlgorithm for Signature {
    fn verify_signature(
        &self,
        key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), InvalidSignature> {
        UnparsedPublicKey::new(self.verification, key)
            .verify(message, signature)
            .map_err(|_| InvalidSignature)
    }

    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        self.key
    }

    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        self.hashing
    }
}

static ECDSA_P256_SHA256: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::ECDSA_P256,
    hashing: alg_id::ECDSA_SHA256,
    verification: &signature::ECDSA_P256_SHA256_ASN1,
};
static ECDSA_P256_SHA384: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::ECDSA_P256,
    hashing: alg_id::ECDSA_SHA384,
    verification: &signature::ECDSA_P256_SHA384_ASN1,
};
static ECDSA_P384_SHA256: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::ECDSA_P384,
    hashing: alg_id::ECDSA_SHA256,
    verification: &signature::ECDSA_P384_SHA256_ASN1,
};
static ECDSA_P384_SHA384: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::ECDSA_P384,
    hashing: alg_id::ECDSA_SHA384,
    verification: &signature::ECDSA_P384_SHA384_ASN1,
};
static RSA_PSS_SHA256: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::RSA_ENCRYPTION,
    hashing: alg_id::RSA_PSS_SHA256,
    verification: &signature::RSA_PSS_2048_8192_SHA256,
};
static RSA_PSS_SHA384: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::RSA_ENCRYPTION,
    hashing: alg_id::RSA_PSS_SHA384,
    verification: &signature::RSA_PSS_2048_8192_SHA384,
};
static RSA_PSS_SHA512: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::RSA_ENCRYPTION,
    hashing: alg_id::RSA_PSS_SHA512,
    verification: &signature::RSA_PSS_2048_8192_SHA512,
};
static RSA_PKCS1_SHA256: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::RSA_ENCRYPTION,
    hashing: alg_id::RSA_PKCS1_SHA256,
    verification: &signature::RSA_PKCS1_2048_8192_SHA256,
};
static RSA_PKCS1_SHA384: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::RSA_ENCRYPTION,
    hashing: alg_id::RSA_PKCS1_SHA384,
    verification: &signature::RSA_PKCS1_2048_8192_SHA384,
};
static RSA_PKCS1_SHA512: &dyn SignatureVerificationAlgorithm = &Signature {
    key: alg_id::RSA_ENCRYPTION,
    hashing: alg_id::RSA_PKCS1_SHA512,
    verification: &signature::RSA_PKCS1_2048_8192_SHA512,
};

/// Every kind that public certificate authorities use.
const SIGNATURES: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[
        ECDSA_P256_SHA256,
        ECDSA_P256_SHA384,
        ECDSA_P384_SHA256,
        ECDSA_P384_SHA384,
        RSA_PSS_SHA256,
        RSA_PSS_SHA384,
        RSA_PSS_SHA512,
        RSA_PKCS1_SHA256,
        RSA_PKCS1_SHA384,
        RSA_PKCS1_SHA512,
    ],
    // TLS 1.2 does not tie the curve to the hash. TLS 1.3 does, and uses the first of each pair.
    mapping: &[
        (
            SignatureScheme::ECDSA_NISTP384_SHA384,
            &[ECDSA_P384_SHA384, ECDSA_P256_SHA384],
        ),
        (
            SignatureScheme::ECDSA_NISTP256_SHA256,
            &[ECDSA_P256_SHA256, ECDSA_P384_SHA256],
        ),
        (SignatureScheme::RSA_PSS_SHA512, &[RSA_PSS_SHA512]),
        (SignatureScheme::RSA_PSS_SHA384, &[RSA_PSS_SHA384]),
        (SignatureScheme::RSA_PSS_SHA256, &[RSA_PSS_SHA256]),
        (SignatureScheme::RSA_PKCS1_SHA512, &[RSA_PKCS1_SHA512]),
        (SignatureScheme::RSA_PKCS1_SHA384, &[RSA_PKCS1_SHA384]),
        (SignatureScheme::RSA_PKCS1_SHA256, &[RSA_PKCS1_SHA256]),
    ],
};
